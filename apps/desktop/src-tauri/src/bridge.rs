use avatarana_app::AvataranaApp;
use avatarana_browser::{
    bridge_descriptor_path, BridgeDescriptor, NativeRequest, NativeResponse, BRIDGE_TOKEN_HEADER,
};
use avatarana_domain::DomainError;
use avatarana_security::{sanitize_filename, validate_download_url};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use subtle::ConstantTimeEq;
use tauri::{AppHandle, Emitter};
use tokio::net::TcpListener;
use tracing::{error, info};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingDownloadPrompt {
    pub prompt_id: String,
    pub browser_download_id: Option<i64>,
    pub url: String,
    pub file_name: Option<String>,
    pub file_size: Option<u64>,
    pub mime: Option<String>,
    pub referrer: Option<String>,
}

#[derive(Clone)]
struct BridgeState {
    app: AvataranaApp,
    token: String,
    desktop_handle: Option<AppHandle>,
    pending_prompts: Arc<Mutex<Vec<IncomingDownloadPrompt>>>,
}

/// Active handle for the loopback Desktop bridge; removes the descriptor file on cleanup.
pub struct DesktopBridgeHandle {
    descriptor_path: PathBuf,
    descriptor: BridgeDescriptor,
}

impl DesktopBridgeHandle {
    #[cfg(test)]
    #[must_use]
    pub fn descriptor(&self) -> &BridgeDescriptor {
        &self.descriptor
    }

    /// Removes `desktop-bridge.json` if it still belongs to this process instance.
    pub fn cleanup(&self) {
        if let Some(current) = avatarana_browser::read_bridge_descriptor(&self.descriptor_path) {
            if current.pid == self.descriptor.pid && current.token == self.descriptor.token {
                let _ = std::fs::remove_file(&self.descriptor_path);
            }
        }
    }
}

impl Drop for DesktopBridgeHandle {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn build_router(state: BridgeState) -> Router {
    Router::new()
        .route("/native", post(handle_native_post))
        .with_state(state)
}

async fn handle_native_post(
    State(state): State<BridgeState>,
    headers: HeaderMap,
    Json(req): Json<NativeRequest>,
) -> Result<Json<NativeResponse>, StatusCode> {
    let supplied = headers
        .get(BRIDGE_TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let a = supplied.as_bytes();
    let b = state.token.as_bytes();
    if a.len() != b.len() || !bool::from(a.ct_eq(b)) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    if req.kind == "prompt_download" || req.kind == "update_download_prompt" {
        let resp = handle_download_prompt(&state, &req);
        return Ok(Json(resp));
    }

    if req.kind == "open_mini_download" {
        let Some(dl_id) = req.payload.get("downloadId").and_then(|v| v.as_str()) else {
            return Ok(Json(NativeResponse::failure(
                &req.id,
                &DomainError::Validation("missing downloadId".into()),
            )));
        };
        if let Some(ref handle) = state.desktop_handle {
            if let Err(err) = crate::open_or_focus_mini_window(handle, dl_id) {
                return Ok(Json(NativeResponse::failure(
                    &req.id,
                    &DomainError::Validation(err.message),
                )));
            }
        }
        return Ok(Json(NativeResponse::success(
            &req.id,
            serde_json::json!({ "opened": true, "downloadId": dl_id }),
        )));
    }

    if req.kind == "show_main_window" {
        if let Some(ref handle) = state.desktop_handle {
            crate::show_main_window_internal(handle);
        }
        return Ok(Json(NativeResponse::success(
            &req.id,
            serde_json::json!({ "shown": true }),
        )));
    }

    let wants_mini = matches!(req.kind.as_str(), "add_download" | "download_media")
        && req
            .payload
            .get("openMini")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

    let resp = state.app.dispatch_native_request(req).await;
    if wants_mini && resp.ok {
        let show_mini = state
            .app
            .get_settings()
            .await
            .map(|s| s.show_mini_window)
            .unwrap_or(true);
        if show_mini {
            if let (Some(handle), Some(dl_id)) = (
                state.desktop_handle.as_ref(),
                resp.result
                    .as_ref()
                    .and_then(|r| r.get("downloadId"))
                    .and_then(|v| v.as_str()),
            ) {
                let _ = crate::open_or_focus_mini_window(handle, dl_id);
            }
        }
    }
    Ok(Json(resp))
}

fn handle_download_prompt(state: &BridgeState, req: &NativeRequest) -> NativeResponse {
    let raw_url = req
        .payload
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if let Err(err) = validate_download_url(raw_url) {
        return NativeResponse::failure(&req.id, &err);
    }

    let browser_download_id = req
        .payload
        .get("browserDownloadId")
        .and_then(|v| v.as_i64());
    let file_name = req
        .payload
        .get("fileName")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_filename(s, "download.bin"));
    let file_size = req
        .payload
        .get("fileSize")
        .and_then(|v| v.as_u64())
        .filter(|n| *n > 0);
    let mime = req
        .payload
        .get("mime")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let referrer = req
        .payload
        .get("referrer")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let mut prompt = IncomingDownloadPrompt {
        prompt_id: Uuid::new_v4().to_string(),
        browser_download_id,
        url: raw_url.to_string(),
        file_name,
        file_size,
        mime,
        referrer,
    };

    let Ok(mut guard) = state.pending_prompts.lock() else {
        return NativeResponse::failure(
            &req.id,
            &DomainError::Internal("prompt queue lock poisoned".into()),
        );
    };

    if req.kind == "update_download_prompt" {
        if let Some(existing) = browser_download_id.and_then(|bid| {
            guard
                .iter_mut()
                .find(|p| p.browser_download_id == Some(bid))
        }) {
            existing.url = prompt.url.clone();
            if prompt.file_name.is_some() {
                existing.file_name = prompt.file_name.clone();
            }
            if prompt.file_size.is_some() {
                existing.file_size = prompt.file_size;
            }
            if prompt.mime.is_some() {
                existing.mime = prompt.mime.clone();
            }
            prompt = existing.clone();
        }
    } else if let Some(bid) = browser_download_id {
        guard.retain(|p| p.browser_download_id != Some(bid));
        guard.push(prompt.clone());
    } else {
        guard.push(prompt.clone());
    }
    drop(guard);

    if let Some(ref handle) = state.desktop_handle {
        if req.kind == "update_download_prompt" {
            let _ = handle.emit("avatarana:prompt-download-updated", &prompt);
        } else {
            let _ = crate::open_or_focus_mini_prompt_window(handle, &prompt);
        }
    }

    NativeResponse::success(
        &req.id,
        serde_json::json!({
            "promptedInDesktop": true,
            "promptId": prompt.prompt_id,
        }),
    )
}

/// Starts the loopback-only HTTP bridge on `127.0.0.1:0` and writes `desktop-bridge.json`.
#[cfg(test)]
pub async fn start_desktop_bridge(
    app: AvataranaApp,
    db_path: &Path,
) -> std::io::Result<DesktopBridgeHandle> {
    start_desktop_bridge_with_desktop(app, db_path, None, Arc::new(Mutex::new(Vec::new()))).await
}

/// Starts the loopback HTTP bridge wired to the Desktop UI window handle and incoming prompt queue.
pub async fn start_desktop_bridge_with_desktop(
    app: AvataranaApp,
    db_path: &Path,
    desktop_handle: Option<AppHandle>,
    pending_prompts: Arc<Mutex<Vec<IncomingDownloadPrompt>>>,
) -> std::io::Result<DesktopBridgeHandle> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = listener.local_addr()?.port();
    let token = generate_token();
    let descriptor_path = bridge_descriptor_path(db_path);
    let descriptor = BridgeDescriptor {
        port,
        token: token.clone(),
        pid: std::process::id(),
    };

    if let Some(parent) = descriptor_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(&descriptor)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(&descriptor_path, json)?;

    info!(
        "Desktop native bridge listening on 127.0.0.1:{port} ({})",
        descriptor_path.display()
    );

    let state = BridgeState {
        app,
        token,
        desktop_handle,
        pending_prompts,
    };
    tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, build_router(state)).await {
            error!("Desktop native bridge terminated unexpectedly: {err}");
        }
    });

    Ok(DesktopBridgeHandle {
        descriptor_path,
        descriptor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn bridge_requires_token_and_dispatches_ping() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("avatarana.db");
        let app = AvataranaApp::open_in_memory(dir.path().to_path_buf())
            .await
            .unwrap();
        let handle = start_desktop_bridge(app, &db_path).await.unwrap();
        let url = format!("http://127.0.0.1:{}/native", handle.descriptor().port);
        let req = NativeRequest {
            version: 1,
            id: "test-1".into(),
            kind: "ping".into(),
            payload: serde_json::json!({}),
        };

        let client = reqwest::Client::new();
        let req_bytes = serde_json::to_vec(&req).unwrap();
        let unauth = client
            .post(&url)
            .header("content-type", "application/json")
            .body(req_bytes.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status(), reqwest::StatusCode::UNAUTHORIZED);

        let authed = client
            .post(&url)
            .header(BRIDGE_TOKEN_HEADER, &handle.descriptor().token)
            .header("content-type", "application/json")
            .body(req_bytes)
            .send()
            .await
            .unwrap();
        assert_eq!(authed.status(), reqwest::StatusCode::OK);
        let bytes = authed.bytes().await.unwrap();
        let body: NativeResponse = serde_json::from_slice(&bytes).unwrap();
        assert!(body.ok);
        assert_eq!(body.result.unwrap()["connected"], true);

        let bad_prompt = NativeRequest {
            version: 1,
            id: "test-prompt-bad".into(),
            kind: "prompt_download".into(),
            payload: serde_json::json!({ "url": "file:///etc/passwd" }),
        };
        let bad_bytes = client
            .post(&url)
            .header(BRIDGE_TOKEN_HEADER, &handle.descriptor().token)
            .header("content-type", "application/json")
            .body(serde_json::to_vec(&bad_prompt).unwrap())
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        let bad_resp: NativeResponse = serde_json::from_slice(&bad_bytes).unwrap();
        assert!(!bad_resp.ok);

        let good_prompt = NativeRequest {
            version: 1,
            id: "test-prompt-ok".into(),
            kind: "prompt_download".into(),
            payload: serde_json::json!({
                "browserDownloadId": 77,
                "url": "https://cdn.example.com/setup.exe",
                "fileName": "../evil/setup.exe",
                "fileSize": 102400
            }),
        };
        let good_bytes = client
            .post(&url)
            .header(BRIDGE_TOKEN_HEADER, &handle.descriptor().token)
            .header("content-type", "application/json")
            .body(serde_json::to_vec(&good_prompt).unwrap())
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        let good_resp: NativeResponse = serde_json::from_slice(&good_bytes).unwrap();
        assert!(good_resp.ok);
        assert_eq!(good_resp.result.unwrap()["promptedInDesktop"], true);

        handle.cleanup();
        assert!(!db_path.with_file_name("desktop-bridge.json").exists());
    }
}
