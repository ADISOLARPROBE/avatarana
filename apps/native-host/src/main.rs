use avatarana_app::{AvataranaApp, AvataranaPaths};
use avatarana_browser::{
    bridge_descriptor_path, read_bridge_descriptor, read_native_message, write_native_message,
    NativeRequest, NativeResponse, BRIDGE_TOKEN_HEADER, PROTOCOL_VERSION,
};
use std::io::{stdin, stdout};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

#[cfg(target_os = "windows")]
const DESKTOP_BINARY_NAME: &str = "avatarana-desktop.exe";
#[cfg(not(target_os = "windows"))]
const DESKTOP_BINARY_NAME: &str = "avatarana-desktop";

fn sibling_desktop_binary() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let candidate = exe.parent()?.join(DESKTOP_BINARY_NAME);
    candidate.is_file().then_some(candidate)
}

async fn spawn_mini_desktop_and_wait_for_bridge(
    client: &reqwest::Client,
    bridge_path: &Path,
) -> bool {
    let Some(desktop_bin) = sibling_desktop_binary() else {
        return false;
    };

    let launch_lock_path = bridge_path.with_file_name("desktop-launch.lock");
    let _launch_guard = acquire_headless_lock(&launch_lock_path);
    if _launch_guard.is_some() {
        let instance_lock_path = bridge_path.with_file_name("desktop-instance.lock");
        let desktop_already_locked = acquire_headless_lock(&instance_lock_path).is_none();
        if !desktop_already_locked {
            let mut cmd = std::process::Command::new(&desktop_bin);
            cmd.arg("--mini-only")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let _ = cmd.spawn();
        }
    }

    let ping_req = NativeRequest {
        version: PROTOCOL_VERSION,
        id: "mini-bridge-ping".into(),
        kind: "ping".into(),
        payload: serde_json::json!({}),
    };

    for _ in 0..80 {
        tokio::time::sleep(Duration::from_millis(60)).await;
        if let Some(resp) = forward_to_bridge(client, bridge_path, &ping_req).await {
            if resp.ok {
                return true;
            }
        }
    }
    false
}

async fn forward_to_bridge(
    client: &reqwest::Client,
    bridge_path: &Path,
    req: &NativeRequest,
) -> Option<NativeResponse> {
    let desc = read_bridge_descriptor(bridge_path)?;
    let url = format!("http://127.0.0.1:{}/native", desc.port);
    let body = serde_json::to_vec(req).ok()?;
    let response = client
        .post(url)
        .header(BRIDGE_TOKEN_HEADER, &desc.token)
        .header("content-type", "application/json")
        .body(body)
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    serde_json::from_slice::<NativeResponse>(&bytes).ok()
}

async fn drain_local_downloads(app: &AvataranaApp) {
    loop {
        match app.get_application_status().await {
            Ok(status) if status.active_downloads > 0 || status.queued_downloads > 0 => {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            _ => break,
        }
    }
}

fn acquire_headless_lock(lock_path: &Path) -> Option<std::fs::File> {
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).truncate(false).read(true).write(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(0);
    }
    opts.open(lock_path).ok()
}

#[tokio::main]
async fn main() {
    let paths = AvataranaPaths::system_default(None);
    let bridge_path = bridge_descriptor_path(&paths.db_path);
    let client = match reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            let mut out = stdout().lock();
            let domain_err = avatarana_domain::DomainError::Internal(err.to_string());
            let _ = write_native_message(&mut out, &NativeResponse::failure("init", &domain_err));
            std::process::exit(1);
        }
    };

    let mut local_app: Option<AvataranaApp> = None;
    let mut _headless_guard: Option<std::fs::File> = None;

    loop {
        let read_result = {
            let mut input = stdin().lock();
            read_native_message(&mut input)
        };

        match read_result {
            Ok(Some(req)) => {
                let req_id = req.id.clone();

                let resp = if let Some(bridged) =
                    forward_to_bridge(&client, &bridge_path, &req).await
                {
                    bridged
                } else {
                    let wants_mini =
                        matches!(
                            req.kind.as_str(),
                            "prompt_download" | "update_download_prompt"
                        ) || (matches!(req.kind.as_str(), "add_download" | "download_media")
                            && req
                                .payload
                                .get("openMini")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false));

                    let mut bridged_after_mini = None;
                    if wants_mini
                        && local_app.is_none()
                        && spawn_mini_desktop_and_wait_for_bridge(&client, &bridge_path).await
                    {
                        bridged_after_mini = forward_to_bridge(&client, &bridge_path, &req).await;
                    }

                    if let Some(bridged) = bridged_after_mini {
                        bridged
                    } else {
                        let app = match local_app.as_ref() {
                            Some(app) => app,
                            None => {
                                let is_write = matches!(
                                    req.kind.as_str(),
                                    "add_download" | "download_media" | "detect_media"
                                );
                                let opened = if is_write {
                                    let lock_path =
                                        bridge_path.with_file_name("native-host-active.lock");
                                    _headless_guard = acquire_headless_lock(&lock_path);
                                    if _headless_guard.is_some() {
                                        AvataranaApp::open(paths.clone()).await
                                    } else {
                                        AvataranaApp::open_without_recovery(paths.clone()).await
                                    }
                                } else {
                                    AvataranaApp::open_without_recovery(paths.clone()).await
                                };
                                match opened {
                                    Ok(app) => {
                                        local_app = Some(app);
                                        local_app.as_ref().expect("local_app initialized")
                                    }
                                    Err(err) => {
                                        let mut out = stdout().lock();
                                        let _ = write_native_message(
                                            &mut out,
                                            &NativeResponse::failure(req_id, &err),
                                        );
                                        break;
                                    }
                                }
                            }
                        };
                        app.dispatch_native_request(req).await
                    }
                };

                let write_ok = {
                    let mut out = stdout().lock();
                    write_native_message(&mut out, &resp).is_ok()
                };
                if !write_ok {
                    break;
                }
            }
            Ok(None) => break,
            Err(err) => {
                let mut out = stdout().lock();
                let _ = write_native_message(&mut out, &NativeResponse::failure("protocol", &err));
                break;
            }
        }
    }

    if let Some(app) = local_app {
        drain_local_downloads(&app).await;
    }
}
