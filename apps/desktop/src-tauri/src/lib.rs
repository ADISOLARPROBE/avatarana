mod bridge;
mod browser_setup;

use avatarana_app::{AvataranaApp, AvataranaPaths};
use avatarana_domain::{
    AddDownloadRequest, AddTorrentRequest, ApiTokenRecord, AppSettings, ApplicationStatus,
    Category, CrawlDetail, CrawlJob, CreateApiTokenRequest, CreateCategoryRequest,
    CreateQueueRequest, CreatedApiToken, DomainError, Download, DownloadDetail,
    DownloadEventRecord, DownloadFilter, DownloadId, DownloadMediaRequest, InstallPluginRequest,
    MediaAsset, PluginHookResult, PluginRecord, ProbeMediaRequest, Queue, QueueDetail,
    SecurityAuditRecord, StartCrawlRequest, TorrentJob, UpdateQueueRequest, UpdateSettingsRequest,
    UpdateTorrentLimitsRequest,
};
use serde::Serialize;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tracing::error;
use uuid::Uuid;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: String,
    pub message: String,
}

impl From<DomainError> for CommandError {
    fn from(err: DomainError) -> Self {
        Self {
            code: err.code().to_string(),
            message: err.to_string(),
        }
    }
}

struct AppState {
    app: AvataranaApp,
    _bridge: Option<bridge::DesktopBridgeHandle>,
    pending_prompts: Arc<Mutex<Vec<bridge::IncomingDownloadPrompt>>>,
}

fn parse_id(raw: &str) -> Result<DownloadId, CommandError> {
    DownloadId::from_str(raw.trim()).map_err(|_| CommandError {
        code: "VALIDATION_ERROR".into(),
        message: format!("invalid download id '{raw}'"),
    })
}

#[tauri::command]
async fn add_download(
    state: State<'_, AppState>,
    request: AddDownloadRequest,
) -> Result<Download, CommandError> {
    state.app.add_download(request).await.map_err(Into::into)
}

#[tauri::command]
async fn pause_download(
    state: State<'_, AppState>,
    download_id: String,
) -> Result<Download, CommandError> {
    state
        .app
        .pause_download(parse_id(&download_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn resume_download(
    state: State<'_, AppState>,
    download_id: String,
) -> Result<Download, CommandError> {
    state
        .app
        .resume_download(parse_id(&download_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn cancel_download(
    state: State<'_, AppState>,
    download_id: String,
) -> Result<Download, CommandError> {
    state
        .app
        .cancel_download(parse_id(&download_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn retry_download(
    state: State<'_, AppState>,
    download_id: String,
) -> Result<Download, CommandError> {
    state
        .app
        .retry_download(parse_id(&download_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn remove_download(
    state: State<'_, AppState>,
    download_id: String,
    delete_file: bool,
) -> Result<(), CommandError> {
    state
        .app
        .remove_download(parse_id(&download_id)?, delete_file)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn pause_all(state: State<'_, AppState>) -> Result<Vec<Download>, CommandError> {
    state.app.pause_all().await.map_err(Into::into)
}

#[tauri::command]
async fn resume_all(state: State<'_, AppState>) -> Result<Vec<Download>, CommandError> {
    state.app.resume_all().await.map_err(Into::into)
}

#[tauri::command]
async fn get_download(
    state: State<'_, AppState>,
    download_id: String,
) -> Result<DownloadDetail, CommandError> {
    state
        .app
        .get_download(parse_id(&download_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn list_downloads(
    state: State<'_, AppState>,
    filter: Option<DownloadFilter>,
) -> Result<Vec<Download>, CommandError> {
    state
        .app
        .list_downloads(filter.unwrap_or_default())
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn list_categories(state: State<'_, AppState>) -> Result<Vec<Category>, CommandError> {
    state.app.list_categories().await.map_err(Into::into)
}

#[tauri::command]
async fn create_category(
    state: State<'_, AppState>,
    request: CreateCategoryRequest,
) -> Result<Category, CommandError> {
    state.app.create_category(request).await.map_err(Into::into)
}

#[tauri::command]
async fn update_category_dir(
    state: State<'_, AppState>,
    category_id: String,
    default_dir: String,
) -> Result<Category, CommandError> {
    state
        .app
        .update_category_dir(&category_id, &default_dir)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn check_db_integrity(state: State<'_, AppState>) -> Result<String, CommandError> {
    state.app.check_db_integrity().await.map_err(Into::into)
}

#[tauri::command]
async fn vacuum_db(state: State<'_, AppState>) -> Result<(), CommandError> {
    state.app.vacuum_db().await.map_err(Into::into)
}

#[tauri::command]
async fn cleanup_old_history(
    state: State<'_, AppState>,
    older_than_days: u32,
) -> Result<u64, CommandError> {
    state
        .app
        .cleanup_old_history(older_than_days)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn export_settings_json(state: State<'_, AppState>) -> Result<String, CommandError> {
    state.app.export_settings_json().await.map_err(Into::into)
}

#[tauri::command]
async fn import_settings_json(
    state: State<'_, AppState>,
    raw_json: String,
) -> Result<AppSettings, CommandError> {
    state
        .app
        .import_settings_json(&raw_json)
        .await
        .map_err(Into::into)
}

#[tauri::command]
fn open_logs_folder() -> Result<(), CommandError> {
    let paths = AvataranaPaths::system_default(None);
    let logs_dir = paths
        .db_path
        .parent()
        .map(|p| p.join("logs"))
        .unwrap_or_else(|| std::env::temp_dir().join("avatarana-logs"));
    let _ = std::fs::create_dir_all(&logs_dir);
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&logs_dir)
            .spawn()
            .map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed opening logs folder: {e}"),
            })?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&logs_dir)
            .spawn()
            .map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed opening logs folder: {e}"),
            })?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&logs_dir)
            .spawn()
            .map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed opening logs folder: {e}"),
            })?;
    }
    Ok(())
}

#[tauri::command]
fn default_download_dir() -> String {
    AvataranaPaths::system_default(None)
        .default_download_dir
        .to_string_lossy()
        .to_string()
}

#[tauri::command]
fn validate_writable_dir(path: String) -> Result<String, CommandError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(CommandError {
            code: "VALIDATION_ERROR".into(),
            message: "Folder path cannot be empty.".into(),
        });
    }
    let dir = PathBuf::from(trimmed);
    std::fs::create_dir_all(&dir).map_err(|e| CommandError {
        code: "STORAGE_ERROR".into(),
        message: format!("Cannot access or create folder '{}': {e}", dir.display()),
    })?;
    let probe = dir.join(format!(".avatarana-write-test-{}", Uuid::new_v4()));
    std::fs::write(&probe, b"ok").map_err(|e| CommandError {
        code: "STORAGE_ERROR".into(),
        message: format!("Folder '{}' is not writable: {e}", dir.display()),
    })?;
    let _ = std::fs::remove_file(&probe);
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
async fn pick_executable(initial_path: Option<String>) -> Result<Option<String>, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let script = "Add-Type -AssemblyName System.Windows.Forms; \
                $d = New-Object System.Windows.Forms.OpenFileDialog; \
                $d.Title = 'Select Application'; \
                $d.Filter = 'Applications (*.exe;*.cmd;*.bat)|*.exe;*.cmd;*.bat|All files (*.*)|*.*'; \
                if ($env:AV_INIT_APP -and (Test-Path $env:AV_INIT_APP)) { $d.InitialDirectory = Split-Path -Parent $env:AV_INIT_APP }; \
                if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.FileName }";
            let mut cmd = std::process::Command::new("powershell");
            cmd.args(["-NoProfile", "-STA", "-Command", script])
                .creation_flags(CREATE_NO_WINDOW);
            if let Some(p) = initial_path.filter(|s| !s.trim().is_empty()) {
                cmd.env("AV_INIT_APP", p);
            }
            let out = cmd.output().map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed opening application picker: {e}"),
            })?;
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok((!path.is_empty()).then_some(path));
        }
        #[cfg(target_os = "macos")]
        {
            let _ = initial_path;
            let out = std::process::Command::new("osascript")
                .args([
                    "-e",
                    "POSIX path of (choose file with prompt \"Select Application\")",
                ])
                .output()
                .map_err(|e| CommandError {
                    code: "STORAGE_ERROR".into(),
                    message: format!("failed opening application picker: {e}"),
                })?;
            if !out.status.success() {
                return Ok(None);
            }
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok((!path.is_empty()).then_some(path));
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = initial_path;
            let out = std::process::Command::new("zenity")
                .args(["--file-selection", "--title=Select Application"])
                .output();
            if let Ok(o) = out {
                if o.status.success() {
                    let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    if !path.is_empty() {
                        return Ok(Some(path));
                    }
                }
                return Ok(None);
            }
            let out2 = std::process::Command::new("kdialog")
                .args(["--getopenfilename", "."])
                .output()
                .map_err(|e| CommandError {
                    code: "STORAGE_ERROR".into(),
                    message: format!("no file picker found (install zenity or kdialog): {e}"),
                })?;
            if !out2.status.success() {
                return Ok(None);
            }
            let path = String::from_utf8_lossy(&out2.stdout).trim().to_string();
            Ok((!path.is_empty()).then_some(path))
        }
    })
    .await
    .map_err(|e| CommandError {
        code: "INTERNAL_ERROR".into(),
        message: format!("application picker task failed: {e}"),
    })?
}

#[tauri::command]
fn open_file_with(path: String, app_path: Option<String>) -> Result<(), CommandError> {
    let target = PathBuf::from(path.trim());
    if !target.exists() {
        return Err(CommandError {
            code: "NOT_FOUND".into(),
            message: format!("File not found: {}", target.display()),
        });
    }
    let custom = app_path.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if let Some(exe) = custom {
        let exe_path = PathBuf::from(&exe);
        if !exe_path.exists() {
            return Err(CommandError {
                code: "NOT_FOUND".into(),
                message: format!("Configured application not found: {}", exe_path.display()),
            });
        }
        #[cfg(target_os = "macos")]
        {
            if exe_path.extension().and_then(|e| e.to_str()) == Some("app") {
                std::process::Command::new("open")
                    .args(["-a", &exe])
                    .arg(&target)
                    .spawn()
                    .map_err(|e| CommandError {
                        code: "INTERNAL_ERROR".into(),
                        message: format!("failed launching application: {e}"),
                    })?;
                return Ok(());
            }
        }
        std::process::Command::new(&exe_path)
            .arg(&target)
            .spawn()
            .map_err(|e| CommandError {
                code: "INTERNAL_ERROR".into(),
                message: format!("failed launching '{}': {e}", exe_path.display()),
            })?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(&target)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| CommandError {
                code: "INTERNAL_ERROR".into(),
                message: format!("failed opening file: {e}"),
            })?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(|e| CommandError {
                code: "INTERNAL_ERROR".into(),
                message: format!("failed opening file: {e}"),
            })?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| CommandError {
                code: "INTERNAL_ERROR".into(),
                message: format!("failed opening file: {e}"),
            })?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstagramMediaItem {
    pub index: usize,
    pub id: String,
    pub title: String,
    pub kind: String,
    pub url: String,
    pub thumbnail: Option<String>,
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub ext: Option<String>,
}

#[tauri::command]
async fn inspect_instagram_url(url: String) -> Result<Vec<InstagramMediaItem>, CommandError> {
    let trimmed = url.trim().to_string();
    if !avatarana_app::is_instagram_media_url(&trimmed) {
        return Err(CommandError {
            code: "VALIDATION_ERROR".into(),
            message: "Enter a valid public Instagram Reel or post URL (instagram.com/reel/... or instagram.com/p/...).".into(),
        });
    }
    tauri::async_runtime::spawn_blocking(move || {
        let Some(ytdlp) = avatarana_app::resolve_tool_binary("yt-dlp", "--version") else {
            return Err(CommandError {
                code: "TOOL_MISSING".into(),
                message: "HD Media Engine (yt-dlp) is not installed. Enable it in Settings → Media Capture.".into(),
            });
        };
        let mut cmd = std::process::Command::new(ytdlp);
        cmd.args([
            "--dump-json",
            "--yes-playlist",
            "--no-warnings",
            "--no-check-formats",
            &trimmed,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output().map_err(|e| CommandError {
            code: "INTERNAL_ERROR".into(),
            message: format!("failed running media extractor: {e}"),
        })?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let lower = stderr.to_ascii_lowercase();
            let message = if lower.contains("login")
                || lower.contains("private")
                || lower.contains("cookies")
                || lower.contains("rate-limit")
                || lower.contains("unauthorized")
            {
                "This Instagram post is private, requires login, or is temporarily unavailable. Only publicly accessible posts are supported.".into()
            } else if stderr.is_empty() {
                "Could not retrieve media metadata from Instagram.".into()
            } else {
                stderr.lines().last().unwrap_or(&stderr).to_string()
            };
            return Err(CommandError {
                code: "MEDIA_ERROR".into(),
                message,
            });
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut items = Vec::new();
        for (i, line) in stdout.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            // Pick the best direct downloadable media URL (avoid falling back to Instagram HTML webpage).
            let mut resolved_url: Option<String> = None;
            let mut resolved_ext: Option<String> = v
                .get("ext")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            let mut resolved_w = v.get("width").and_then(|x| x.as_u64()).map(|n| n as u32);
            let mut resolved_h = v.get("height").and_then(|x| x.as_u64()).map(|n| n as u32);

            if let Some(formats) = v.get("formats").and_then(|x| x.as_array()) {
                // 1) Prefer highest-resolution progressive MP4/video+audio HTTP format.
                let mut best_prog: Option<(u64, String, Option<String>, Option<u32>, Option<u32>)> = None;
                let mut best_any: Option<(u64, String, Option<String>, Option<u32>, Option<u32>)> = None;
                for fmt in formats {
                    let Some(fu) = fmt.get("url").and_then(|x| x.as_str()) else {
                        continue;
                    };
                    if !fu.starts_with("http://") && !fu.starts_with("https://") {
                        continue;
                    }
                    let proto = fmt.get("protocol").and_then(|x| x.as_str()).unwrap_or("");
                    if proto.contains("m3u8") || proto.contains("dash") {
                        continue;
                    }
                    let vc = fmt.get("vcodec").and_then(|x| x.as_str()).unwrap_or("none");
                    let ac = fmt.get("acodec").and_then(|x| x.as_str()).unwrap_or("none");
                    let fw = fmt.get("width").and_then(|x| x.as_u64()).unwrap_or(0);
                    let fh = fmt.get("height").and_then(|x| x.as_u64()).unwrap_or(0);
                    let score = fh * 10_000 + fw;
                    let fext = fmt.get("ext").and_then(|x| x.as_str()).map(|s| s.to_string());
                    let cand = (
                        score,
                        fu.to_string(),
                        fext,
                        (fw > 0).then_some(fw as u32),
                        (fh > 0).then_some(fh as u32),
                    );
                    if vc != "none" && ac != "none" {
                        if best_prog.as_ref().map(|b| score > b.0).unwrap_or(true) {
                            best_prog = Some(cand.clone());
                        }
                    }
                    if vc != "none" && best_any.as_ref().map(|b| score > b.0).unwrap_or(true) {
                        best_any = Some(cand);
                    }
                }
                if let Some((_, u, fe, fw, fh)) = best_prog.or(best_any) {
                    resolved_url = Some(u);
                    if fe.is_some() {
                        resolved_ext = fe;
                    }
                    if fw.is_some() {
                        resolved_w = fw;
                    }
                    if fh.is_some() {
                        resolved_h = fh;
                    }
                }
            }

            if resolved_url.is_none() {
                if let Some(top_url) = v.get("url").and_then(|x| x.as_str()) {
                    if (top_url.starts_with("http://") || top_url.starts_with("https://"))
                        && !top_url.contains("instagram.com/reel/")
                        && !top_url.contains("instagram.com/p/")
                    {
                        resolved_url = Some(top_url.to_string());
                    }
                }
            }

            let Some(item_url) = resolved_url else {
                continue;
            };
            let vcodec = v.get("vcodec").and_then(|x| x.as_str()).unwrap_or("");
            let ext = resolved_ext;
            let ext_lower = ext.as_deref().unwrap_or("").to_ascii_lowercase();
            let is_image = vcodec == "none"
                && matches!(ext_lower.as_str(), "jpg" | "jpeg" | "png" | "webp");
            let id = v
                .get("id")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("ig-{}", i + 1));
            let title = v
                .get("title")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("Instagram item {}", i + 1));
            let thumbnail = v
                .get("thumbnail")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            let duration_secs = v.get("duration").and_then(|x| x.as_f64());
            let width = resolved_w;
            let height = resolved_h;
            items.push(InstagramMediaItem {
                index: i + 1,
                id,
                title,
                kind: if is_image { "image".into() } else { "video".into() },
                url: item_url,
                thumbnail,
                duration_secs,
                width,
                height,
                ext,
            });
        }
        if items.is_empty() {
            return Err(CommandError {
                code: "MEDIA_ERROR".into(),
                message: "No downloadable public media items were found at that Instagram URL.".into(),
            });
        }
        Ok(items)
    })
    .await
    .map_err(|e| CommandError {
        code: "INTERNAL_ERROR".into(),
        message: format!("Instagram inspect task failed: {e}"),
    })?
}

#[tauri::command]
async fn pick_folder(initial_dir: Option<String>) -> Result<Option<String>, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let script = "Add-Type -AssemblyName System.Windows.Forms; \
                $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
                $d.Description = 'Select Download Folder'; \
                $d.ShowNewFolderButton = $true; \
                if ($env:AV_INIT_DIR -and (Test-Path $env:AV_INIT_DIR)) { $d.SelectedPath = $env:AV_INIT_DIR }; \
                if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.SelectedPath }";
            let mut cmd = std::process::Command::new("powershell");
            cmd.args(["-NoProfile", "-STA", "-Command", script])
                .creation_flags(CREATE_NO_WINDOW);
            if let Some(dir) = initial_dir.filter(|s| !s.trim().is_empty()) {
                cmd.env("AV_INIT_DIR", dir);
            }
            let out = cmd.output().map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed opening folder picker: {e}"),
            })?;
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok((!path.is_empty()).then_some(path));
        }
        #[cfg(target_os = "macos")]
        {
            let _ = initial_dir;
            let out = std::process::Command::new("osascript")
                .args(["-e", "POSIX path of (choose folder with prompt \"Select Download Folder\")"])
                .output()
                .map_err(|e| CommandError {
                    code: "STORAGE_ERROR".into(),
                    message: format!("failed opening folder picker: {e}"),
                })?;
            if !out.status.success() {
                return Ok(None);
            }
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok((!path.is_empty()).then_some(path));
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = initial_dir;
            let out = std::process::Command::new("zenity")
                .args(["--file-selection", "--directory", "--title=Select Download Folder"])
                .output();
            if let Ok(o) = out {
                if o.status.success() {
                    let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    if !path.is_empty() {
                        return Ok(Some(path));
                    }
                }
                return Ok(None);
            }
            let out2 = std::process::Command::new("kdialog")
                .args(["--getexistingdirectory", "."])
                .output()
                .map_err(|e| CommandError {
                    code: "STORAGE_ERROR".into(),
                    message: format!("no folder picker found (install zenity or kdialog): {e}"),
                })?;
            if !out2.status.success() {
                return Ok(None);
            }
            let path = String::from_utf8_lossy(&out2.stdout).trim().to_string();
            Ok((!path.is_empty()).then_some(path))
        }
    })
    .await
    .map_err(|e| CommandError {
        code: "INTERNAL_ERROR".into(),
        message: format!("folder picker task failed: {e}"),
    })?
}

#[tauri::command]
async fn save_temp_torrent(file_name: String, bytes: Vec<u8>) -> Result<String, CommandError> {
    if bytes.is_empty() || bytes.len() > 20 * 1024 * 1024 {
        return Err(CommandError {
            code: "VALIDATION_ERROR".into(),
            message: "invalid .torrent file size".into(),
        });
    }
    let safe_name = avatarana_security::sanitize_filename(&file_name, "dropped.torrent");
    let final_name = if safe_name.to_ascii_lowercase().ends_with(".torrent") {
        safe_name
    } else {
        format!("{safe_name}.torrent")
    };
    let dir = std::env::temp_dir().join("avatarana-torrents");
    std::fs::create_dir_all(&dir).map_err(|e| CommandError {
        code: "STORAGE_ERROR".into(),
        message: format!("failed creating temp torrent dir: {e}"),
    })?;
    let path = dir.join(format!("{}-{final_name}", uuid::Uuid::new_v4()));
    std::fs::write(&path, bytes).map_err(|e| CommandError {
        code: "STORAGE_ERROR".into(),
        message: format!("failed saving dropped torrent: {e}"),
    })?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, CommandError> {
    state.app.get_settings().await.map_err(Into::into)
}

#[tauri::command]
async fn update_settings(
    state: State<'_, AppState>,
    request: UpdateSettingsRequest,
) -> Result<AppSettings, CommandError> {
    state.app.update_settings(request).await.map_err(Into::into)
}

#[tauri::command]
async fn get_application_status(
    state: State<'_, AppState>,
) -> Result<ApplicationStatus, CommandError> {
    state.app.get_application_status().await.map_err(Into::into)
}

#[tauri::command]
async fn list_recent_events(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<DownloadEventRecord>, CommandError> {
    state
        .app
        .list_recent_events(limit.unwrap_or(100))
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn open_containing_folder(
    state: State<'_, AppState>,
    download_id: String,
) -> Result<(), CommandError> {
    let detail = state.app.get_download(parse_id(&download_id)?).await?;
    let target = detail
        .download
        .output_path
        .unwrap_or(detail.download.output_dir);
    let path = PathBuf::from(&target);
    if !path.exists() {
        return Err(CommandError {
            code: "NOT_FOUND".into(),
            message: format!("path '{}' does not exist on disk", path.display()),
        });
    }

    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("explorer");
        if path.is_file() {
            cmd.arg("/select,").arg(&path);
        } else {
            cmd.arg(&path);
        }
        cmd.spawn().map_err(|e| CommandError {
            code: "STORAGE_ERROR".into(),
            message: format!("failed to launch explorer: {e}"),
        })?;
    }

    #[cfg(target_os = "linux")]
    {
        let folder = if path.is_file() {
            path.parent().unwrap_or(&path)
        } else {
            &path
        };
        std::process::Command::new("xdg-open")
            .arg(folder)
            .spawn()
            .map_err(|e| CommandError {
                code: "STORAGE_ERROR".into(),
                message: format!("failed to launch xdg-open: {e}"),
            })?;
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if path.is_file() {
            cmd.arg("-R").arg(&path);
        } else {
            cmd.arg(&path);
        }
        cmd.spawn().map_err(|e| CommandError {
            code: "STORAGE_ERROR".into(),
            message: format!("failed to launch Finder: {e}"),
        })?;
    }

    Ok(())
}

fn parse_uuid(raw: &str) -> Result<Uuid, CommandError> {
    Uuid::parse_str(raw.trim()).map_err(|_| CommandError {
        code: "VALIDATION_ERROR".into(),
        message: format!("invalid uuid '{raw}'"),
    })
}

#[tauri::command]
async fn find_duplicates(
    state: State<'_, AppState>,
    url: String,
) -> Result<Vec<Download>, CommandError> {
    state.app.find_duplicates(&url).await.map_err(Into::into)
}

#[tauri::command]
async fn export_downloads_json(state: State<'_, AppState>) -> Result<String, CommandError> {
    state.app.export_downloads_json().await.map_err(Into::into)
}

#[tauri::command]
async fn import_urls(
    state: State<'_, AppState>,
    urls: Vec<String>,
) -> Result<Vec<Download>, CommandError> {
    state.app.import_urls(urls).await.map_err(Into::into)
}

#[tauri::command]
async fn list_queues(state: State<'_, AppState>) -> Result<Vec<Queue>, CommandError> {
    state.app.list_queues().await.map_err(Into::into)
}

#[tauri::command]
async fn get_queue_detail(
    state: State<'_, AppState>,
    queue_id: String,
) -> Result<QueueDetail, CommandError> {
    state
        .app
        .get_queue_detail(&queue_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn create_queue(
    state: State<'_, AppState>,
    request: CreateQueueRequest,
) -> Result<Queue, CommandError> {
    state.app.create_queue(request).await.map_err(Into::into)
}

#[tauri::command]
async fn update_queue(
    state: State<'_, AppState>,
    queue_id: String,
    request: UpdateQueueRequest,
) -> Result<Queue, CommandError> {
    state
        .app
        .update_queue(&queue_id, request)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn delete_queue(state: State<'_, AppState>, queue_id: String) -> Result<(), CommandError> {
    state.app.delete_queue(&queue_id).await.map_err(Into::into)
}

#[tauri::command]
async fn start_queue(state: State<'_, AppState>, queue_id: String) -> Result<(), CommandError> {
    state.app.start_queue(&queue_id).await.map_err(Into::into)
}

#[tauri::command]
async fn stop_queue(state: State<'_, AppState>, queue_id: String) -> Result<(), CommandError> {
    state.app.stop_queue(&queue_id).await.map_err(Into::into)
}

#[tauri::command]
async fn probe_media(
    state: State<'_, AppState>,
    request: ProbeMediaRequest,
) -> Result<MediaAsset, CommandError> {
    state.app.probe_media(request).await.map_err(Into::into)
}

#[tauri::command]
async fn list_media_assets(state: State<'_, AppState>) -> Result<Vec<MediaAsset>, CommandError> {
    state.app.list_media_assets().await.map_err(Into::into)
}

#[tauri::command]
async fn download_media(
    state: State<'_, AppState>,
    request: DownloadMediaRequest,
) -> Result<String, CommandError> {
    state.app.download_media(request).await.map_err(Into::into)
}

#[tauri::command]
async fn start_crawl(
    state: State<'_, AppState>,
    request: StartCrawlRequest,
) -> Result<CrawlJob, CommandError> {
    state.app.start_crawl(request).await.map_err(Into::into)
}

#[tauri::command]
async fn list_crawl_jobs(state: State<'_, AppState>) -> Result<Vec<CrawlJob>, CommandError> {
    state.app.list_crawl_jobs().await.map_err(Into::into)
}

#[tauri::command]
async fn get_crawl_detail(
    state: State<'_, AppState>,
    crawl_job_id: String,
) -> Result<CrawlDetail, CommandError> {
    state
        .app
        .get_crawl_detail(parse_uuid(&crawl_job_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn queue_crawl_urls(
    state: State<'_, AppState>,
    crawl_job_id: String,
    crawl_url_ids: Vec<String>,
) -> Result<Vec<Download>, CommandError> {
    let mut parsed = Vec::with_capacity(crawl_url_ids.len());
    for raw in crawl_url_ids {
        parsed.push(parse_uuid(&raw)?);
    }
    state
        .app
        .queue_crawl_urls(parse_uuid(&crawl_job_id)?, parsed)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn delete_crawl_job(
    state: State<'_, AppState>,
    crawl_job_id: String,
) -> Result<(), CommandError> {
    state
        .app
        .delete_crawl_job(parse_uuid(&crawl_job_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn clear_crawl_jobs(state: State<'_, AppState>) -> Result<(), CommandError> {
    state.app.clear_crawl_jobs().await.map_err(Into::into)
}

#[tauri::command]
async fn add_torrent(
    state: State<'_, AppState>,
    request: AddTorrentRequest,
) -> Result<TorrentJob, CommandError> {
    state.app.add_torrent(request).await.map_err(Into::into)
}

#[tauri::command]
async fn list_torrents(state: State<'_, AppState>) -> Result<Vec<TorrentJob>, CommandError> {
    state.app.list_torrents().await.map_err(Into::into)
}

#[tauri::command]
async fn pause_torrent(
    state: State<'_, AppState>,
    torrent_id: String,
) -> Result<TorrentJob, CommandError> {
    state
        .app
        .pause_torrent(parse_uuid(&torrent_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn resume_torrent(
    state: State<'_, AppState>,
    torrent_id: String,
) -> Result<TorrentJob, CommandError> {
    state
        .app
        .resume_torrent(parse_uuid(&torrent_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn update_torrent_limits(
    state: State<'_, AppState>,
    torrent_id: String,
    request: UpdateTorrentLimitsRequest,
) -> Result<TorrentJob, CommandError> {
    state
        .app
        .update_torrent_limits(parse_uuid(&torrent_id)?, request)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn remove_torrent(
    state: State<'_, AppState>,
    torrent_id: String,
) -> Result<(), CommandError> {
    state
        .app
        .remove_torrent(parse_uuid(&torrent_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn create_api_token(
    state: State<'_, AppState>,
    request: CreateApiTokenRequest,
) -> Result<CreatedApiToken, CommandError> {
    state
        .app
        .create_api_token(request)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn list_api_tokens(state: State<'_, AppState>) -> Result<Vec<ApiTokenRecord>, CommandError> {
    state.app.list_api_tokens().await.map_err(Into::into)
}

#[tauri::command]
async fn revoke_api_token(
    state: State<'_, AppState>,
    token_id: String,
) -> Result<(), CommandError> {
    state
        .app
        .revoke_api_token(parse_uuid(&token_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn list_audit_logs(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<SecurityAuditRecord>, CommandError> {
    state
        .app
        .list_audit_logs(limit.unwrap_or(100))
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn install_plugin(
    state: State<'_, AppState>,
    request: InstallPluginRequest,
) -> Result<PluginRecord, CommandError> {
    state.app.install_plugin(request).await.map_err(Into::into)
}

#[tauri::command]
async fn list_plugins(state: State<'_, AppState>) -> Result<Vec<PluginRecord>, CommandError> {
    state.app.list_plugins().await.map_err(Into::into)
}

#[tauri::command]
async fn set_plugin_enabled(
    state: State<'_, AppState>,
    plugin_id: String,
    enabled: bool,
) -> Result<PluginRecord, CommandError> {
    state
        .app
        .set_plugin_enabled(parse_uuid(&plugin_id)?, enabled)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn run_plugin_hook(
    state: State<'_, AppState>,
    plugin_id: String,
    hook_name: String,
    arg: i32,
) -> Result<PluginHookResult, CommandError> {
    state
        .app
        .run_plugin_hook(parse_uuid(&plugin_id)?, &hook_name, arg)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn remove_plugin(state: State<'_, AppState>, plugin_id: String) -> Result<(), CommandError> {
    state
        .app
        .remove_plugin(parse_uuid(&plugin_id)?)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn register_browser_host(extension_id: Option<String>) -> Result<String, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        browser_setup::configure_or_repair_browsers(extension_id.as_deref())
            .map(|r| r.chromium_manifest_path)
    })
    .await
    .map_err(|e| CommandError {
        code: "INTERNAL_ERROR".into(),
        message: format!("browser setup task failed: {e}"),
    })?
}

#[tauri::command]
async fn expand_batch_urls(
    state: State<'_, AppState>,
    pattern: String,
) -> Result<Vec<String>, CommandError> {
    state.app.expand_batch_urls(&pattern).map_err(Into::into)
}

#[tauri::command]
async fn queue_batch_pattern(
    state: State<'_, AppState>,
    pattern: String,
) -> Result<Vec<Download>, CommandError> {
    state
        .app
        .queue_batch_pattern(&pattern)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn peek_remote_zip(
    state: State<'_, AppState>,
    url: String,
) -> Result<avatarana_app::zippeek::ZipPeekResult, CommandError> {
    state.app.peek_remote_zip(&url).await.map_err(Into::into)
}

#[tauri::command]
async fn probe_huggingface_model(
    state: State<'_, AppState>,
    repo_or_url: String,
    mirror_base: Option<String>,
    token: Option<String>,
) -> Result<avatarana_app::huggingface::HfModelInfo, CommandError> {
    state
        .app
        .probe_huggingface_model(&repo_or_url, mirror_base, token)
        .await
        .map_err(Into::into)
}

#[tauri::command]
async fn queue_huggingface_files(
    state: State<'_, AppState>,
    files: Vec<avatarana_app::huggingface::HfModelFile>,
) -> Result<Vec<Download>, CommandError> {
    state
        .app
        .queue_huggingface_files(files)
        .await
        .map_err(Into::into)
}

#[tauri::command]
fn external_tools_status(state: State<'_, AppState>) -> serde_json::Value {
    state.app.external_tools_status()
}

#[tauri::command]
async fn install_external_media_tools(
    state: State<'_, AppState>,
) -> Result<serde_json::Value, CommandError> {
    state
        .app
        .install_external_media_tools()
        .await
        .map_err(Into::into)
}

#[tauri::command]
fn get_prompt_by_id(
    state: State<'_, AppState>,
    prompt_id: String,
) -> Option<bridge::IncomingDownloadPrompt> {
    state
        .pending_prompts
        .lock()
        .ok()
        .and_then(|q| q.iter().find(|p| p.prompt_id == prompt_id).cloned())
}

#[tauri::command]
fn dismiss_prompt(state: State<'_, AppState>, prompt_id: String) {
    if let Ok(mut q) = state.pending_prompts.lock() {
        q.retain(|p| p.prompt_id != prompt_id);
    }
}

#[tauri::command]
fn take_pending_prompts(state: State<'_, AppState>) -> Vec<bridge::IncomingDownloadPrompt> {
    state
        .pending_prompts
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

#[tauri::command]
async fn get_browser_integration_report(
) -> Result<browser_setup::BrowserIntegrationReport, CommandError> {
    tauri::async_runtime::spawn_blocking(browser_setup::inspect_browser_integration)
        .await
        .map_err(|e| CommandError {
            code: "INTERNAL_ERROR".into(),
            message: format!("browser inspection task failed: {e}"),
        })?
}

#[tauri::command]
async fn repair_browser_integration(
    extension_id: Option<String>,
) -> Result<browser_setup::BrowserIntegrationReport, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        browser_setup::configure_or_repair_browsers(extension_id.as_deref())
    })
    .await
    .map_err(|e| CommandError {
        code: "INTERNAL_ERROR".into(),
        message: format!("browser repair task failed: {e}"),
    })?
}

#[tauri::command]
async fn unregister_browser_integration(
) -> Result<browser_setup::BrowserIntegrationReport, CommandError> {
    tauri::async_runtime::spawn_blocking(browser_setup::unregister_avatarana_browsers)
        .await
        .map_err(|e| CommandError {
            code: "INTERNAL_ERROR".into(),
            message: format!("browser unregister task failed: {e}"),
        })?
}

#[tauri::command]
async fn set_launch_at_login(enabled: bool) -> Result<bool, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        browser_setup::set_windows_launch_at_login(enabled)
    })
    .await
    .map_err(|e| CommandError {
        code: "INTERNAL_ERROR".into(),
        message: format!("launch-at-login task failed: {e}"),
    })?
}

#[tauri::command]
fn open_browser_extension_folder(browser_id: String) -> Result<(), CommandError> {
    browser_setup::open_extension_package_folder(&browser_id)
}

pub(crate) fn show_main_window_internal(app_handle: &AppHandle) {
    if let Some(win) = app_handle.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }

    if let Ok(win) = tauri::WebviewWindowBuilder::new(
        app_handle,
        "main",
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("Avatarana")
    .inner_size(1280.0, 820.0)
    .min_inner_size(960.0, 640.0)
    .center()
    .resizable(true)
    .background_color(tauri::window::Color(8, 8, 10, 255))
    .build()
    {
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub(crate) fn open_or_focus_mini_prompt_window(
    app_handle: &AppHandle,
    prompt: &bridge::IncomingDownloadPrompt,
) -> Result<(), CommandError> {
    let safe_label: String = prompt
        .prompt_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let label = format!("prompt-{safe_label}");
    if let Some(existing) = app_handle.get_webview_window(&label) {
        let _ = existing.show();
        let _ = existing.unminimize();
        let _ = existing.set_always_on_top(true);
        let _ = existing.set_always_on_top(false);
        let _ = existing.set_focus();
        return Ok(());
    }

    let url = format!("index.html?miniPrompt={}", safe_label);
    let win =
        tauri::WebviewWindowBuilder::new(app_handle, &label, tauri::WebviewUrl::App(url.into()))
            .title("Avatarana · Download")
            .inner_size(560.0, 500.0)
            .min_inner_size(460.0, 340.0)
            .center()
            .resizable(true)
            .background_color(tauri::window::Color(9, 9, 12, 255))
            .build()
            .map_err(|e| CommandError {
                code: "INTERNAL_ERROR".into(),
                message: format!("failed opening download prompt window: {e}"),
            })?;
    let _ = win.show();
    let _ = win.set_always_on_top(true);
    let _ = win.set_always_on_top(false);
    let _ = win.set_focus();
    Ok(())
}

pub(crate) fn open_or_focus_mini_window(
    app_handle: &AppHandle,
    download_id: &str,
) -> Result<(), CommandError> {
    let parsed = parse_id(download_id)?;
    let label = format!("mini-{}", parsed.0.simple());
    if let Some(existing) = app_handle.get_webview_window(&label) {
        let _ = existing.show();
        let _ = existing.unminimize();
        let _ = existing.set_focus();
        return Ok(());
    }

    let url = format!("index.html?miniDownload={}", parsed);
    let win =
        tauri::WebviewWindowBuilder::new(app_handle, &label, tauri::WebviewUrl::App(url.into()))
            .title("Avatarana · Download Progress")
            .inner_size(560.0, 500.0)
            .min_inner_size(460.0, 340.0)
            .center()
            .resizable(true)
            .background_color(tauri::window::Color(9, 9, 12, 255))
            .build()
            .map_err(|e| CommandError {
                code: "INTERNAL_ERROR".into(),
                message: format!("failed opening mini download window: {e}"),
            })?;
    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

#[tauri::command]
fn open_mini_download(app_handle: AppHandle, download_id: String) -> Result<(), CommandError> {
    open_or_focus_mini_window(&app_handle, &download_id)
}

#[tauri::command]
fn show_main_window(app_handle: AppHandle) {
    show_main_window_internal(&app_handle);
}

#[tauri::command]
fn close_mini_window(window: tauri::WebviewWindow) {
    let _ = window.close();
}

fn setup_tray_icon(app: &tauri::App, core_app: AvataranaApp) {
    use tauri::menu::{MenuBuilder, MenuItemBuilder};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let Ok(show_item) = MenuItemBuilder::with_id("tray-show", "Show Avatarana").build(app) else {
        return;
    };
    let Ok(pause_item) = MenuItemBuilder::with_id("tray-pause-all", "Pause All").build(app) else {
        return;
    };
    let Ok(resume_item) = MenuItemBuilder::with_id("tray-resume-all", "Resume All").build(app)
    else {
        return;
    };
    let Ok(quit_item) = MenuItemBuilder::with_id("tray-quit", "Quit Avatarana").build(app) else {
        return;
    };
    let Ok(menu) = MenuBuilder::new(app)
        .items(&[&show_item, &pause_item, &resume_item, &quit_item])
        .build()
    else {
        return;
    };

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Avatarana Download Manager")
        .on_menu_event(move |app_handle, event| {
            let id = event.id().as_ref();
            match id {
                "tray-show" => {
                    show_main_window_internal(app_handle);
                }
                "tray-pause-all" => {
                    let c = core_app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = c.pause_all().await;
                    });
                }
                "tray-resume-all" => {
                    let c = core_app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = c.resume_all().await;
                    });
                }
                "tray-quit" => {
                    app_handle.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_handle = tray.app_handle();
                show_main_window_internal(app_handle);
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    let _ = builder.build(app);
}

fn spawn_event_bridge(handle: AppHandle, app: AvataranaApp) {
    let mut rx = app.subscribe_events();
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    let _ = handle.emit("avatarana:event", &event);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

#[cfg(target_os = "windows")]
fn acquire_single_instance_lock(lock_path: &std::path::Path) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .share_mode(0)
        .open(lock_path)
        .ok()
}

#[cfg(not(target_os = "windows"))]
fn acquire_single_instance_lock(lock_path: &std::path::Path) -> Option<std::fs::File> {
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_path)
        .ok()
}

fn send_bridge_signal(paths: &AvataranaPaths, kind: &str, payload: serde_json::Value) -> bool {
    let bridge_path = avatarana_browser::bridge_descriptor_path(&paths.db_path);
    let Some(desc) = avatarana_browser::read_bridge_descriptor(&bridge_path) else {
        return false;
    };
    let req = avatarana_browser::NativeRequest {
        version: avatarana_browser::PROTOCOL_VERSION,
        id: Uuid::new_v4().to_string(),
        kind: kind.to_string(),
        payload,
    };
    let Ok(body) = serde_json::to_vec(&req) else {
        return false;
    };
    let url = format!("http://127.0.0.1:{}/native", desc.port);
    tauri::async_runtime::block_on(async move {
        let Ok(client) = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(3))
            .build()
        else {
            return false;
        };
        let Ok(resp) = client
            .post(url)
            .header(avatarana_browser::BRIDGE_TOKEN_HEADER, desc.token)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
        else {
            return false;
        };
        resp.status().is_success()
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let mini_only = args.iter().any(|a| a == "--mini-only");
    let mini_download_arg = args
        .windows(2)
        .find_map(|w| (w[0] == "--mini-download").then(|| w[1].clone()))
        .filter(|id| DownloadId::from_str(id).is_ok());

    let default_paths = AvataranaPaths::system_default(None);
    let lock_path = default_paths
        .db_path
        .with_file_name("desktop-instance.lock");
    let Some(_instance_lock) = acquire_single_instance_lock(&lock_path) else {
        if let Some(ref dl_id) = mini_download_arg {
            let _ = send_bridge_signal(
                &default_paths,
                "open_mini_download",
                serde_json::json!({ "downloadId": dl_id }),
            );
        } else if !mini_only {
            let _ = send_bridge_signal(&default_paths, "show_main_window", serde_json::json!({}));
        }
        tracing::info!("Avatarana desktop instance already active; forwarded action and exiting");
        return;
    };

    let tauri_app = tauri::Builder::default()
        .setup(move |app| {
            let paths = AvataranaPaths::system_default(None);
            let db_path = paths.db_path.clone();
            let core_app =
                tauri::async_runtime::block_on(AvataranaApp::open(paths)).map_err(|e| {
                    error!("failed to initialize Avatarana core: {e}");
                    Box::new(e) as Box<dyn std::error::Error>
                })?;

            let pending_prompts = Arc::new(Mutex::new(Vec::new()));
            let bridge_handle =
                match tauri::async_runtime::block_on(bridge::start_desktop_bridge_with_desktop(
                    core_app.clone(),
                    &db_path,
                    Some(app.handle().clone()),
                    pending_prompts.clone(),
                )) {
                    Ok(h) => Some(h),
                    Err(err) => {
                        error!("failed to start desktop native bridge: {err}");
                        None
                    }
                };

            spawn_event_bridge(app.handle().clone(), core_app.clone());
            setup_tray_icon(app, core_app.clone());
            app.manage(AppState {
                app: core_app,
                _bridge: bridge_handle,
                pending_prompts,
            });

            if let Some(ref dl_id) = mini_download_arg {
                let _ = open_or_focus_mini_window(app.handle(), dl_id);
            } else if !mini_only {
                show_main_window_internal(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            add_download,
            pause_download,
            resume_download,
            cancel_download,
            retry_download,
            remove_download,
            pause_all,
            resume_all,
            get_download,
            list_downloads,
            list_categories,
            create_category,
            update_category_dir,
            check_db_integrity,
            vacuum_db,
            cleanup_old_history,
            export_settings_json,
            import_settings_json,
            open_logs_folder,
            default_download_dir,
            validate_writable_dir,
            pick_executable,
            open_file_with,
            inspect_instagram_url,
            pick_folder,
            save_temp_torrent,
            get_settings,
            update_settings,
            get_application_status,
            list_recent_events,
            open_containing_folder,
            find_duplicates,
            export_downloads_json,
            import_urls,
            list_queues,
            get_queue_detail,
            create_queue,
            update_queue,
            delete_queue,
            start_queue,
            stop_queue,
            probe_media,
            list_media_assets,
            download_media,
            start_crawl,
            list_crawl_jobs,
            get_crawl_detail,
            queue_crawl_urls,
            delete_crawl_job,
            clear_crawl_jobs,
            add_torrent,
            list_torrents,
            pause_torrent,
            resume_torrent,
            update_torrent_limits,
            remove_torrent,
            create_api_token,
            list_api_tokens,
            revoke_api_token,
            list_audit_logs,
            install_plugin,
            list_plugins,
            set_plugin_enabled,
            run_plugin_hook,
            remove_plugin,
            register_browser_host,
            expand_batch_urls,
            queue_batch_pattern,
            peek_remote_zip,
            probe_huggingface_model,
            queue_huggingface_files,
            external_tools_status,
            install_external_media_tools,
            get_browser_integration_report,
            repair_browser_integration,
            unregister_browser_integration,
            set_launch_at_login,
            open_browser_extension_folder,
            take_pending_prompts,
            get_prompt_by_id,
            dismiss_prompt,
            open_mini_download,
            show_main_window,
            close_mini_window,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Avatarana desktop application");

    tauri_app.run(|app_handle, event| match event {
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            if code.is_none() {
                api.prevent_exit();
            }
        }
        tauri::RunEvent::Exit => {
            if let Some(state) = app_handle.try_state::<AppState>() {
                if let Some(ref handle) = state._bridge {
                    handle.cleanup();
                }
            }
        }
        _ => {}
    });
}
