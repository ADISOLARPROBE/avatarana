use avatarana_domain::{DomainError, MediaAsset, MediaFormat, MediaProtocol};
use avatarana_security::{sanitize_filename, validate_download_url};
use chrono::Utc;
use directories::ProjectDirs;
use std::collections::BTreeSet;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use url::Url;
use uuid::Uuid;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Returns Avatarana's managed external tools folder (`%LOCALAPPDATA%/avatarana/Avatarana/data/tools`).
#[must_use]
pub fn managed_tools_dir() -> PathBuf {
    ProjectDirs::from("org", "avatarana", "Avatarana")
        .map(|p| p.data_local_dir().join("tools"))
        .unwrap_or_else(|| PathBuf::from(".avatarana").join("tools"))
}

/// Resolves an external binary from Avatarana's managed tools directory first, falling back to `PATH`.
#[must_use]
pub fn resolve_tool_binary(bin_name: &str, version_arg: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let file_name = if bin_name.ends_with(".exe") {
        bin_name.to_string()
    } else {
        format!("{bin_name}.exe")
    };
    #[cfg(not(target_os = "windows"))]
    let file_name = bin_name.to_string();

    let managed = managed_tools_dir().join(&file_name);
    if managed.is_file() {
        return Some(managed);
    }

    let mut probe_cmd = Command::new(bin_name);
    probe_cmd
        .arg(version_arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    probe_cmd.creation_flags(CREATE_NO_WINDOW);
    let ok = probe_cmd.status().map(|s| s.success()).unwrap_or(false);
    ok.then(|| PathBuf::from(bin_name))
}

/// Explicit adapter interface for optional external media tools (e.g. FFmpeg/yt-dlp)
/// packaged separately by the user/distributor after license review.
/// Implementations must never circumvent DRM or access controls.
pub trait ExternalMediaAdapter: Send + Sync {
    fn tool_name(&self) -> &'static str;
    fn is_available(&self) -> bool;
}

/// Optional adapter for user-installed `ffmpeg` used strictly to mux separate
/// unencrypted audio and video streams (e.g., DASH video + audio AdaptationSets).
#[derive(Debug, Clone, Default)]
pub struct FfmpegAdapter;

impl FfmpegAdapter {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Combines separate unencrypted video and audio files without re-encoding (`-c copy`).
    pub fn mux_video_and_audio(
        &self,
        video_path: &Path,
        audio_path: &Path,
        output_path: &Path,
    ) -> Result<(), DomainError> {
        if !video_path.is_file() || !audio_path.is_file() {
            return Err(DomainError::Validation(
                "mux input video or audio file does not exist".into(),
            ));
        }
        let ffmpeg_bin = resolve_tool_binary("ffmpeg", "-version").ok_or_else(|| {
            DomainError::Validation(
                "ffmpeg binary not found; install external media tools first".into(),
            )
        })?;
        let mut cmd = Command::new(ffmpeg_bin);
        cmd.arg("-y")
            .arg("-loglevel")
            .arg("error")
            .arg("-i")
            .arg(video_path)
            .arg("-i")
            .arg(audio_path)
            .arg("-c")
            .arg("copy")
            .arg(output_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let status = cmd.output().map_err(|e| {
            DomainError::Internal(format!("failed launching external ffmpeg tool: {e}"))
        })?;

        if !status.status.success() {
            let err_msg = String::from_utf8_lossy(&status.stderr).trim().to_string();
            return Err(DomainError::Internal(if err_msg.is_empty() {
                "ffmpeg mux failed".into()
            } else {
                format!("ffmpeg mux failed: {err_msg}")
            }));
        }
        Ok(())
    }
}

impl ExternalMediaAdapter for FfmpegAdapter {
    fn tool_name(&self) -> &'static str {
        "ffmpeg"
    }

    fn is_available(&self) -> bool {
        resolve_tool_binary("ffmpeg", "-version").is_some()
    }
}

/// Optional adapter for user-installed `yt-dlp` used strictly for public, unauthenticated,
/// non-DRM media inspection (never loads browser cookies or circumvents DRM).
#[derive(Debug, Clone, Default)]
pub struct YtDlpAdapter;

impl YtDlpAdapter {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Queries a public URL using locally installed `yt-dlp` without cookies/auth and returns
    /// discovered non-DRM direct formats, returning a clear error if `yt-dlp` is not installed.
    pub fn probe_public_media(
        &self,
        raw_url: &str,
        source_page_url: Option<&str>,
    ) -> Result<MediaAsset, DomainError> {
        let valid_url = avatarana_security::validate_public_url(raw_url)?;
        let ytdlp_bin = resolve_tool_binary("yt-dlp", "--version").ok_or_else(|| {
            DomainError::Validation(
                "external tool 'yt-dlp' is not installed; click 'Install yt-dlp + ffmpeg' in Avatarana -> Power Tools"
                    .into(),
            )
        })?;

        let mut cmd = Command::new(ytdlp_bin);
        cmd.arg("--dump-single-json")
            .arg("--no-warnings")
            .arg("--no-cookies")
            .arg("--no-playlist");
        if let Some(ffmpeg_bin) = resolve_tool_binary("ffmpeg", "-version") {
            if let Some(dir) = ffmpeg_bin.parent().filter(|p| !p.as_os_str().is_empty()) {
                cmd.arg("--ffmpeg-location").arg(dir);
            }
        }
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd
            .arg(valid_url.as_str())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| DomainError::Internal(format!("failed launching yt-dlp: {e}")))?;

        if !out.status.success() {
            let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(DomainError::Validation(if err_txt.is_empty() {
                "yt-dlp could not extract an accessible public format".into()
            } else {
                format!("yt-dlp inspection failed: {err_txt}")
            }));
        }

        let json: serde_json::Value = serde_json::from_slice(&out.stdout)
            .map_err(|e| DomainError::Internal(format!("invalid JSON from yt-dlp: {e}")))?;
        parse_ytdlp_metadata(&json, valid_url.as_str(), source_page_url)
    }
}

impl ExternalMediaAdapter for YtDlpAdapter {
    fn tool_name(&self) -> &'static str {
        "yt-dlp"
    }

    fn is_available(&self) -> bool {
        resolve_tool_binary("yt-dlp", "--version").is_some()
    }
}

/// Converts parsed `yt-dlp --dump-single-json` output into clean selectable `MediaFormat`
/// video quality presets (auto video+audio merge) and audio-only MP3/M4A targets.
pub fn parse_ytdlp_metadata(
    meta: &serde_json::Value,
    media_url: &str,
    source_page_url: Option<&str>,
) -> Result<MediaAsset, DomainError> {
    let title = meta
        .get("title")
        .and_then(|v| v.as_str())
        .map(|s| sanitize_filename(s, "media"))
        .filter(|s| !s.is_empty());

    let mut heights = BTreeSet::new();
    let mut accessible_count = 0_usize;
    let mut saw_drm = false;

    if let Some(arr) = meta.get("formats").and_then(|v| v.as_array()) {
        for f in arr {
            if f.get("has_drm").and_then(|v| v.as_bool()).unwrap_or(false) {
                saw_drm = true;
                continue;
            }
            let Some(furl) = f.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            if avatarana_security::validate_public_url(furl).is_err() {
                continue;
            }
            accessible_count += 1;
            let vcodec = f.get("vcodec").and_then(|v| v.as_str());
            if vcodec != Some("none") {
                if let Some(h) = f.get("height").and_then(|v| v.as_u64()) {
                    if h >= 144 {
                        heights.insert(h);
                    }
                }
            }
        }
    }

    let is_drm_protected = saw_drm && accessible_count == 0;
    let mut formats = Vec::new();
    // Highest quality preset first, plus clean height ladder matching real available video tracks.
    for h in heights.into_iter().rev() {
        let tag = match h {
            2160.. => " 4K",
            1440..=2159 => " QHD",
            1080..=1439 => " Full HD",
            720..=1079 => " HD",
            _ => "",
        };
        formats.push(MediaFormat {
            format_id: format!("ytdlp-video:{h}"),
            label: format!("{h}p{tag} (MP4)"),
            mime_type: Some("video/mp4".into()),
            codecs: Some("H.264/AAC".into()),
            resolution: Some(format!("{h}p")),
            bandwidth_bps: None,
            stream_url: media_url.to_string(),
        });

    }

    if formats.is_empty() && !is_drm_protected {
        formats.push(MediaFormat {
            format_id: "ytdlp-video:best".into(),
            label: "Best Available Video (MP4)".into(),
            mime_type: Some("video/mp4".into()),
            codecs: None,
            resolution: None,
            bandwidth_bps: None,
            stream_url: media_url.to_string(),
        });
    }

    if !is_drm_protected {
        formats.push(MediaFormat {
            format_id: "ytdlp-audio:mp3".into(),
            label: "Audio Only (MP3)".into(),
            mime_type: Some("audio/mpeg".into()),
            codecs: Some("mp3".into()),
            resolution: None,
            bandwidth_bps: None,
            stream_url: media_url.to_string(),
        });
        formats.push(MediaFormat {
            format_id: "ytdlp-audio:m4a".into(),
            label: "Audio Only (M4A)".into(),
            mime_type: Some("audio/mp4".into()),
            codecs: Some("aac".into()),
            resolution: None,
            bandwidth_bps: None,
            stream_url: media_url.to_string(),
        });
    }

    Ok(MediaAsset {
        id: Uuid::new_v4(),
        source_page_url: source_page_url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(media_url)
            .to_string(),
        media_url: media_url.to_string(),
        title,
        protocol: MediaProtocol::Direct,
        mime_type: Some("video/mp4".into()),
        formats,
        is_drm_protected,
        created_at: Utc::now(),
    })
}

/// Parses a structured `AVATARANA_PROGRESS:<downloaded>:<total>:<est>:<speed>:<eta>` line emitted by yt-dlp.
#[must_use]
pub fn parse_ytdlp_progress_line(line: &str) -> Option<(u64, Option<u64>, u64, Option<u64>)> {
    let rest = line.trim().strip_prefix("AVATARANA_PROGRESS:")?;
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() < 5 {
        return None;
    }
    let parse_opt_u64 = |s: &str| -> Option<u64> {
        let t = s.trim();
        if t.is_empty() || t == "NA" || t == "None" {
            None
        } else {
            t.parse::<f64>().ok().map(|v| v.max(0.0) as u64)
        }
    };
    let downloaded = parse_opt_u64(parts[0]).unwrap_or(0);
    let total = parse_opt_u64(parts[1]).or_else(|| parse_opt_u64(parts[2]));
    let speed = parse_opt_u64(parts[3]).unwrap_or(0);
    let eta = parse_opt_u64(parts[4]);
    Some((downloaded, total, speed, eta))
}

/// Classifies a media URL by extension or Content-Type into Direct, HLS, or DASH.
#[must_use]
pub fn classify_protocol(url: &Url, content_type: Option<&str>) -> MediaProtocol {
    let path_lower = url.path().to_ascii_lowercase();
    let mime_lower = content_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    if path_lower.ends_with(".m3u8")
        || path_lower.ends_with(".m3u")
        || mime_lower == "application/vnd.apple.mpegurl"
        || mime_lower == "application/x-mpegurl"
    {
        MediaProtocol::Hls
    } else if path_lower.ends_with(".mpd") || mime_lower == "application/dash+xml" {
        MediaProtocol::Dash
    } else {
        MediaProtocol::Direct
    }
}

/// Inspects an HLS playlist or DASH manifest body for DRM or encryption markers.
/// Avatarana never circumvents DRM or decrypts protected streams.
#[must_use]
pub fn detect_drm_in_manifest(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    let hls_encrypted = lower.lines().any(|line| {
        let trimmed = line.trim();
        trimmed.starts_with("#ext-x-key") && !trimmed.contains("method=none")
    });
    let hls_session_key = lower.contains("#ext-x-session-key");
    let hls_drm = hls_encrypted
        || hls_session_key
        || lower.contains("com.apple.streamingkeydelivery")
        || lower.contains("edef8ba9-79d6-4ace-a3c8-27dcd51d21ed") // Widevine
        || lower.contains("9a04f079-9840-4286-ab92-e65be0885f95") // PlayReady
        || lower.contains("skd://");

    // DASH DRM indicators
    let dash_drm = lower.contains("<contentprotection") || lower.contains("cenc:pssh");

    hls_drm || dash_drm
}

/// Rejects DRM-protected media assets cleanly per product security policy.
pub fn ensure_no_drm(asset: &MediaAsset) -> Result<(), DomainError> {
    if asset.is_drm_protected {
        return Err(DomainError::Security(
            "DRM-protected streams are not supported; Avatarana does not circumvent DRM".into(),
        ));
    }
    Ok(())
}

/// Returns true for public Instagram Reel / Post / TV URLs (`instagram.com/reel/...`, `/reels/...`, `/p/...`, `/tv/...`).
/// Avatarana only probes public, unauthenticated posts without cookies or login bypass.
#[must_use]
pub fn is_instagram_media_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw.trim()) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let is_ig_host = host == "instagram.com"
        || host == "www.instagram.com"
        || host == "m.instagram.com"
        || host == "instagr.am"
        || host == "www.instagr.am";
    if !is_ig_host {
        return false;
    }
    let path = parsed.path().to_ascii_lowercase();
    path.starts_with("/reel/")
        || path.starts_with("/reels/")
        || path.starts_with("/p/")
        || path.starts_with("/tv/")
}

/// Parses a clip timestamp in `SS`, `MM:SS`, or `HH:MM:SS` format into whole seconds.
pub fn parse_timecode_seconds(raw: &str) -> Result<u64, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation("timecode cannot be empty".into()));
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    let parse_num = |s: &str| {
        s.parse::<u64>()
            .map_err(|_| DomainError::Validation(format!("invalid timecode '{trimmed}'")))
    };
    match parts.as_slice() {
        [secs] => parse_num(secs),
        [mins, secs] => {
            let m = parse_num(mins)?;
            let s = parse_num(secs)?;
            if s >= 60 {
                return Err(DomainError::Validation(format!(
                    "seconds must be 0–59 in '{trimmed}'"
                )));
            }
            Ok(m.saturating_mul(60).saturating_add(s))
        }
        [hours, mins, secs] => {
            let h = parse_num(hours)?;
            let m = parse_num(mins)?;
            let s = parse_num(secs)?;
            if m >= 60 || s >= 60 {
                return Err(DomainError::Validation(format!(
                    "minutes and seconds must be 0–59 in '{trimmed}'"
                )));
            }
            Ok(h.saturating_mul(3600)
                .saturating_add(m.saturating_mul(60))
                .saturating_add(s))
        }
        _ => Err(DomainError::Validation(format!(
            "invalid timecode '{trimmed}'; use HH:MM:SS, MM:SS, or seconds"
        ))),
    }
}

/// Formats seconds as `HH:MM:SS`.
#[must_use]
pub fn format_timecode(total_seconds: u64) -> String {
    let h = total_seconds / 3600;
    let m = (total_seconds % 3600) / 60;
    let s = total_seconds % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Validates an optional `(start, end)` video clip selection.
/// Returns `Ok(None)` when neither bound is provided, or `Ok(Some((start_s, end_s)))` when valid.
pub fn validate_clip_range(
    start: Option<&str>,
    end: Option<&str>,
) -> Result<Option<(u64, u64)>, DomainError> {
    let s_opt = start.map(str::trim).filter(|s| !s.is_empty());
    let e_opt = end.map(str::trim).filter(|s| !s.is_empty());
    match (s_opt, e_opt) {
        (None, None) => Ok(None),
        (Some(_), None) | (None, Some(_)) => Err(DomainError::Validation(
            "provide both clip start and end times (e.g. 00:10 to 00:45)".into(),
        )),
        (Some(s), Some(e)) => {
            let start_s = parse_timecode_seconds(s)?;
            let end_s = parse_timecode_seconds(e)?;
            if end_s <= start_s {
                return Err(DomainError::Validation(
                    "clip end time must be greater than start time".into(),
                ));
            }
            Ok(Some((start_s, end_s)))
        }
    }
}

/// Builds a `MediaAsset` record for a direct media file URL.
pub fn build_direct_media_asset(
    url_raw: &str,
    source_page_url: Option<&str>,
    mime_type: Option<String>,
) -> Result<MediaAsset, DomainError> {
    let url = validate_download_url(url_raw)?;
    let name = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_filename(s, "media.bin"))
        .unwrap_or_else(|| "media.bin".into());

    let format = MediaFormat {
        format_id: "direct".into(),
        label: name.clone(),
        mime_type: mime_type.clone(),
        codecs: None,
        resolution: None,
        bandwidth_bps: None,
        stream_url: url.to_string(),
    };

    Ok(MediaAsset {
        id: Uuid::new_v4(),
        source_page_url: source_page_url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(url.as_str())
            .to_string(),
        media_url: url.to_string(),
        title: Some(name),
        protocol: MediaProtocol::Direct,
        mime_type,
        formats: vec![format],
        is_drm_protected: false,
        created_at: Utc::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_protocols_and_detects_drm() {
        assert_eq!(
            classify_protocol(
                &Url::parse("https://cdn.example.com/live/index.m3u8").unwrap(),
                None
            ),
            MediaProtocol::Hls
        );
        assert_eq!(
            classify_protocol(
                &Url::parse("https://cdn.example.com/manifest.mpd").unwrap(),
                None
            ),
            MediaProtocol::Dash
        );
        assert_eq!(
            classify_protocol(
                &Url::parse("https://cdn.example.com/video.mp4").unwrap(),
                None
            ),
            MediaProtocol::Direct
        );

        assert!(detect_drm_in_manifest(
            "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://key\""
        ));
        assert!(detect_drm_in_manifest(
            "<MPD><Period><AdaptationSet><ContentProtection schemeIdUri=\"urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed\"/></AdaptationSet></Period></MPD>"
        ));
        assert!(!detect_drm_in_manifest(
            "#EXTM3U\n#EXTINF:4.0,\nseg0.ts\n#EXT-X-ENDLIST"
        ));
        assert!(detect_drm_in_manifest(
            "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"https://example.com/k\"\n"
        ));
        let ffmpeg = FfmpegAdapter::new();
        assert_eq!(ffmpeg.tool_name(), "ffmpeg");
        assert!(ffmpeg
            .mux_video_and_audio(
                Path::new("nonexistent_video.mp4"),
                Path::new("nonexistent_audio.m4a"),
                Path::new("out.mp4"),
            )
            .is_err());
        assert!(!detect_drm_in_manifest(
            "#EXTM3U\n#EXT-X-KEY:METHOD=NONE\n#EXTINF:4.0,\nseg0.ts\n"
        ));
    }

    #[test]
    fn parses_ytdlp_metadata_presets_and_filters_drm() {
        let meta = serde_json::json!({
            "title": "Sample Video: Demo?",
            "formats": [
                { "url": "https://cdn.example.com/720.mp4", "vcodec": "avc1", "height": 720, "has_drm": false },
                { "url": "https://cdn.example.com/1080.mp4", "vcodec": "avc1", "height": 1080, "has_drm": false },
                { "url": "https://cdn.example.com/drm.mp4", "vcodec": "avc1", "height": 2160, "has_drm": true },
                { "url": "https://cdn.example.com/audio.m4a", "vcodec": "none", "has_drm": false }
            ]
        });
        let asset = parse_ytdlp_metadata(
            &meta,
            "https://www.youtube.com/watch?v=test",
            Some("https://www.youtube.com/watch?v=test"),
        )
        .unwrap();
        assert!(!asset.is_drm_protected);
        let ids: Vec<&str> = asset.formats.iter().map(|f| f.format_id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "ytdlp-video:1080",
                "ytdlp-video:720",
                "ytdlp-audio:mp3",
                "ytdlp-audio:m4a"
            ]
        );

        let all_drm = serde_json::json!({
            "title": "Protected",
            "formats": [
                { "url": "https://cdn.example.com/drm.mp4", "vcodec": "avc1", "height": 1080, "has_drm": true }
            ]
        });
        let drm_asset = parse_ytdlp_metadata(&all_drm, "https://example.com/v", None).unwrap();
        assert!(drm_asset.is_drm_protected);
        assert!(drm_asset.formats.is_empty());
        assert!(ensure_no_drm(&drm_asset).is_err());
    }

    #[test]
    fn parses_ytdlp_progress_lines() {
        assert_eq!(
            parse_ytdlp_progress_line("AVATARANA_PROGRESS:1048576:NA:2097152:524288.5:2"),
            Some((1_048_576, Some(2_097_152), 524_288, Some(2)))
        );
        assert_eq!(
            parse_ytdlp_progress_line("AVATARANA_PROGRESS:500:1000:NA:None:NA"),
            Some((500, Some(1000), 0, None))
        );
        assert_eq!(parse_ytdlp_progress_line("something else"), None);
    }

    #[test]
    fn validates_clip_ranges_and_instagram_urls() {
        assert_eq!(parse_timecode_seconds("45").unwrap(), 45);
        assert_eq!(parse_timecode_seconds("01:30").unwrap(), 90);
        assert_eq!(parse_timecode_seconds("01:02:03").unwrap(), 3723);
        assert!(parse_timecode_seconds("00:75").is_err());

        assert_eq!(validate_clip_range(None, None).unwrap(), None);
        assert_eq!(
            validate_clip_range(Some("00:10"), Some("00:40")).unwrap(),
            Some((10, 40))
        );
        assert!(validate_clip_range(Some("00:40"), Some("00:10")).is_err());
        assert!(validate_clip_range(Some("00:10"), None).is_err());
        assert_eq!(format_timecode(3723), "01:02:03");

        assert!(is_instagram_media_url(
            "https://www.instagram.com/reel/ABC123/"
        ));
        assert!(is_instagram_media_url("https://instagram.com/p/XYZ789/"));
        assert!(is_instagram_media_url(
            "https://www.instagram.com/reels/DEF456/"
        ));
        assert!(is_instagram_media_url(
            "https://www.instagram.com/tv/GHI000/"
        ));
        assert!(!is_instagram_media_url("https://www.instagram.com/explore/"));
        assert!(!is_instagram_media_url("https://example.com/reel/123"));
    }
}
