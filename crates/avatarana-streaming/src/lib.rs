use avatarana_domain::{
    ConflictPolicy, DomainError, DownloadId, MediaAsset, MediaFormat, MediaProtocol,
};
use avatarana_http::HttpClient;
use avatarana_media::{
    classify_protocol, detect_drm_in_manifest, ensure_no_drm, ExternalMediaAdapter, FfmpegAdapter,
};
use avatarana_security::{sanitize_filename, validate_download_url};
use avatarana_storage::{
    finalize_download, open_temp_writer, prepare_temp_file, temp_part_path, FinalizedFile,
};
use chrono::Utc;
use futures_util::StreamExt;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::io::Write;
use std::path::Path;
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ParsedHlsMedia {
    pub segment_urls: Vec<Url>,
    pub is_drm: bool,
}

#[derive(Debug, Clone)]
pub struct ParsedDashManifest {
    pub formats: Vec<MediaFormat>,
    pub segment_urls_by_format: Vec<(String, Vec<Url>)>,
    pub is_drm: bool,
}

/// Parses an HLS `.m3u8` master playlist into selectable `MediaFormat` variants,
/// including separate `#EXT-X-MEDIA:TYPE=AUDIO` renditions when declared by the source.
pub fn parse_hls_master(base_url: &Url, body: &str) -> Result<Vec<MediaFormat>, DomainError> {
    let mut formats = Vec::new();
    let lines: Vec<&str> = body.lines().map(str::trim).collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        if let Some(attrs) = line.strip_prefix("#EXT-X-MEDIA:") {
            let media_type =
                extract_m3u8_attr(attrs, "TYPE").map(|s| s.trim_matches('"').to_ascii_uppercase());
            if media_type.as_deref() == Some("AUDIO") {
                if let Some(raw_uri) = extract_m3u8_attr(attrs, "URI") {
                    let clean_uri = raw_uri.trim_matches('"');
                    let resolved = base_url.join(clean_uri).map_err(|e| {
                        DomainError::Validation(format!("invalid HLS audio rendition URL: {e}"))
                    })?;
                    let name = extract_m3u8_attr(attrs, "NAME")
                        .map(|s| s.trim_matches('"'))
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Audio Track");
                    let lang = extract_m3u8_attr(attrs, "LANGUAGE")
                        .map(|s| s.trim_matches('"'))
                        .filter(|s| !s.is_empty());
                    let label = match lang {
                        Some(l) => format!("Audio Only ({name} · {l})"),
                        None => format!("Audio Only ({name})"),
                    };
                    formats.push(MediaFormat {
                        format_id: format!("hls-audio-{}", formats.len()),
                        label,
                        mime_type: Some("audio/mp4".into()),
                        codecs: extract_m3u8_attr(attrs, "CHANNELS")
                            .map(|s| format!("{}ch", s.trim_matches('"'))),
                        resolution: None,
                        bandwidth_bps: None,
                        stream_url: resolved.to_string(),
                    });
                }
            }
        } else if let Some(attrs) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let bandwidth =
                extract_m3u8_attr(attrs, "BANDWIDTH").and_then(|v| v.parse::<u64>().ok());
            let resolution = extract_m3u8_attr(attrs, "RESOLUTION").map(str::to_string);
            let codecs =
                extract_m3u8_attr(attrs, "CODECS").map(|s| s.trim_matches('"').to_string());

            // Find next non-empty, non-comment URI line.
            let mut j = i + 1;
            while j < lines.len() && (lines[j].is_empty() || lines[j].starts_with('#')) {
                j += 1;
            }
            if j < lines.len() {
                let resolved = base_url.join(lines[j]).map_err(|e| {
                    DomainError::Validation(format!("invalid HLS variant URL: {e}"))
                })?;
                let is_audio_only = resolution.is_none()
                    && codecs
                        .as_deref()
                        .map(|c| c.starts_with("mp4a") && !c.contains("avc") && !c.contains("hvc"))
                        .unwrap_or(false);
                let label = match (is_audio_only, &resolution, bandwidth) {
                    (true, _, Some(bw)) => format!("Audio Only ({} kbps)", bw / 1000),
                    (true, _, None) => "Audio Only".to_string(),
                    (false, Some(res), Some(bw)) => format!("{res} ({} kbps)", bw / 1000),
                    (false, Some(res), None) => res.clone(),
                    (false, None, Some(bw)) => format!("{} kbps", bw / 1000),
                    (false, None, None) => format!("Variant {}", formats.len() + 1),
                };
                formats.push(MediaFormat {
                    format_id: format!("hls-{}", formats.len()),
                    label,
                    mime_type: Some(if is_audio_only {
                        "audio/mp4".into()
                    } else {
                        "application/vnd.apple.mpegurl".into()
                    }),
                    codecs,
                    resolution,
                    bandwidth_bps: bandwidth,
                    stream_url: resolved.to_string(),
                });
            }
            i = j;
        }
        i += 1;
    }

    Ok(formats)
}

/// Parses an HLS media playlist into concrete segment URLs (checking for DRM).
pub fn parse_hls_media(base_url: &Url, body: &str) -> Result<ParsedHlsMedia, DomainError> {
    let is_drm = detect_drm_in_manifest(body);
    let mut segment_urls = Vec::new();

    for raw_line in body.lines().map(str::trim) {
        if raw_line.is_empty() {
            continue;
        }
        if let Some(rest) = raw_line.strip_prefix("#EXT-X-MAP:") {
            if let Some(uri) = extract_m3u8_attr(rest, "URI") {
                let clean = uri.trim_matches('"');
                let resolved = base_url
                    .join(clean)
                    .map_err(|e| DomainError::Validation(format!("invalid EXT-X-MAP URI: {e}")))?;
                segment_urls.push(resolved);
            }
            continue;
        }
        if raw_line.starts_with('#') {
            continue;
        }
        let resolved = base_url
            .join(raw_line)
            .map_err(|e| DomainError::Validation(format!("invalid HLS segment URL: {e}")))?;
        segment_urls.push(resolved);
    }

    Ok(ParsedHlsMedia {
        segment_urls,
        is_drm,
    })
}

fn extract_m3u8_attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}=");
    let mut in_quotes = false;
    let mut start = 0;
    let bytes = attrs.as_bytes();
    for i in 0..=bytes.len() {
        let at_end = i == bytes.len();
        let is_comma = !at_end && bytes[i] == b',' && !in_quotes;
        if !at_end && bytes[i] == b'"' {
            in_quotes = !in_quotes;
        }
        if at_end || is_comma {
            let part = attrs[start..i].trim();
            if let Some(val) = part.strip_prefix(&prefix) {
                return Some(val);
            }
            start = i + 1;
        }
    }
    None
}

/// Parses a DASH `.mpd` manifest into `MediaFormat` options and segment lists.
pub fn parse_dash_manifest(base_url: &Url, xml: &str) -> Result<ParsedDashManifest, DomainError> {
    let is_drm = detect_drm_in_manifest(xml);
    let mut reader = Reader::from_reader(xml.as_bytes());
    reader.config_mut().trim_text(true);

    let mut formats = Vec::new();
    let mut seg_map: Vec<(String, Vec<Url>)> = Vec::new();

    let mut current_mime: Option<String> = None;
    let mut current_rep_id: Option<String> = None;
    let mut current_bw: Option<u64> = None;
    let mut current_res: Option<String> = None;
    let mut current_codecs: Option<String> = None;
    let mut current_base_url: Option<String> = None;
    let mut current_segments: Vec<Url> = Vec::new();
    let mut reading_base_url = false;

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = e.name();
                match name.as_ref() {
                    "AdaptationSet" => {
                        current_mime = attr_val(e, "mimeType");
                    }
                    "Representation" => {
                        current_rep_id =
                            attr_val(e, "id").or_else(|| Some(format!("rep-{}", formats.len())));
                        current_bw = attr_val(e, "bandwidth").and_then(|v| v.parse().ok());
                        let w = attr_val(e, "width");
                        let h = attr_val(e, "height");
                        current_res = match (w, h) {
                            (Some(w), Some(h)) => Some(format!("{w}x{h}")),
                            _ => None,
                        };
                        current_codecs = attr_val(e, "codecs");
                        current_base_url = None;
                        current_segments.clear();
                    }
                    "BaseURL" => {
                        reading_base_url = true;
                    }
                    "Initialization" => {
                        if let Some(src) = attr_val(e, "sourceURL") {
                            if let Ok(u) = base_url.join(&src) {
                                current_segments.push(u);
                            }
                        }
                    }
                    "SegmentURL" => {
                        if let Some(media) = attr_val(e, "media") {
                            if let Ok(u) = base_url.join(&media) {
                                current_segments.push(u);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = e.name();
                match name.as_ref() {
                    "Initialization" => {
                        if let Some(src) = attr_val(e, "sourceURL") {
                            if let Ok(u) = base_url.join(&src) {
                                current_segments.push(u);
                            }
                        }
                    }
                    "SegmentURL" => {
                        if let Some(media) = attr_val(e, "media") {
                            if let Ok(u) = base_url.join(&media) {
                                current_segments.push(u);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if reading_base_url {
                    let txt = e.as_ref().trim().to_string();
                    if !txt.is_empty() {
                        current_base_url = Some(txt);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.name();
                if name.as_ref() == "BaseURL" {
                    reading_base_url = false;
                } else if name.as_ref() == "Representation" {
                    if let Some(rep_id) = current_rep_id.take() {
                        let stream_url = if let Some(ref rel) = current_base_url {
                            base_url
                                .join(rel)
                                .map(|u| u.to_string())
                                .unwrap_or_else(|_| base_url.to_string())
                        } else {
                            base_url.to_string()
                        };

                        if current_segments.is_empty() {
                            if let Ok(u) = validate_download_url(&stream_url) {
                                current_segments.push(u);
                            }
                        }

                        let is_audio = current_mime
                            .as_deref()
                            .map(|m| m.to_ascii_lowercase().starts_with("audio/"))
                            .unwrap_or(false);
                        let label = match (is_audio, &current_res, current_bw) {
                            (true, _, Some(bw)) => format!("Audio Only ({} kbps)", bw / 1000),
                            (true, _, None) => format!("Audio Only ({rep_id})"),
                            (false, Some(res), Some(bw)) => format!("{res} ({} kbps)", bw / 1000),
                            (false, Some(res), None) => res.clone(),
                            (false, None, Some(bw)) => format!("{rep_id} ({} kbps)", bw / 1000),
                            (false, None, None) => rep_id.clone(),
                        };

                        formats.push(MediaFormat {
                            format_id: rep_id.clone(),
                            label,
                            mime_type: current_mime.clone(),
                            codecs: current_codecs.clone(),
                            resolution: current_res.clone(),
                            bandwidth_bps: current_bw,
                            stream_url,
                        });
                        seg_map.push((rep_id, std::mem::take(&mut current_segments)));
                    }
                } else if name.as_ref() == "AdaptationSet" {
                    current_mime = None;
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(DomainError::Validation(format!(
                    "invalid DASH MPD XML: {err}"
                )))
            }
            _ => {}
        }
        buf.clear();
    }

    Ok(ParsedDashManifest {
        formats,
        segment_urls_by_format: seg_map,
        is_drm,
    })
}

fn attr_val(e: &quick_xml::events::BytesStart<'_>, key: &str) -> Option<String> {
    e.attributes().flatten().find_map(|a| {
        if a.key.as_ref() == key {
            Some(a.value.into_owned())
        } else {
            None
        }
    })
}

/// Probes a media URL (Direct, HLS `.m3u8`, or DASH `.mpd`) and discovers formats.
pub async fn probe_media(
    http: &HttpClient,
    raw_url: &str,
    source_page_url: Option<&str>,
) -> Result<MediaAsset, DomainError> {
    let url = validate_download_url(raw_url)?;
    let meta = http.probe(&url, &[]).await?;
    let protocol = classify_protocol(&meta.final_url, meta.mime_type.as_deref());

    match protocol {
        MediaProtocol::Direct => avatarana_media::build_direct_media_asset(
            meta.final_url.as_str(),
            source_page_url,
            meta.mime_type,
        ),
        MediaProtocol::Hls => {
            let body = fetch_text(http, &meta.final_url).await?;
            let is_drm = detect_drm_in_manifest(&body);
            let formats = if body.contains("#EXT-X-STREAM-INF:") {
                parse_hls_master(&meta.final_url, &body)?
            } else {
                vec![MediaFormat {
                    format_id: "hls-default".into(),
                    label: meta.suggested_filename.clone(),
                    mime_type: meta.mime_type.clone(),
                    codecs: None,
                    resolution: None,
                    bandwidth_bps: None,
                    stream_url: meta.final_url.to_string(),
                }]
            };
            Ok(MediaAsset {
                id: Uuid::new_v4(),
                source_page_url: source_page_url
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(meta.final_url.as_str())
                    .to_string(),
                media_url: meta.final_url.to_string(),
                title: Some(meta.suggested_filename),
                protocol: MediaProtocol::Hls,
                mime_type: meta.mime_type,
                formats,
                is_drm_protected: is_drm,
                created_at: Utc::now(),
            })
        }
        MediaProtocol::Dash => {
            let body = fetch_text(http, &meta.final_url).await?;
            let parsed = parse_dash_manifest(&meta.final_url, &body)?;
            Ok(MediaAsset {
                id: Uuid::new_v4(),
                source_page_url: source_page_url
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(meta.final_url.as_str())
                    .to_string(),
                media_url: meta.final_url.to_string(),
                title: Some(meta.suggested_filename),
                protocol: MediaProtocol::Dash,
                mime_type: meta.mime_type,
                formats: parsed.formats,
                is_drm_protected: parsed.is_drm,
                created_at: Utc::now(),
            })
        }
    }
}

/// Downloads a non-DRM HLS or DASH media asset into `output_dir` by fetching and concatenating
/// its segments into `.avatarana.part` and atomically finalizing with SHA-256 verification.
pub async fn download_stream_asset(
    http: &HttpClient,
    asset: &MediaAsset,
    format_id: Option<&str>,
    output_dir: &Path,
    override_filename: Option<&str>,
) -> Result<FinalizedFile, DomainError> {
    download_stream_asset_with_progress(
        http,
        asset,
        format_id,
        output_dir,
        override_filename,
        |_, _, _| {},
    )
    .await
}

/// Same as `download_stream_asset`, invoking `on_progress(downloaded_bytes, segments_done, total_segments)`
/// as chunks arrive so background job runners can publish live progress.
pub async fn download_stream_asset_with_progress<F>(
    http: &HttpClient,
    asset: &MediaAsset,
    format_id: Option<&str>,
    output_dir: &Path,
    override_filename: Option<&str>,
    mut on_progress: F,
) -> Result<FinalizedFile, DomainError>
where
    F: FnMut(u64, usize, usize),
{
    ensure_no_drm(asset)?;

    let chosen_format = format_id
        .and_then(|fid| asset.formats.iter().find(|f| f.format_id == fid))
        .or_else(|| asset.formats.first())
        .ok_or_else(|| DomainError::Validation("media asset has no downloadable formats".into()))?;

    let is_audio_format = chosen_format
        .mime_type
        .as_deref()
        .map(|m| m.to_ascii_lowercase().starts_with("audio/"))
        .unwrap_or(false);

    // If downloading a DASH video format that also declares a separate audio AdaptationSet
    // and external `ffmpeg` is available, capture paired audio segments too so `-c copy` muxes audio.
    let mut paired_audio_segments: Option<Vec<Url>> = None;
    let stream_url = validate_download_url(&chosen_format.stream_url)?;
    let segment_urls: Vec<Url> = match asset.protocol {
        MediaProtocol::Direct => vec![stream_url],
        MediaProtocol::Hls => {
            let playlist_body = fetch_text(http, &stream_url).await?;
            let parsed = parse_hls_media(&stream_url, &playlist_body)?;
            if parsed.is_drm {
                return Err(DomainError::Security(
                    "DRM-protected or encrypted HLS stream is not supported".into(),
                ));
            }
            if parsed.segment_urls.is_empty() {
                return Err(DomainError::Validation(
                    "HLS media playlist contains zero segments".into(),
                ));
            }
            parsed.segment_urls
        }
        MediaProtocol::Dash => {
            let mpd_url = validate_download_url(&asset.media_url)?;
            let body = fetch_text(http, &mpd_url).await?;
            let parsed = parse_dash_manifest(&mpd_url, &body)?;
            if parsed.is_drm {
                return Err(DomainError::Security(
                    "DRM-protected DASH stream is not supported".into(),
                ));
            }
            if !is_audio_format && FfmpegAdapter::new().is_available() {
                if let Some(audio_fmt) = parsed.formats.iter().find(|f| {
                    f.mime_type
                        .as_deref()
                        .map(|m| m.to_ascii_lowercase().starts_with("audio/"))
                        .unwrap_or(false)
                }) {
                    if let Some((_, a_urls)) = parsed
                        .segment_urls_by_format
                        .iter()
                        .find(|(fid, _)| fid == &audio_fmt.format_id)
                    {
                        if !a_urls.is_empty() {
                            paired_audio_segments = Some(a_urls.clone());
                        }
                    }
                }
            }
            parsed
                .segment_urls_by_format
                .into_iter()
                .find(|(fid, _)| fid == &chosen_format.format_id)
                .map(|(_, urls)| urls)
                .filter(|urls| !urls.is_empty())
                .unwrap_or_else(|| vec![stream_url])
        }
    };

    let default_ext = match (asset.protocol, is_audio_format) {
        (MediaProtocol::Hls, true) | (MediaProtocol::Dash, true) => "m4a",
        (MediaProtocol::Hls, false) => "ts",
        (MediaProtocol::Dash, false) => "mp4",
        (MediaProtocol::Direct, true) => "m4a",
        (MediaProtocol::Direct, false) => "bin",
    };
    let base_title = override_filename
        .filter(|s| !s.trim().is_empty())
        .or(asset.title.as_deref())
        .unwrap_or("stream");
    let stem = base_title
        .trim_end_matches(".m3u8")
        .trim_end_matches(".mpd");
    let raw_name = if stem.contains('.') {
        stem.to_string()
    } else {
        format!("{stem}.{default_ext}")
    };
    let safe_name = sanitize_filename(&raw_name, "stream.bin");

    let temp_id = DownloadId::new();
    let temp_path = temp_part_path(output_dir, &safe_name, &temp_id)?;
    write_segments_to_file(http, &segment_urls, &temp_path, &mut on_progress).await?;

    if let Some(audio_urls) = paired_audio_segments {
        let video_part_id = DownloadId::new();
        let audio_part_id = DownloadId::new();
        let video_temp = temp_part_path(output_dir, &format!("v_{safe_name}"), &video_part_id)?;
        let audio_temp = temp_part_path(output_dir, &format!("a_{safe_name}"), &audio_part_id)?;
        std::fs::rename(&temp_path, &video_temp).map_err(|e| {
            DomainError::Storage(format!("failed staging video stream before mux: {e}"))
        })?;
        let audio_res =
            write_segments_to_file(http, &audio_urls, &audio_temp, &mut |_, _, _| {}).await;
        if audio_res.is_ok()
            && FfmpegAdapter::new()
                .mux_video_and_audio(&video_temp, &audio_temp, &temp_path)
                .is_ok()
        {
            let _ = std::fs::remove_file(&video_temp);
            let _ = std::fs::remove_file(&audio_temp);
        } else {
            let _ = std::fs::remove_file(&audio_temp);
            if !temp_path.exists() {
                let _ = std::fs::rename(&video_temp, &temp_path);
            }
        }
    }

    finalize_download(
        &temp_path,
        output_dir,
        &safe_name,
        None,
        None,
        ConflictPolicy::Rename,
    )
}

async fn write_segments_to_file<F>(
    http: &HttpClient,
    segment_urls: &[Url],
    dest_path: &Path,
    on_progress: &mut F,
) -> Result<(), DomainError>
where
    F: FnMut(u64, usize, usize),
{
    prepare_temp_file(dest_path, None)?;
    let mut writer = open_temp_writer(dest_path)?;
    let total_segments = segment_urls.len();
    let mut downloaded_bytes: u64 = 0;

    for (idx, seg_url) in segment_urls.iter().enumerate() {
        let resp = http
            .fetch_stream(seg_url, None, None, &[])
            .await
            .map_err(clarify_expired_stream_error)?;
        let mut bytes_stream = resp.bytes_stream();
        while let Some(chunk_res) = bytes_stream.next().await {
            let chunk = chunk_res.map_err(|e| DomainError::RecoverableNetwork(e.to_string()))?;
            writer
                .write_all(&chunk)
                .map_err(|e| DomainError::Storage(format!("stream write failed: {e}")))?;
            downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
            on_progress(downloaded_bytes, idx + 1, total_segments);
        }
    }
    writer
        .flush()
        .map_err(|e| DomainError::Storage(format!("stream flush failed: {e}")))?;
    writer
        .sync_data()
        .map_err(|e| DomainError::Storage(format!("stream sync failed: {e}")))?;
    Ok(())
}

fn clarify_expired_stream_error(err: DomainError) -> DomainError {
    match err {
        DomainError::PermanentHttp {
            status,
            ref message,
        } if matches!(status, 401 | 403 | 404 | 410) => DomainError::PermanentHttp {
            status,
            message: format!(
                "media stream expired or denied access ({message}); reload the page to re-detect"
            ),
        },
        other => other,
    }
}

async fn fetch_text(http: &HttpClient, url: &Url) -> Result<String, DomainError> {
    let resp = http
        .fetch_stream(url, None, None, &[])
        .await
        .map_err(clarify_expired_stream_error)?;
    resp.text()
        .await
        .map_err(|e| DomainError::RecoverableNetwork(format!("failed reading manifest: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hls_master_and_media_playlists() {
        let base = Url::parse("https://cdn.example.com/live/master.m3u8").unwrap();
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1500000,RESOLUTION=1280x720,CODECS=\"avc1.4d401f\"\n720p/index.m3u8\n";
        let formats = parse_hls_master(&base, master).unwrap();
        assert_eq!(formats.len(), 1);
        assert_eq!(formats[0].resolution.as_deref(), Some("1280x720"));
        assert_eq!(
            formats[0].stream_url,
            "https://cdn.example.com/live/720p/index.m3u8"
        );

        let media_base = Url::parse(&formats[0].stream_url).unwrap();
        let media = "#EXTM3U\n#EXTINF:4.0,\nseg1.ts\n#EXTINF:4.0,\nseg2.ts\n#EXT-X-ENDLIST\n";
        let parsed = parse_hls_media(&media_base, media).unwrap();
        assert!(!parsed.is_drm);
        assert_eq!(parsed.segment_urls.len(), 2);
        assert_eq!(
            parsed.segment_urls[0].as_str(),
            "https://cdn.example.com/live/720p/seg1.ts"
        );
    }

    #[test]
    fn parses_dash_mpd_and_flags_drm() {
        let base = Url::parse("https://cdn.example.com/dash/manifest.mpd").unwrap();
        let mpd = r#"<?xml version="1.0"?>
        <MPD>
          <Period>
            <AdaptationSet mimeType="video/mp4">
              <Representation id="v720" bandwidth="2000000" width="1280" height="720">
                <SegmentList>
                  <Initialization sourceURL="init.mp4"/>
                  <SegmentURL media="seg1.m4s"/>
                  <SegmentURL media="seg2.m4s"/>
                </SegmentList>
              </Representation>
            </AdaptationSet>
          </Period>
        </MPD>"#;
        let parsed = parse_dash_manifest(&base, mpd).unwrap();
        assert!(!parsed.is_drm);
        assert_eq!(parsed.formats.len(), 1);
        assert_eq!(parsed.formats[0].format_id, "v720");
        assert_eq!(parsed.segment_urls_by_format[0].1.len(), 3);

        let drm_mpd = r#"<MPD><Period><AdaptationSet><ContentProtection schemeIdUri="urn:mpeg:dash:mp4protection:2011"/></AdaptationSet></Period></MPD>"#;
        assert!(parse_dash_manifest(&base, drm_mpd).unwrap().is_drm);

        let master_with_audio = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"English\",LANGUAGE=\"en\",URI=\"audio/en.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=1920x1080\n1080p.m3u8\n";
        let hls_url = Url::parse("https://cdn.example.com/v/master.m3u8").unwrap();
        let hls_formats = parse_hls_master(&hls_url, master_with_audio).unwrap();
        assert_eq!(hls_formats.len(), 2);
        assert!(hls_formats[0].label.starts_with("Audio Only"));
        assert_eq!(
            hls_formats[0].stream_url,
            "https://cdn.example.com/v/audio/en.m3u8"
        );
    }
}
