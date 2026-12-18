use crate::CommandError;
use avatarana_browser::{NativeRequest, NativeResponse, PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const DEFAULT_CHROMIUM_EXT_ID: &str = "ahibigeaehglcmkelnhbafchppenbahp";
pub const FIREFOX_EXT_ID: &str = "extension@avatarana.org";
pub const HOST_NAME: &str = "org.avatarana.host";

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedBrowser {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub executable_path: Option<String>,
    pub native_host_registered: bool,
    pub extension_package_path: String,
    pub approval_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserIntegrationReport {
    pub host_binary_path: String,
    pub host_binary_exists: bool,
    pub chromium_manifest_path: String,
    pub firefox_manifest_path: String,
    pub host_ping_ok: bool,
    pub competing_extension_detected: bool,
    pub launch_at_login_enabled: bool,
    pub browsers: Vec<DetectedBrowser>,
}

fn validate_chromium_extension_id(raw: Option<&str>) -> Result<String, CommandError> {
    let ext_id = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_CHROMIUM_EXT_ID);
    if ext_id.len() != 32 || !ext_id.chars().all(|c| matches!(c, 'a'..='p')) {
        return Err(CommandError {
            code: "VALIDATION_ERROR".into(),
            message: "Browser extension ID must be 32 lowercase characters between 'a' and 'p'."
                .into(),
        });
    }
    Ok(ext_id.to_string())
}

fn resolve_host_binary() -> Result<PathBuf, CommandError> {
    let current_exe = std::env::current_exe().map_err(|e| CommandError {
        code: "STORAGE_ERROR".into(),
        message: format!("cannot locate current executable: {e}"),
    })?;
    let exe_dir = current_exe.parent().ok_or_else(|| CommandError {
        code: "STORAGE_ERROR".into(),
        message: "cannot resolve executable parent directory".into(),
    })?;
    #[cfg(target_os = "windows")]
    let host_bin = exe_dir.join("avatarana-native-host.exe");
    #[cfg(not(target_os = "windows"))]
    let host_bin = exe_dir.join("avatarana-native-host");
    Ok(host_bin)
}

fn resolve_manifest_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Avatarana")
            .join("NativeMessaging")
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Library/Application Support/Google/Chrome/NativeMessagingHosts")
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".config/google-chrome/NativeMessagingHosts")
    }
}

fn resolve_extensions_base_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("browser-extensions");
            if bundled.is_dir() {
                return bundled;
            }
            // Development workspace layout: target/release -> ../../browser-extensions
            if let Some(workspace_root) = dir.parent().and_then(Path::parent) {
                let ws_ext = workspace_root.join("browser-extensions");
                if ws_ext.is_dir() {
                    return ws_ext;
                }
            }
        }
    }
    PathBuf::from("browser-extensions")
}

fn write_client_native_request<W: Write>(
    mut writer: W,
    req: &NativeRequest,
) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(req)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let len = (bytes.len() as u32).to_le_bytes();
    writer.write_all(&len)?;
    writer.write_all(&bytes)?;
    writer.flush()
}

fn read_client_native_response<R: Read>(mut reader: R) -> std::io::Result<NativeResponse> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > 1_048_576 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid Native Messaging response length",
        ));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    serde_json::from_slice(&body)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// Verifies real Native Messaging framing by executing a framed `ping` round-trip over stdio.
pub fn verify_native_host_ping(host_bin: &Path) -> bool {
    if !host_bin.is_file() {
        return false;
    }
    let mut cmd = Command::new(host_bin);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let Ok(mut child) = cmd.spawn() else {
        return false;
    };

    let req = NativeRequest {
        version: PROTOCOL_VERSION,
        id: "integration-self-test".into(),
        kind: "ping".into(),
        payload: serde_json::json!({}),
    };

    if let Some(stdin) = child.stdin.take() {
        if write_client_native_request(stdin, &req).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
    }

    let ok = child
        .stdout
        .take()
        .and_then(|out| read_client_native_response(out).ok())
        .map(|resp| resp.ok)
        .unwrap_or(false);

    let _ = child.wait();
    ok
}

#[cfg(target_os = "windows")]
fn query_reg_default_value(key: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = Command::new("reg")
        .args(["query", key, "/ve"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(idx) = line.find("REG_SZ") {
            let val = line[idx + "REG_SZ".len()..].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn query_reg_named_value(key: &str, value_name: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = Command::new("reg")
        .args(["query", key, "/v", value_name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(idx) = line.find("REG_SZ") {
            let val = line[idx + "REG_SZ".len()..].trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn find_first_existing(candidates: &[PathBuf]) -> Option<String> {
    candidates
        .iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string())
}

#[cfg(target_os = "windows")]
fn detect_browser_exe(app_exe_name: &str, fallbacks: &[PathBuf]) -> Option<String> {
    for hive in ["HKCU", "HKLM"] {
        let key =
            format!(r"{hive}\Software\Microsoft\Windows\CurrentVersion\App Paths\{app_exe_name}");
        if let Some(val) = query_reg_default_value(&key) {
            let cleaned = val.trim_matches('"');
            if Path::new(cleaned).is_file() {
                return Some(cleaned.to_string());
            }
        }
    }
    find_first_existing(fallbacks)
}

#[cfg(target_os = "windows")]
fn detect_competing_download_extension() -> bool {
    let known_third_party_capture_ext = "ngpampappnmepgilojfohadhhmbhlaek";
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        roots.push(local.join(r"Google\Chrome\User Data\Default\Extensions"));
        roots.push(local.join(r"Microsoft\Edge\User Data\Default\Extensions"));
        roots.push(local.join(r"BraveSoftware\Brave-Browser\User Data\Default\Extensions"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        roots.push(roaming.join(r"Opera Software\Opera GX Stable\Default\Extensions"));
    }
    roots
        .into_iter()
        .any(|dir| dir.join(known_third_party_capture_ext).exists())
}

#[cfg(not(target_os = "windows"))]
fn detect_competing_download_extension() -> bool {
    false
}

pub fn inspect_browser_integration() -> Result<BrowserIntegrationReport, CommandError> {
    let host_bin = resolve_host_binary()?;
    let host_exists = host_bin.is_file();
    let manifest_dir = resolve_manifest_dir();
    let chromium_manifest = manifest_dir.join("org.avatarana.host.json");
    let firefox_manifest = manifest_dir.join("org.avatarana.host.firefox.json");
    let ext_base = resolve_extensions_base_dir();

    let host_ping_ok = host_exists && verify_native_host_ping(&host_bin);

    #[cfg(target_os = "windows")]
    let (browsers, launch_at_login_enabled) = {
        let pf = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        let pfx86 = std::env::var_os("ProgramFiles(x86)")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_default();

        let chrome_exe = detect_browser_exe(
            "chrome.exe",
            &[
                pf.join(r"Google\Chrome\Application\chrome.exe"),
                pfx86.join(r"Google\Chrome\Application\chrome.exe"),
                local.join(r"Google\Chrome\Application\chrome.exe"),
            ],
        );
        let edge_exe = detect_browser_exe(
            "msedge.exe",
            &[
                pf.join(r"Microsoft\Edge\Application\msedge.exe"),
                pfx86.join(r"Microsoft\Edge\Application\msedge.exe"),
            ],
        );
        let brave_exe = detect_browser_exe(
            "brave.exe",
            &[
                pf.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
                pfx86.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
                local.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ],
        );
        let firefox_exe = detect_browser_exe(
            "firefox.exe",
            &[
                pf.join(r"Mozilla Firefox\firefox.exe"),
                pfx86.join(r"Mozilla Firefox\firefox.exe"),
            ],
        );
        let opera_gx_exe = find_first_existing(&[
            local.join(r"Programs\Opera GX\opera.exe"),
            pf.join(r"Opera GX\opera.exe"),
        ]);

        let chromium_manifest_ok = chromium_manifest.is_file();
        let firefox_manifest_ok = firefox_manifest.is_file();

        let reg_matches = |key: &str, expected: &Path| -> bool {
            query_reg_default_value(key)
                .map(|v| Path::new(v.trim_matches('"')) == expected)
                .unwrap_or(false)
        };

        let chrome_reg = chromium_manifest_ok
            && reg_matches(
                r"HKCU\Software\Google\Chrome\NativeMessagingHosts\org.avatarana.host",
                &chromium_manifest,
            );
        let edge_reg = chromium_manifest_ok
            && reg_matches(
                r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\org.avatarana.host",
                &chromium_manifest,
            );
        let brave_reg = chromium_manifest_ok
            && reg_matches(
                r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\org.avatarana.host",
                &chromium_manifest,
            );
        let firefox_reg = firefox_manifest_ok
            && reg_matches(
                r"HKCU\Software\Mozilla\NativeMessagingHosts\org.avatarana.host",
                &firefox_manifest,
            );
        let opera_reg = chromium_manifest_ok
            && reg_matches(
                r"HKCU\Software\Opera Software\NativeMessagingHosts\org.avatarana.host",
                &chromium_manifest,
            )
            && chrome_reg;

        let list = vec![
            DetectedBrowser {
                id: "chrome".into(),
                name: "Google Chrome".into(),
                installed: chrome_exe.is_some(),
                executable_path: chrome_exe,
                native_host_registered: chrome_reg,
                extension_package_path: ext_base.join("chromium").to_string_lossy().to_string(),
                approval_note:
                    "Open chrome://extensions → enable Developer mode → click Load unpacked.".into(),
            },
            DetectedBrowser {
                id: "brave".into(),
                name: "Brave".into(),
                installed: brave_exe.is_some(),
                executable_path: brave_exe,
                native_host_registered: brave_reg,
                extension_package_path: ext_base.join("brave").to_string_lossy().to_string(),
                approval_note:
                    "Open brave://extensions → enable Developer mode → click Load unpacked.".into(),
            },
            DetectedBrowser {
                id: "edge".into(),
                name: "Microsoft Edge".into(),
                installed: edge_exe.is_some(),
                executable_path: edge_exe,
                native_host_registered: edge_reg,
                extension_package_path: ext_base.join("chromium").to_string_lossy().to_string(),
                approval_note:
                    "Open edge://extensions → enable Developer mode → click Load unpacked.".into(),
            },
            DetectedBrowser {
                id: "opera_gx".into(),
                name: "Opera GX".into(),
                installed: opera_gx_exe.is_some(),
                executable_path: opera_gx_exe,
                native_host_registered: opera_reg,
                extension_package_path: ext_base.join("opera-gx").to_string_lossy().to_string(),
                approval_note:
                    "Open opera://extensions → enable Developer mode → click Load unpacked.".into(),
            },
            DetectedBrowser {
                id: "firefox".into(),
                name: "Mozilla Firefox".into(),
                installed: firefox_exe.is_some(),
                executable_path: firefox_exe,
                native_host_registered: firefox_reg,
                extension_package_path: ext_base.join("firefox").to_string_lossy().to_string(),
                approval_note:
                    "Open about:debugging#/runtime/this-firefox → Load Temporary Add-on.".into(),
            },
        ];

        let run_enabled = query_reg_named_value(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "Avatarana",
        )
        .is_some();

        (list, run_enabled)
    };

    #[cfg(target_os = "macos")]
    let (browsers, launch_at_login_enabled) = {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let mac_browsers: Vec<(&str, &str, &str, &str, &str, bool)> = vec![
            (
                "chrome",
                "Google Chrome",
                "/Applications/Google Chrome.app",
                "Library/Application Support/Google/Chrome/NativeMessagingHosts",
                "chromium",
                false,
            ),
            (
                "brave",
                "Brave",
                "/Applications/Brave Browser.app",
                "Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts",
                "brave",
                false,
            ),
            (
                "edge",
                "Microsoft Edge",
                "/Applications/Microsoft Edge.app",
                "Library/Application Support/Microsoft Edge/NativeMessagingHosts",
                "chromium",
                false,
            ),
            (
                "opera_gx",
                "Opera GX",
                "/Applications/Opera GX.app",
                "Library/Application Support/com.operasoftware.OperaGX/NativeMessagingHosts",
                "opera-gx",
                false,
            ),
            (
                "firefox",
                "Mozilla Firefox",
                "/Applications/Firefox.app",
                "Library/Application Support/Mozilla/NativeMessagingHosts",
                "firefox",
                true,
            ),
        ];

        let list = mac_browsers
            .into_iter()
            .map(|(id, name, app_path, manifest_rel, ext_subdir, is_ff)| {
                let app_pb = PathBuf::from(app_path);
                let user_app_pb = home.join("Applications").join(
                    app_pb
                        .file_name()
                        .unwrap_or_default(),
                );
                let found = if app_pb.exists() {
                    Some(app_pb.to_string_lossy().to_string())
                } else if user_app_pb.exists() {
                    Some(user_app_pb.to_string_lossy().to_string())
                } else {
                    None
                };
                let manifest_file = home
                    .join(manifest_rel)
                    .join(if is_ff {
                        "org.avatarana.host.firefox.json"
                    } else {
                        "org.avatarana.host.json"
                    });
                let approval_note = match id {
                    "chrome" => "Open chrome://extensions → enable Developer mode → click Load unpacked.",
                    "brave" => "Open brave://extensions → enable Developer mode → click Load unpacked.",
                    "edge" => "Open edge://extensions → enable Developer mode → click Load unpacked.",
                    "opera_gx" => "Open opera://extensions → enable Developer mode → click Load unpacked.",
                    _ => "Open about:debugging#/runtime/this-firefox → Load Temporary Add-on.",
                };
                DetectedBrowser {
                    id: id.into(),
                    name: name.into(),
                    installed: found.is_some(),
                    executable_path: found,
                    native_host_registered: manifest_file.is_file(),
                    extension_package_path: ext_base
                        .join(ext_subdir)
                        .to_string_lossy()
                        .to_string(),
                    approval_note: approval_note.into(),
                }
            })
            .collect();

        let plist_path = home.join("Library/LaunchAgents/org.avatarana.desktop.plist");
        (list, plist_path.is_file())
    };

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let (browsers, launch_at_login_enabled) = (
        vec![
            DetectedBrowser {
                id: "chrome".into(),
                name: "Google Chrome / Chromium".into(),
                installed: true,
                executable_path: None,
                native_host_registered: chromium_manifest.is_file(),
                extension_package_path: ext_base.join("chromium").to_string_lossy().to_string(),
                approval_note: "Load browser-extensions/chromium in chrome://extensions.".into(),
            },
            DetectedBrowser {
                id: "firefox".into(),
                name: "Mozilla Firefox".into(),
                installed: true,
                executable_path: None,
                native_host_registered: firefox_manifest.is_file(),
                extension_package_path: ext_base.join("firefox").to_string_lossy().to_string(),
                approval_note: "Load browser-extensions/firefox in about:debugging.".into(),
            },
        ],
        false,
    );

    Ok(BrowserIntegrationReport {
        host_binary_path: host_bin.to_string_lossy().to_string(),
        host_binary_exists: host_exists,
        chromium_manifest_path: chromium_manifest.to_string_lossy().to_string(),
        firefox_manifest_path: firefox_manifest.to_string_lossy().to_string(),
        host_ping_ok,
        competing_extension_detected: detect_competing_download_extension(),
        launch_at_login_enabled,
        browsers,
    })
}

/// Idempotently writes Chromium & Firefox Native Messaging host manifests, registers HKCU
/// browser keys on Windows, and verifies communication with `avatarana-native-host`.
pub fn configure_or_repair_browsers(
    extension_id: Option<&str>,
) -> Result<BrowserIntegrationReport, CommandError> {
    let ext_id = validate_chromium_extension_id(extension_id)?;
    let host_bin = resolve_host_binary()?;
    if !host_bin.is_file() {
        return Err(CommandError {
            code: "NOT_FOUND".into(),
            message: format!("native host binary not found at '{}'", host_bin.display()),
        });
    }

    let manifest_dir = resolve_manifest_dir();
    std::fs::create_dir_all(&manifest_dir).map_err(|e| CommandError {
        code: "STORAGE_ERROR".into(),
        message: format!(
            "failed creating manifest directory '{}': {e}",
            manifest_dir.display()
        ),
    })?;

    let chromium_manifest_path = manifest_dir.join("org.avatarana.host.json");
    let chromium_json = serde_json::json!({
        "name": HOST_NAME,
        "description": "Avatarana Native Messaging Host (Chrome / Brave / Edge / Opera GX)",
        "path": host_bin.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": [
            format!("chrome-extension://{ext_id}/")
        ]
    });
    let chromium_str = serde_json::to_string_pretty(&chromium_json).map_err(|e| CommandError {
        code: "INTERNAL_ERROR".into(),
        message: format!("manifest JSON serialization failed: {e}"),
    })?;
    std::fs::write(&chromium_manifest_path, &chromium_str).map_err(|e| CommandError {
        code: "STORAGE_ERROR".into(),
        message: format!("failed writing Chromium native host manifest: {e}"),
    })?;

    let firefox_manifest_path = manifest_dir.join("org.avatarana.host.firefox.json");
    let firefox_json = serde_json::json!({
        "name": HOST_NAME,
        "description": "Avatarana Native Messaging Host (Mozilla Firefox)",
        "path": host_bin.to_string_lossy(),
        "type": "stdio",
        "allowed_extensions": [
            FIREFOX_EXT_ID
        ]
    });
    let firefox_str = serde_json::to_string_pretty(&firefox_json).map_err(|e| CommandError {
        code: "INTERNAL_ERROR".into(),
        message: format!("Firefox manifest JSON serialization failed: {e}"),
    })?;
    std::fs::write(&firefox_manifest_path, &firefox_str).map_err(|e| CommandError {
        code: "STORAGE_ERROR".into(),
        message: format!("failed writing Firefox native host manifest: {e}"),
    })?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let chromium_path_str = chromium_manifest_path.to_string_lossy().to_string();
        let firefox_path_str = firefox_manifest_path.to_string_lossy().to_string();

        let mappings = [
            (
                r"HKCU\Software\Google\Chrome\NativeMessagingHosts\org.avatarana.host",
                &chromium_path_str,
            ),
            (
                r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\org.avatarana.host",
                &chromium_path_str,
            ),
            (
                r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\org.avatarana.host",
                &chromium_path_str,
            ),
            (
                r"HKCU\Software\Chromium\NativeMessagingHosts\org.avatarana.host",
                &chromium_path_str,
            ),
            (
                r"HKCU\Software\Opera Software\NativeMessagingHosts\org.avatarana.host",
                &chromium_path_str,
            ),
            (
                r"HKCU\Software\Mozilla\NativeMessagingHosts\org.avatarana.host",
                &firefox_path_str,
            ),
        ];

        for (key, target) in mappings {
            let status = Command::new("reg")
                .args(["add", key, "/ve", "/t", "REG_SZ", "/d", target, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| CommandError {
                    code: "STORAGE_ERROR".into(),
                    message: format!("failed invoking reg.exe for '{key}': {e}"),
                })?;
            if !status.success() {
                return Err(CommandError {
                    code: "STORAGE_ERROR".into(),
                    message: format!("reg.exe exited with non-zero status for '{key}'"),
                });
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let chromium_dirs = [
            "Library/Application Support/Google/Chrome/NativeMessagingHosts",
            "Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts",
            "Library/Application Support/Microsoft Edge/NativeMessagingHosts",
            "Library/Application Support/com.operasoftware.OperaGX/NativeMessagingHosts",
            "Library/Application Support/Chromium/NativeMessagingHosts",
        ];
        for rel in chromium_dirs {
            let dir = home.join(rel);
            let _ = std::fs::create_dir_all(&dir);
            let target = dir.join("org.avatarana.host.json");
            if target != chromium_manifest_path {
                let _ = std::fs::write(&target, &chromium_str);
            }
        }
        let ff_dir = home.join("Library/Application Support/Mozilla/NativeMessagingHosts");
        let _ = std::fs::create_dir_all(&ff_dir);
        let ff_target = ff_dir.join("org.avatarana.host.firefox.json");
        if ff_target != firefox_manifest_path {
            let _ = std::fs::write(&ff_target, &firefox_str);
        }
    }

    inspect_browser_integration()
}

/// Cleanly removes ONLY Avatarana-owned Native Messaging registrations and host manifests.
pub fn unregister_avatarana_browsers() -> Result<BrowserIntegrationReport, CommandError> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let reg_keys = [
            r"HKCU\Software\Google\Chrome\NativeMessagingHosts\org.avatarana.host",
            r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\org.avatarana.host",
            r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\org.avatarana.host",
            r"HKCU\Software\Chromium\NativeMessagingHosts\org.avatarana.host",
            r"HKCU\Software\Opera Software\NativeMessagingHosts\org.avatarana.host",
            r"HKCU\Software\Mozilla\NativeMessagingHosts\org.avatarana.host",
        ];
        for key in reg_keys {
            let _ = Command::new("reg")
                .args(["delete", key, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        for rel in [
            "Library/Application Support/Google/Chrome/NativeMessagingHosts",
            "Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts",
            "Library/Application Support/Microsoft Edge/NativeMessagingHosts",
            "Library/Application Support/com.operasoftware.OperaGX/NativeMessagingHosts",
            "Library/Application Support/Chromium/NativeMessagingHosts",
        ] {
            let _ = std::fs::remove_file(home.join(rel).join("org.avatarana.host.json"));
        }
        let _ = std::fs::remove_file(
            home.join("Library/Application Support/Mozilla/NativeMessagingHosts/org.avatarana.host.firefox.json"),
        );
    }

    let manifest_dir = resolve_manifest_dir();
    let _ = std::fs::remove_file(manifest_dir.join("org.avatarana.host.json"));
    let _ = std::fs::remove_file(manifest_dir.join("org.avatarana.host.firefox.json"));

    inspect_browser_integration()
}

/// Opens the local unpacked browser extension directory in the OS file explorer.
pub fn open_extension_package_folder(browser_id: &str) -> Result<(), CommandError> {
    let subdir = match browser_id {
        "chrome" | "edge" => "chromium",
        "brave" => "brave",
        "opera_gx" => "opera-gx",
        "firefox" => "firefox",
        _ => {
            return Err(CommandError {
                code: "VALIDATION_ERROR".into(),
                message: format!("unknown browser id '{browser_id}'"),
            })
        }
    };
    let target = resolve_extensions_base_dir().join(subdir);
    if !target.exists() {
        return Err(CommandError {
            code: "NOT_FOUND".into(),
            message: format!(
                "extension directory '{}' was not found on disk",
                target.display()
            ),
        });
    }

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed opening Explorer: {e}"),
            })?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed opening Finder: {e}"),
            })?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed opening file manager: {e}"),
            })?;
    }
    Ok(())
}

/// Explicitly enables or disables Windows startup-at-login for Avatarana's background host.
pub fn set_windows_launch_at_login(enabled: bool) -> Result<bool, CommandError> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            let current_exe = std::env::current_exe().map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("cannot locate Avatarana executable: {e}"),
            })?;
            let cmd_val = format!("\"{}\" --mini-only", current_exe.display());
            let status = Command::new("reg")
                .args([
                    "add",
                    run_key,
                    "/v",
                    "Avatarana",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &cmd_val,
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| CommandError {
                    code: "STORAGE_ERROR".into(),
                    message: format!("failed updating Windows startup entry: {e}"),
                })?;
            if !status.success() {
                return Err(CommandError {
                    code: "STORAGE_ERROR".into(),
                    message: "reg.exe failed writing startup entry".into(),
                });
            }
            Ok(true)
        } else {
            let _ = Command::new("reg")
                .args(["delete", run_key, "/v", "Avatarana", "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            Ok(false)
        }
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let agents_dir = home.join("Library/LaunchAgents");
        let plist_path = agents_dir.join("org.avatarana.desktop.plist");
        if enabled {
            let current_exe = std::env::current_exe().map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("cannot locate Avatarana executable: {e}"),
            })?;
            std::fs::create_dir_all(&agents_dir).map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed creating LaunchAgents dir: {e}"),
            })?;
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
  <key>Label</key><string>org.avatarana.desktop</string>\n\
  <key>ProgramArguments</key>\n\
  <array>\n\
    <string>{}</string>\n\
    <string>--mini-only</string>\n\
  </array>\n\
  <key>RunAtLoad</key><true/>\n\
</dict>\n\
</plist>\n",
                current_exe.display()
            );
            std::fs::write(&plist_path, plist).map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed writing macOS LaunchAgent plist: {e}"),
            })?;
            Ok(true)
        } else {
            let _ = std::fs::remove_file(&plist_path);
            Ok(false)
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = enabled;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_chromium_extension_ids() {
        assert_eq!(
            validate_chromium_extension_id(None).unwrap(),
            DEFAULT_CHROMIUM_EXT_ID
        );
        assert!(validate_chromium_extension_id(Some("too-short")).is_err());
        assert!(validate_chromium_extension_id(Some("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")).is_err());
    }

    #[test]
    fn client_native_framing_interoperates_with_host_codec() {
        let req = NativeRequest {
            version: PROTOCOL_VERSION,
            id: "ping-1".into(),
            kind: "ping".into(),
            payload: serde_json::json!({}),
        };
        let mut wire = Vec::new();
        write_client_native_request(&mut wire, &req).unwrap();
        let parsed = avatarana_browser::read_native_message(&mut wire.as_slice())
            .unwrap()
            .unwrap();
        assert_eq!(parsed.id, "ping-1");
        assert_eq!(parsed.kind, "ping");

        let resp = NativeResponse::success("ping-1", serde_json::json!({"pong": true}));
        let mut resp_wire = Vec::new();
        avatarana_browser::write_native_message(&mut resp_wire, &resp).unwrap();
        let parsed_resp = read_client_native_response(&mut resp_wire.as_slice()).unwrap();
        assert!(parsed_resp.ok);
        assert_eq!(parsed_resp.id, "ping-1");
    }
}
