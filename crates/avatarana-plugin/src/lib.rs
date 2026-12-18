use avatarana_database::Database;
use avatarana_domain::{
    DomainError, InstallPluginRequest, PluginCapability, PluginHookResult, PluginRecord,
};
use avatarana_storage::compute_sha256;
use chrono::Utc;
use std::path::Path;
use uuid::Uuid;
use wasmi::{Config, Engine, Module, Store, StoreLimits, StoreLimitsBuilder};

pub const SUPPORTED_PLUGIN_API_VERSION: u32 = 1;
const DEFAULT_FUEL_BUDGET: u64 = 1_000_000;
const MAX_PLUGIN_MEMORY_BYTES: usize = 8 * 1024 * 1024;

struct PluginHostState {
    limits: StoreLimits,
}

/// Validates and registers a sandboxed WebAssembly plugin in SQLite (disabled by default until user enables it).
pub async fn install_plugin(
    db: &Database,
    req: InstallPluginRequest,
) -> Result<PluginRecord, DomainError> {
    if req.manifest.api_version != SUPPORTED_PLUGIN_API_VERSION {
        return Err(DomainError::Validation(format!(
            "unsupported plugin API version {}; expected {}",
            req.manifest.api_version, SUPPORTED_PLUGIN_API_VERSION
        )));
    }
    let name = req.manifest.name.trim().to_string();
    if name.is_empty() {
        return Err(DomainError::Validation(
            "plugin name cannot be empty".into(),
        ));
    }

    let wasm_path = Path::new(req.wasm_path.trim());
    let wasm_bytes = std::fs::read(wasm_path).map_err(|e| {
        DomainError::Storage(format!(
            "failed to read WASM plugin '{}': {e}",
            wasm_path.display()
        ))
    })?;

    // Validate WASM module compiles cleanly under sandboxed wasmi engine before registering.
    let engine = build_sandboxed_engine();
    Module::new(&engine, &wasm_bytes)
        .map_err(|e| DomainError::Validation(format!("invalid WASM module: {e}")))?;

    let sha256 = compute_sha256(wasm_path)?;
    let now = Utc::now();
    let rec = PluginRecord {
        id: Uuid::new_v4(),
        name: name.clone(),
        version: req.manifest.version,
        api_version: req.manifest.api_version,
        description: req.manifest.description,
        wasm_path: wasm_path.to_string_lossy().to_string(),
        sha256,
        capabilities: req.manifest.capabilities,
        enabled: false,
        created_at: now,
        updated_at: now,
    };

    db.upsert_plugin(&rec).await?;
    let _ = db
        .record_audit("local", "install_plugin", &name, "allowed", None)
        .await;
    Ok(rec)
}

/// Executes an exported hook (`on_event` or `api_version`) inside a strictly fuel- and memory-bounded
/// WASM sandbox with zero filesystem or network host imports.
pub async fn run_plugin_hook(
    db: &Database,
    plugin_id: Uuid,
    hook_name: &str,
    arg: i32,
) -> Result<PluginHookResult, DomainError> {
    let rec = db
        .get_plugin(plugin_id)
        .await?
        .ok_or_else(|| DomainError::NotFound(format!("plugin {plugin_id} not found")))?;

    if !rec.enabled {
        return Err(DomainError::Security(format!(
            "plugin '{}' is disabled",
            rec.name
        )));
    }

    if hook_name == "on_event"
        && !rec
            .capabilities
            .contains(&PluginCapability::HandleLifecycleEvents)
    {
        return Err(DomainError::Security(format!(
            "plugin '{}' lacks HandleLifecycleEvents capability",
            rec.name
        )));
    }

    // Re-verify SHA-256 integrity before execution.
    let current_hash = compute_sha256(Path::new(&rec.wasm_path))?;
    if current_hash != rec.sha256 {
        return Err(DomainError::Security(format!(
            "plugin '{}' binary checksum changed on disk",
            rec.name
        )));
    }

    let wasm_bytes = std::fs::read(&rec.wasm_path).map_err(|e| {
        DomainError::Storage(format!("failed reading plugin '{}': {e}", rec.wasm_path))
    })?;

    let output_code = execute_wasm_hook(&wasm_bytes, hook_name, arg)?;
    Ok(PluginHookResult {
        plugin_id: rec.id,
        api_version: rec.api_version,
        hook: hook_name.to_string(),
        output_code,
    })
}

fn build_sandboxed_engine() -> Engine {
    let mut cfg = Config::default();
    cfg.consume_fuel(true);
    Engine::new(&cfg)
}

fn execute_wasm_hook(wasm_bytes: &[u8], hook_name: &str, arg: i32) -> Result<i32, DomainError> {
    let engine = build_sandboxed_engine();
    let module = Module::new(&engine, wasm_bytes)
        .map_err(|e| DomainError::Validation(format!("WASM load failed: {e}")))?;

    let limits = StoreLimitsBuilder::new()
        .memory_size(MAX_PLUGIN_MEMORY_BYTES)
        .build();
    let mut store = Store::new(&engine, PluginHostState { limits });
    store.limiter(|state| &mut state.limits);
    store
        .set_fuel(DEFAULT_FUEL_BUDGET)
        .map_err(|e| DomainError::Internal(format!("failed setting WASM fuel: {e}")))?;

    // No ambient WASI/host imports granted!
    let linker = wasmi::Linker::<PluginHostState>::new(&engine);
    let instance = linker
        .instantiate(&mut store, &module)
        .map_err(|e| DomainError::Security(format!("WASM instantiation failed: {e}")))?
        .start(&mut store)
        .map_err(|e| DomainError::Security(format!("WASM start failed: {e}")))?;

    if let Ok(api_fn) = instance.get_typed_func::<(), i32>(&store, "api_version") {
        let ver = api_fn
            .call(&mut store, ())
            .map_err(|e| DomainError::Security(format!("plugin api_version trapped: {e}")))?;
        if ver as u32 != SUPPORTED_PLUGIN_API_VERSION {
            return Err(DomainError::Validation(format!(
                "plugin reported incompatible api_version {ver}"
            )));
        }
    }

    if let Ok(hook_fn) = instance.get_typed_func::<i32, i32>(&store, hook_name) {
        let code = hook_fn.call(&mut store, arg).map_err(|e| {
            DomainError::Security(format!("plugin hook '{hook_name}' trapped: {e}"))
        })?;
        return Ok(code);
    }

    if let Ok(hook_no_arg) = instance.get_typed_func::<(), i32>(&store, hook_name) {
        let code = hook_no_arg.call(&mut store, ()).map_err(|e| {
            DomainError::Security(format!("plugin hook '{hook_name}' trapped: {e}"))
        })?;
        return Ok(code);
    }

    Err(DomainError::Validation(format!(
        "plugin does not export hook '{hook_name}'"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatarana_domain::PluginManifest;
    use tempfile::tempdir;

    /// Minimal valid WASM module:
    /// - `api_version() -> i32` returns 1
    /// - `on_event(i32) -> i32` returns arg + 10
    fn valid_plugin_wasm() -> Vec<u8> {
        vec![
            0x00, 0x61, 0x73, 0x6d, // magic
            0x01, 0x00, 0x00, 0x00, // version
            // Type section: 2 types: ()->i32, (i32)->i32
            0x01, 0x0a, 0x02, 0x60, 0x00, 0x01, 0x7f, 0x60, 0x01, 0x7f, 0x01, 0x7f,
            // Function section: func 0 -> type 0, func 1 -> type 1
            0x03, 0x03, 0x02, 0x00, 0x01,
            // Export section: "api_version" -> func 0, "on_event" -> func 1
            0x07, 0x1a, 0x02, 0x0b, b'a', b'p', b'i', b'_', b'v', b'e', b'r', b's', b'i', b'o',
            b'n', 0x00, 0x00, 0x08, b'o', b'n', b'_', b'e', b'v', b'e', b'n', b't', 0x00, 0x01,
            // Code section:
            // func 0: i32.const 1; end
            // func 1: local.get 0; i32.const 10; i32.add; end
            0x0a, 0x0e, 0x02, 0x04, 0x00, 0x41, 0x01, 0x0b, 0x07, 0x00, 0x20, 0x00, 0x41, 0x0a,
            0x6a, 0x0b,
        ]
    }

    /// Minimal WASM module with infinite loop in `on_event(i32) -> i32` to verify fuel exhaustion trap.
    fn infinite_loop_wasm() -> Vec<u8> {
        vec![
            0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // Type section: (i32)->i32
            0x01, 0x06, 0x01, 0x60, 0x01, 0x7f, 0x01, 0x7f,
            // Function section: func 0 -> type 0
            0x03, 0x02, 0x01, 0x00, // Export section: "on_event" -> func 0
            0x07, 0x0c, 0x01, 0x08, b'o', b'n', b'_', b'e', b'v', b'e', b'n', b't', 0x00, 0x00,
            // Code section: loop; br 0; end; i32.const 0; end
            0x0a, 0x0b, 0x01, 0x09, 0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x41, 0x00, 0x0b,
        ]
    }

    #[tokio::test]
    async fn executes_sandboxed_plugin_and_traps_infinite_loops() {
        let tmp = tempdir().unwrap();
        let wasm_path = tmp.path().join("sample.wasm");
        std::fs::write(&wasm_path, valid_plugin_wasm()).unwrap();

        let db = Database::connect_in_memory(tmp.path()).await.unwrap();
        let rec = install_plugin(
            &db,
            InstallPluginRequest {
                manifest: PluginManifest {
                    name: "sample-hook".into(),
                    version: "0.1.0".into(),
                    api_version: 1,
                    description: "Test plugin".into(),
                    capabilities: vec![PluginCapability::HandleLifecycleEvents],
                },
                wasm_path: wasm_path.to_string_lossy().into(),
            },
        )
        .await
        .unwrap();

        // Disabled by default
        assert!(run_plugin_hook(&db, rec.id, "on_event", 5).await.is_err());

        // Enable and execute
        db.set_plugin_enabled(rec.id, true).await.unwrap();
        let res = run_plugin_hook(&db, rec.id, "on_event", 5).await.unwrap();
        assert_eq!(res.output_code, 15);

        // Infinite loop traps due to fuel exhaustion
        let loop_path = tmp.path().join("loop.wasm");
        std::fs::write(&loop_path, infinite_loop_wasm()).unwrap();
        let loop_rec = install_plugin(
            &db,
            InstallPluginRequest {
                manifest: PluginManifest {
                    name: "loop-trap".into(),
                    version: "0.1.0".into(),
                    api_version: 1,
                    description: "Infinite loop test".into(),
                    capabilities: vec![PluginCapability::HandleLifecycleEvents],
                },
                wasm_path: loop_path.to_string_lossy().into(),
            },
        )
        .await
        .unwrap();
        db.set_plugin_enabled(loop_rec.id, true).await.unwrap();
        assert!(run_plugin_hook(&db, loop_rec.id, "on_event", 1)
            .await
            .is_err());
    }
}
