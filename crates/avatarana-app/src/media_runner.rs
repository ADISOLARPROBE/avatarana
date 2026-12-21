use crate::AvataranaApp;
use avatarana_domain::{
    AddDownloadRequest, ConflictPolicy, DomainError, Download, DownloadEvent, DownloadId,
    DownloadStatus, MediaAsset, MediaFormat,
};
use avatarana_media::{
    managed_tools_dir, parse_ytdlp_progress_line, resolve_tool_binary, ExternalMediaAdapter,
    FfmpegAdapter, YtDlpAdapter,
};
use avatarana_security::{sanitize_filename, validate_public_url};
use chrono::Utc;
use sha2::{Digest, Sha256};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(target_os = "windows")]
const YTDLP_RELEASE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
#[cfg(not(target_os = "windows"))]
const YTDLP_RELEASE_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp";

const YTDLP_SUMS_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";

#[cfg(target_os = "windows")]
const FFMPEG_ZIP_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";

/// Installs missing external `yt-dlp` and `ffmpeg` tools into Avatarana's local tools folder
/// using Avatarana's own multi-segment download engine and SHA-256 verification on `yt-dlp`.
pub async fn install_external_media_tools(
    app: &AvataranaApp,
) -> Result<serde_json::Value, DomainError> {
    let dir = managed_tools_dir();
    std::fs::create_dir_all(&dir).map_err(|e| {
        DomainError::Storage(format!(
            "failed creating managed tools directory '{}': {e}",
            dir.display()
        ))
    })?;

    if !YtDlpAdapter::new().is_available() {
        install_ytdlp(app, &dir).await?;
    }

    if !FfmpegAdapter::new().is_available() {
        install_ffmpeg(app, &dir).await?;
    }

    Ok(serde_json::json!({
        "toolsDir": dir.to_string_lossy(),
        "ytdlpAvailable": YtDlpAdapter::new().is_available(),
        "ffmpegAvailable": FfmpegAdapter::new().is_available(),
    }))
}

async fn download_tool_with_engine(
    app: &AvataranaApp,
    url: &str,
    dir: &Path,
    file_name: &str,
    expected_sha256: Option<String>,
) -> Result<PathBuf, DomainError> {
    let mut rx = app.subscribe_events();
    let dl = app
        .add_download(AddDownloadRequest {
            url: url.to_string(),
            file_name: Some(file_name.to_string()),
            output_dir: Some(dir.to_string_lossy().to_string()),
            category_id: None,
            conflict_policy: Some(ConflictPolicy::Overwrite),
            requested_segments: Some(16),
            expected_sha256,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await?;

    let mut tick = tokio::time::interval(std::time::Duration::from_millis(500));
    loop {
        tokio::select! {
            recv = rx.recv() => {
                match recv {
                    Ok(DownloadEvent::Completed { download_id, output_path, .. }) if download_id == dl.id => {
                        return Ok(PathBuf::from(output_path));
                    }
                    Ok(DownloadEvent::Failed { download_id, error_message, .. }) if download_id == dl.id => {
                        return Err(DomainError::RecoverableNetwork(format!("tool download failed: {error_message}")));
                    }
                    _ => {}
                }
            }
            _ = tick.tick() => {
                let detail = app.get_download(dl.id).await?;
                match detail.download.status {
                    DownloadStatus::Completed => {
                        let out = detail.download.output_path.unwrap_or_else(|| dir.join(file_name).to_string_lossy().to_string());
                        return Ok(PathBuf::from(out));
                    }
                    DownloadStatus::Failed | DownloadStatus::Cancelled => {
                        let msg = detail.download.error_message.unwrap_or_else(|| "tool download did not complete".into());
                        return Err(DomainError::RecoverableNetwork(msg));
                    }
                    _ => {}
                }
            }
        }
    }
}

async fn install_ytdlp(app: &AvataranaApp, dir: &Path) -> Result<(), DomainError> {
    let url = validate_public_url(YTDLP_RELEASE_URL)?;
    let sums_url = validate_public_url(YTDLP_SUMS_URL)?;

    #[cfg(target_os = "windows")]
    let target_name = "yt-dlp.exe";
    #[cfg(not(target_os = "windows"))]
    let target_name = "yt-dlp";

    let expected_sha = match app.http.fetch_stream(&sums_url, None, None, &[]).await {
        Ok(resp) => resp.text().await.ok().and_then(|sums_text| {
            sums_text.lines().find_map(|line| {
                let mut parts = line.split_whitespace();
                let hash = parts.next()?;
                let name = parts.next()?;
                (name == target_name && hash.len() == 64).then(|| hash.to_ascii_lowercase())
            })
        }),
        Err(_) => None,
    };

    let dest = download_tool_with_engine(app, url.as_str(), dir, target_name, expected_sha).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
    }
    let _ = dest;
    Ok(())
}

#[cfg(target_os = "windows")]
async fn install_ffmpeg(app: &AvataranaApp, dir: &Path) -> Result<(), DomainError> {
    let url = validate_public_url(FFMPEG_ZIP_URL)?;
    let zip_path =
        download_tool_with_engine(app, url.as_str(), dir, "ffmpeg-release.zip", None).await?;

    let dest_exe = dir.join("ffmpeg.exe");
    let extract_dir = dir.to_path_buf();
    let zip_clone = zip_path.clone();

    let status = tokio::task::spawn_blocking(move || {
        // Use .NET ZipFile via PowerShell with explicit Env args (zero string interpolation).
        let mut ps = std::process::Command::new("powershell");
        ps.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-Type -AssemblyName System.IO.Compression.FileSystem; $zip = [System.IO.Compression.ZipFile]::OpenRead($env:AV_ZIP); try { $entry = $zip.Entries | Where-Object { $_.Name -eq 'ffmpeg.exe' } | Select-Object -First 1; if (-not $entry) { throw 'ffmpeg.exe missing in archive' }; [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $env:AV_DEST 'ffmpeg.exe'), $true) } finally { $zip.Dispose() }",
            ])
            .env("AV_ZIP", &zip_clone)
            .env("AV_DEST", &extract_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        ps.creation_flags(CREATE_NO_WINDOW);
        ps.output()
    })
    .await
    .map_err(|e| DomainError::Internal(format!("ffmpeg extraction task failed: {e}")))?
    .map_err(|e| DomainError::Internal(format!("failed running powershell zip extract: {e}")))?;

    let _ = std::fs::remove_file(&zip_path);
    if !status.status.success() || !dest_exe.is_file() {
        let err = String::from_utf8_lossy(&status.stderr).trim().to_string();
        return Err(DomainError::Storage(format!(
            "failed extracting ffmpeg.exe: {err}"
        )));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
async fn install_ffmpeg(_app: &AvataranaApp, _dir: &Path) -> Result<(), DomainError> {
    Err(DomainError::Validation(
        "install ffmpeg via your system package manager on this platform".into(),
    ))
}

/// Starts a tracked download using user-installed/managed `yt-dlp` + `ffmpeg`, streaming live
/// progress updates into SQLite and `DownloadEvent::Progress` until completion.
pub async fn start_ytdlp_tracked_download(
    app: &AvataranaApp,
    asset: &MediaAsset,
    chosen_format: &MediaFormat,
    out_dir: &Path,
    file_name_override: Option<&str>,
    category_id: Option<String>,
    clip_range: Option<(u64, u64)>,
) -> Result<Download, DomainError> {
    avatarana_media::ensure_no_drm(asset)?;
    let ytdlp_bin = resolve_tool_binary("yt-dlp", "--version").ok_or_else(|| {
        DomainError::Validation(
            "external tool 'yt-dlp' is not installed; install external tools in Settings first"
                .into(),
        )
    })?;
    if clip_range.is_some() && resolve_tool_binary("ffmpeg", "-version").is_none() {
        return Err(DomainError::Validation(
            "video clip trimming requires 'ffmpeg'; install external media tools in Settings first"
                .into(),
        ));
    }
    let valid_url = validate_public_url(&asset.media_url)?;

    let is_audio_mp3 = chosen_format.format_id == "ytdlp-audio:mp3";
    let is_audio_m4a = chosen_format.format_id == "ytdlp-audio:m4a";
    let is_audio = is_audio_mp3 || is_audio_m4a;
    let ext_hint = if is_audio_mp3 {
        "mp3"
    } else if is_audio_m4a {
        "m4a"
    } else {
        "mp4"
    };

    let base_title = file_name_override
        .filter(|s| !s.trim().is_empty())
        .or(asset.title.as_deref())
        .unwrap_or("video");
    let stem = base_title
        .trim_end_matches(".mp4")
        .trim_end_matches(".mp3")
        .trim_end_matches(".m4a")
        .trim_end_matches(".webm");
    let safe_stem = sanitize_filename(stem, "video");
    let final_stem = if let Some((s, e)) = clip_range {
        format!("{safe_stem}_clip_{s}-{e}")
    } else {
        safe_stem
    };
    let display_name = format!("{final_stem}.{ext_hint}");

    let now = Utc::now();
    let dl = Download {
        id: DownloadId::new(),
        source_url: valid_url.to_string(),
        final_url: Some(valid_url.to_string()),
        file_name: Some(display_name.clone()),
        output_dir: out_dir.to_string_lossy().to_string(),
        output_path: None,
        temp_path: None,
        category_id,
        total_bytes: None,
        downloaded_bytes: 0,
        speed_bps: 0,
        average_speed_bps: 0,
        peak_speed_bps: 0,
        disk_write_bps: 0,
        probe_latency_ms: None,
        eta_seconds: None,
        status: DownloadStatus::Downloading,
        mime_type: chosen_format.mime_type.clone(),
        etag: None,
        last_modified: None,
        accept_ranges: false,
        conflict_policy: ConflictPolicy::Rename,
        requested_segments: 1,
        active_segments: 1,
        mirror_urls: Vec::new(),
        custom_headers: Vec::new(),
        retry_count: 0,
        error_code: None,
        error_message: None,
        created_at: now,
        updated_at: now,
        completed_at: None,
    };

    app.database().insert_download(&dl, None).await?;
    let _ = app
        .database()
        .record_event(
            Some(dl.id),
            "created",
            &format!("Started external media download ({})", chosen_format.label),
            None,
        )
        .await;
    app.emit_download_created(dl.id);

    let app_bg = app.clone();
    let format_id = chosen_format.format_id.clone();
    let out_dir_buf = out_dir.to_path_buf();
    let mut bg_dl = dl.clone();

    tokio::spawn(async move {
        let mut cmd = Command::new(&ytdlp_bin);
        cmd.arg("--no-cookies")
            .arg("--no-playlist")
            .arg("--newline")
            .arg("--no-colors")
            .arg("--progress-template")
            .arg("download:AVATARANA_PROGRESS:%(progress.downloaded_bytes)s:%(progress.total_bytes)s:%(progress.total_bytes_estimate)s:%(progress.speed)s:%(progress.eta)s")
            .arg("--print")
            .arg("after_move:AVATARANA_OUTPATH:%(filepath)s");

        if let Some(ffmpeg_bin) = resolve_tool_binary("ffmpeg", "-version") {
            if let Some(dir) = ffmpeg_bin.parent().filter(|p| !p.as_os_str().is_empty()) {
                cmd.arg("--ffmpeg-location").arg(dir);
            }
        }

        if is_audio_mp3 {
            cmd.args(["-f", "bestaudio/best", "-x", "--audio-format", "mp3"]);
        } else if is_audio_m4a {
            cmd.args(["-f", "bestaudio/best", "-x", "--audio-format", "m4a"]);
        } else if let Some(h_str) = format_id.strip_prefix("ytdlp-video:") {
            if let Ok(h) = h_str.parse::<u64>() {
                cmd.args([
                    "-f",
                    &format!("bv*[height<={h}][ext=mp4]+ba[ext=m4a]/bv*[height<={h}]+ba/b[height<={h}]/best"),
                    "--merge-output-format",
                    "mp4",
                ]);
            } else {
                cmd.args([
                    "-f",
                    "bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/best",
                    "--merge-output-format",
                    "mp4",
                ]);
            }
        } else if !is_audio {
            cmd.args(["-f", "bv*+ba/best", "--merge-output-format", "mp4"]);
        }

        if let Some((start_s, end_s)) = clip_range {
            let section = format!(
                "*{}-{}",
                avatarana_media::format_timecode(start_s),
                avatarana_media::format_timecode(end_s)
            );
            cmd.arg("--download-sections")
                .arg(section)
                .arg("--force-keyframes-at-cuts");
        }

        std::fs::create_dir_all(&out_dir_buf).ok();
        let out_template = out_dir_buf.join(format!("{final_stem}.%(ext)s"));
        cmd.arg("-o")
            .arg(out_template.to_string_lossy().as_ref())
            .arg(valid_url.as_str())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let spawn_res = cmd.spawn();
        let mut child = match spawn_res {
            Ok(c) => c,
            Err(err) => {
                bg_dl.status = DownloadStatus::Failed;
                bg_dl.error_code = Some("INTERNAL_ERROR".into());
                bg_dl.error_message = Some(format!("failed spawning yt-dlp: {err}"));
                bg_dl.speed_bps = 0;
                bg_dl.active_segments = 0;
                bg_dl.updated_at = Utc::now();
                let _ = app_bg.database().update_download(&bg_dl).await;
                app_bg.emit_download_failed(
                    bg_dl.id,
                    "INTERNAL_ERROR",
                    bg_dl.error_message.as_deref().unwrap_or("failed"),
                );
                return;
            }
        };

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stderr_handle = tokio::spawn(async move {
            let mut msg = String::new();
            if let Some(se) = stderr {
                let mut lines = BufReader::new(se).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    if !l.trim().is_empty() {
                        msg = l;
                    }
                }
            }
            msg
        });

        let mut resolved_out_path: Option<PathBuf> = None;
        let mut last_flush = std::time::Instant::now();
        if let Some(so) = stdout {
            let mut lines = BufReader::new(so).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some((dl_bytes, total_bytes, speed_bps, eta)) =
                    parse_ytdlp_progress_line(&line)
                {
                    bg_dl.downloaded_bytes = dl_bytes;
                    if total_bytes.is_some() {
                        bg_dl.total_bytes = total_bytes;
                    }
                    bg_dl.speed_bps = speed_bps;
                    bg_dl.eta_seconds = eta;
                    app_bg.emit_download_event(DownloadEvent::Progress {
                        download_id: bg_dl.id,
                        downloaded_bytes: dl_bytes,
                        total_bytes: bg_dl.total_bytes,
                        speed_bps,
                        eta_seconds: eta,
                        active_segments: 1,
                    });
                    if last_flush.elapsed() >= std::time::Duration::from_millis(400) {
                        last_flush = std::time::Instant::now();
                        bg_dl.updated_at = Utc::now();
                        let _ = app_bg.database().update_download(&bg_dl).await;
                    }
                } else if let Some(path_str) = line.trim().strip_prefix("AVATARANA_OUTPATH:") {
                    if !path_str.trim().is_empty() {
                        resolved_out_path = Some(PathBuf::from(path_str.trim()));
                    }
                }
            }
        }

        let status_res = child.wait().await;
        let last_err_line = stderr_handle.await.unwrap_or_default();

        match status_res {
            Ok(st) if st.success() => {
                let final_path =
                    resolved_out_path.unwrap_or_else(|| out_dir_buf.join(&display_name));
                let file_size = std::fs::metadata(&final_path)
                    .map(|m| m.len())
                    .unwrap_or(bg_dl.downloaded_bytes);
                let sha256 = compute_sha256(&final_path).unwrap_or_default();
                let out_str = final_path.to_string_lossy().to_string();

                bg_dl.status = DownloadStatus::Completed;
                bg_dl.downloaded_bytes = file_size;
                bg_dl.total_bytes = Some(file_size);
                bg_dl.output_path = Some(out_str.clone());
                if let Some(name) = final_path.file_name().and_then(|s| s.to_str()) {
                    bg_dl.file_name = Some(name.to_string());
                }
                bg_dl.speed_bps = 0;
                bg_dl.active_segments = 0;
                bg_dl.eta_seconds = Some(0);
                bg_dl.completed_at = Some(Utc::now());
                bg_dl.updated_at = Utc::now();
                let _ = app_bg.database().update_download(&bg_dl).await;
                let _ = app_bg
                    .database()
                    .record_event(
                        Some(bg_dl.id),
                        "completed",
                        &format!("Saved to {out_str}"),
                        None,
                    )
                    .await;
                app_bg.emit_download_event(DownloadEvent::Completed {
                    download_id: bg_dl.id,
                    output_path: out_str,
                    total_bytes: file_size,
                    sha256,
                });
            }
            Ok(st) => {
                let err_msg = if last_err_line.is_empty() {
                    format!("yt-dlp exited with code {}", st.code().unwrap_or(-1))
                } else {
                    last_err_line
                };
                bg_dl.status = DownloadStatus::Failed;
                bg_dl.error_code = Some("MEDIA_TOOL_FAILED".into());
                bg_dl.error_message = Some(err_msg.clone());
                bg_dl.speed_bps = 0;
                bg_dl.active_segments = 0;
                bg_dl.updated_at = Utc::now();
                let _ = app_bg.database().update_download(&bg_dl).await;
                let _ = app_bg
                    .database()
                    .record_event(Some(bg_dl.id), "failed", &err_msg, None)
                    .await;
                app_bg.emit_download_failed(bg_dl.id, "MEDIA_TOOL_FAILED", &err_msg);
            }
            Err(err) => {
                let err_msg = format!("yt-dlp wait failed: {err}");
                bg_dl.status = DownloadStatus::Failed;
                bg_dl.error_code = Some("INTERNAL_ERROR".into());
                bg_dl.error_message = Some(err_msg.clone());
                bg_dl.speed_bps = 0;
                bg_dl.active_segments = 0;
                bg_dl.updated_at = Utc::now();
                let _ = app_bg.database().update_download(&bg_dl).await;
                app_bg.emit_download_failed(bg_dl.id, "INTERNAL_ERROR", &err_msg);
            }
        }
    });

    Ok(dl)
}

fn compute_sha256(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hex::encode(hasher.finalize()))
}
