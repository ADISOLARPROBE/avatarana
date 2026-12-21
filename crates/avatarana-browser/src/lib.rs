use avatarana_domain::{AddDownloadRequest, DomainError, DownloadId, ProbeMediaRequest};
use avatarana_security::{sanitize_filename, validate_public_url};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_MESSAGE_BYTES: usize = 1_048_576;
pub const BRIDGE_TOKEN_HEADER: &str = "x-avatarana-bridge-token";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BridgeDescriptor {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

#[must_use]
pub fn bridge_descriptor_path(db_path: &Path) -> PathBuf {
    db_path.with_file_name("desktop-bridge.json")
}

#[must_use]
pub fn read_bridge_descriptor(path: &Path) -> Option<BridgeDescriptor> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<BridgeDescriptor>(&raw).ok()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeRequest {
    pub version: u32,
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDownloadPayload {
    pub url: String,
    pub file_name: Option<String>,
    pub page_url: Option<String>,
    pub referrer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectMediaPayload {
    pub url: String,
    pub page_url: Option<String>,
    pub title: Option<String>,
    pub media_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadMediaPayload {
    pub asset_id: Option<String>,
    pub format_id: Option<String>,
    pub url: Option<String>,
    pub file_name: Option<String>,
    pub page_url: Option<String>,
    pub referrer: Option<String>,
    pub media_type: Option<String>,
    #[serde(default)]
    pub clip_start: Option<String>,
    #[serde(default)]
    pub clip_end: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetDownloadStatusPayload {
    pub download_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeResponse {
    pub version: u32,
    pub id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<NativeError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeError {
    pub code: String,
    pub message: String,
}

impl NativeResponse {
    #[must_use]
    pub fn success(id: impl Into<String>, result: serde_json::Value) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            id: id.into(),
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    #[must_use]
    pub fn failure(id: impl Into<String>, err: &DomainError) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            id: id.into(),
            ok: false,
            result: None,
            error: Some(NativeError {
                code: err.code().to_string(),
                message: err.to_string(),
            }),
        }
    }
}

/// Validates and converts a browser Native Messaging `add_download` payload into an `AddDownloadRequest`.
/// Blocks local/private SSRF targets so websites cannot reach loopback or intranet endpoints.
pub fn parse_add_download_payload(
    payload: &serde_json::Value,
) -> Result<AddDownloadRequest, DomainError> {
    let parsed: AddDownloadPayload = serde_json::from_value(payload.clone())
        .map_err(|e| DomainError::Validation(format!("invalid add_download payload: {e}")))?;
    let valid_url = validate_public_url(&parsed.url)?;
    let safe_file_name = parsed
        .file_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| sanitize_filename(s, "download.bin"));

    let mut headers = Vec::new();
    if let Some(ref ref_url) = parsed.referrer.or(parsed.page_url) {
        if let Ok(validated_ref) = validate_public_url(ref_url) {
            headers.push(("Referer".to_string(), validated_ref.to_string()));
        }
    }

    Ok(AddDownloadRequest {
        url: valid_url.to_string(),
        file_name: safe_file_name,
        custom_headers: if headers.is_empty() {
            None
        } else {
            Some(headers)
        },
        start_immediately: Some(true),
        ..Default::default()
    })
}

/// Validates a browser Native Messaging `detect_media` payload against URL/SSRF policy.
pub fn parse_detect_media_payload(
    payload: &serde_json::Value,
) -> Result<(ProbeMediaRequest, Option<String>), DomainError> {
    let parsed: DetectMediaPayload = serde_json::from_value(payload.clone())
        .map_err(|e| DomainError::Validation(format!("invalid detect_media payload: {e}")))?;
    let valid_url = validate_public_url(&parsed.url)?;
    let page_url = parsed
        .page_url
        .as_deref()
        .and_then(|u| validate_public_url(u).ok())
        .map(|u| u.to_string());
    let title = parsed
        .title
        .as_deref()
        .map(|s| sanitize_filename(s, ""))
        .filter(|s| !s.is_empty());

    Ok((
        ProbeMediaRequest {
            url: valid_url.to_string(),
            source_page_url: page_url,
        },
        title,
    ))
}

/// Validates a browser Native Messaging `download_media` payload.
pub fn parse_download_media_payload(
    payload: &serde_json::Value,
) -> Result<DownloadMediaPayload, DomainError> {
    let mut parsed: DownloadMediaPayload = serde_json::from_value(payload.clone())
        .map_err(|e| DomainError::Validation(format!("invalid download_media payload: {e}")))?;

    if parsed.asset_id.is_none() && parsed.url.is_none() {
        return Err(DomainError::Validation(
            "download_media requires either assetId or url".into(),
        ));
    }
    if let Some(ref raw_url) = parsed.url {
        let valid = validate_public_url(raw_url)?;
        parsed.url = Some(valid.to_string());
    }
    if let Some(ref aid) = parsed.asset_id {
        DownloadId::from_str(aid.trim())
            .map_err(|_| DomainError::Validation(format!("invalid assetId '{aid}'")))?;
    }
    parsed.file_name = parsed
        .file_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| sanitize_filename(s, "media.bin"));
    Ok(parsed)
}

/// Validates a browser Native Messaging `get_download_status` payload.
pub fn parse_get_download_status_payload(
    payload: &serde_json::Value,
) -> Result<DownloadId, DomainError> {
    let parsed: GetDownloadStatusPayload =
        serde_json::from_value(payload.clone()).map_err(|e| {
            DomainError::Validation(format!("invalid get_download_status payload: {e}"))
        })?;
    DownloadId::from_str(parsed.download_id.trim()).map_err(|_| {
        DomainError::Validation(format!("invalid downloadId '{}'", parsed.download_id))
    })
}

/// Validates a Chromium/Firefox Native Messaging 4-byte length-prefixed JSON frame.
pub fn read_native_message<R: Read>(reader: &mut R) -> Result<Option<NativeRequest>, DomainError> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => {
            return Err(DomainError::Storage(format!(
                "failed reading native message length: {e}"
            )))
        }
    }

    let len = u32::from_ne_bytes(len_buf) as usize;
    if len == 0 || len > MAX_MESSAGE_BYTES {
        return Err(DomainError::Security(format!(
            "native message size {len} bytes outside allowed bounds (1..={MAX_MESSAGE_BYTES})"
        )));
    }

    let mut body = vec![0u8; len];
    reader
        .read_exact(&mut body)
        .map_err(|e| DomainError::Storage(format!("failed reading native message body: {e}")))?;

    let req: NativeRequest = serde_json::from_slice(&body)
        .map_err(|e| DomainError::Validation(format!("invalid native request JSON: {e}")))?;
    if req.version != PROTOCOL_VERSION {
        return Err(DomainError::Validation(format!(
            "unsupported native messaging protocol version {}",
            req.version
        )));
    }
    if req.id.trim().is_empty() || req.id.len() > 128 {
        return Err(DomainError::Validation(
            "native request id must be 1..=128 characters".into(),
        ));
    }
    Ok(Some(req))
}

/// Writes a Native Messaging 4-byte native-endian length-prefixed JSON response.
pub fn write_native_message<W: Write>(
    writer: &mut W,
    resp: &NativeResponse,
) -> Result<(), DomainError> {
    let encoded = serde_json::to_vec(resp)
        .map_err(|e| DomainError::Internal(format!("failed serializing native response: {e}")))?;
    if encoded.len() > MAX_MESSAGE_BYTES {
        return Err(DomainError::Security(
            "native response exceeds maximum message size".into(),
        ));
    }
    let len_bytes = (encoded.len() as u32).to_ne_bytes();
    writer
        .write_all(&len_bytes)
        .and_then(|()| writer.write_all(&encoded))
        .and_then(|()| writer.flush())
        .map_err(|e| DomainError::Storage(format!("failed writing native response: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn roundtrips_framed_native_messages_and_rejects_oversized_or_unsafe() {
        let req = NativeRequest {
            version: 1,
            id: "req-1".into(),
            kind: "add_download".into(),
            payload: serde_json::json!({
                "url": "https://example.com/archive.zip",
                "fileName": "../../evil.zip",
                "pageUrl": "https://example.com/dl"
            }),
        };
        let bytes = serde_json::to_vec(&req).unwrap();
        let mut frame = (bytes.len() as u32).to_ne_bytes().to_vec();
        frame.extend_from_slice(&bytes);

        let mut cursor = Cursor::new(frame);
        let decoded = read_native_message(&mut cursor).unwrap().unwrap();
        let add_req = parse_add_download_payload(&decoded.payload).unwrap();
        assert_eq!(add_req.file_name.as_deref(), Some("evil.zip"));
        assert_eq!(add_req.url, "https://example.com/archive.zip");

        // Oversized message rejected
        let bad_frame = ((MAX_MESSAGE_BYTES as u32) + 1).to_ne_bytes().to_vec();
        let mut bad_cursor = Cursor::new(bad_frame);
        assert!(read_native_message(&mut bad_cursor).is_err());

        // Unsafe URL scheme and SSRF loopback/metadata hosts rejected
        let unsafe_payload = serde_json::json!({ "url": "file:///C:/Windows/win.ini" });
        assert!(parse_add_download_payload(&unsafe_payload).is_err());
        let ssrf_loopback = serde_json::json!({ "url": "http://127.0.0.1:8080/secret.mp4" });
        assert!(parse_add_download_payload(&ssrf_loopback).is_err());
        let ssrf_meta = serde_json::json!({ "url": "http://169.254.169.254/latest/meta-data" });
        assert!(parse_detect_media_payload(&ssrf_meta).is_err());

        let (probe_req, title) = parse_detect_media_payload(&serde_json::json!({
            "url": "https://cdn.example.com/video/master.m3u8",
            "pageUrl": "https://watch.example.com/v/1",
            "title": "Sample../../Clip"
        }))
        .unwrap();
        assert_eq!(probe_req.url, "https://cdn.example.com/video/master.m3u8");
        assert_eq!(title.as_deref(), Some("Clip"));

        let dm = parse_download_media_payload(&serde_json::json!({
            "url": "https://cdn.example.com/audio/song.m4a",
            "fileName": "../song.m4a"
        }))
        .unwrap();
        assert_eq!(dm.file_name.as_deref(), Some("song.m4a"));

        let db_path = Path::new("data").join("avatarana.db");
        assert_eq!(
            bridge_descriptor_path(&db_path),
            Path::new("data").join("desktop-bridge.json")
        );
    }
}
