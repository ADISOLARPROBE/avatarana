use avatarana_domain::DomainError;
use avatarana_security::sanitize_filename;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH,
    CONTENT_RANGE, CONTENT_TYPE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE, RETRY_AFTER,
};
use reqwest::{Client, Response, StatusCode};
use std::time::{Duration, Instant};
use url::Url;

#[derive(Debug, Clone)]
pub struct HttpClientConfig {
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
    pub pool_max_idle_per_host: usize,
    pub pool_idle_timeout: Duration,
}

impl Default for HttpClientConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(15),
            read_timeout: Duration::from_secs(45),
            pool_max_idle_per_host: 32,
            pool_idle_timeout: Duration::from_secs(90),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResourceMetadata {
    pub final_url: Url,
    pub total_bytes: Option<u64>,
    pub accept_ranges: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub mime_type: Option<String>,
    pub suggested_filename: String,
    pub probe_latency_ms: u64,
}

#[derive(Clone)]
pub struct HttpClient {
    client: Client,
}

impl HttpClient {
    pub fn new() -> Result<Self, DomainError> {
        Self::with_config(&HttpClientConfig::default())
    }

    pub fn with_config(cfg: &HttpClientConfig) -> Result<Self, DomainError> {
        let client = Client::builder()
            .user_agent(concat!("Avatarana/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(cfg.connect_timeout)
            .read_timeout(cfg.read_timeout)
            .tcp_nodelay(true)
            .tcp_keepalive(Some(Duration::from_secs(30)))
            .pool_max_idle_per_host(cfg.pool_max_idle_per_host)
            .pool_idle_timeout(Some(cfg.pool_idle_timeout))
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .map_err(|e| DomainError::Internal(format!("failed to build HTTP client: {e}")))?;
        Ok(Self { client })
    }

    /// Probes remote metadata using `HEAD`, falling back to `GET Range: bytes=0-0` if `HEAD`
    /// is rejected (405/501/403) or omits range/size information.
    pub async fn probe(
        &self,
        url: &Url,
        custom_headers: &[(String, String)],
    ) -> Result<ResourceMetadata, DomainError> {
        let headers = build_custom_headers(custom_headers)?;
        let started = Instant::now();

        let head_resp = self
            .client
            .head(url.clone())
            .headers(headers.clone())
            .send()
            .await;

        let mut head_meta: Option<ResourceMetadata> = None;
        if let Ok(resp) = head_resp {
            let status = resp.status();
            if status.is_success() {
                let mut meta = extract_metadata(url, &resp, false);
                meta.probe_latency_ms =
                    started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
                let has_len = meta.total_bytes.is_some();
                if has_len && meta.accept_ranges {
                    return Ok(meta);
                }
                head_meta = Some(meta);
            } else if !matches!(
                status,
                StatusCode::METHOD_NOT_ALLOWED
                    | StatusCode::NOT_IMPLEMENTED
                    | StatusCode::FORBIDDEN
                    | StatusCode::BAD_REQUEST
            ) {
                return Err(classify_status_response(status, resp.headers(), url));
            }
        }

        // Fallback: GET with Range: bytes=0-0 to verify range support & total length.
        let range_started = Instant::now();
        let range_resp = self
            .client
            .get(url.clone())
            .headers(headers)
            .header(RANGE, "bytes=0-0")
            .send()
            .await
            .map_err(classify_reqwest_error)?;

        let status = range_resp.status();
        if status == StatusCode::PARTIAL_CONTENT || status.is_success() {
            let is_partial = status == StatusCode::PARTIAL_CONTENT;
            let mut meta = extract_metadata(url, &range_resp, is_partial);
            meta.probe_latency_ms = range_started
                .elapsed()
                .as_millis()
                .min(u128::from(u64::MAX)) as u64;
            if meta.total_bytes.is_none() {
                if let Some(ref hm) = head_meta {
                    meta.total_bytes = hm.total_bytes;
                }
            }
            return Ok(meta);
        }

        // Handle 416 Range Not Satisfiable (e.g., 0-byte empty file) gracefully if HEAD succeeded.
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            if let Some(hm) = head_meta {
                return Ok(hm);
            }
        }

        Err(classify_status_response(status, range_resp.headers(), url))
    }

    /// Validates that an alternate mirror serves the exact same byte-identical resource.
    pub async fn verify_mirror_compatibility(
        &self,
        primary: &ResourceMetadata,
        mirror_url: &Url,
        custom_headers: &[(String, String)],
    ) -> Result<ResourceMetadata, DomainError> {
        let meta = self.probe(mirror_url, custom_headers).await?;
        if !meta.accept_ranges {
            return Err(DomainError::Validation(format!(
                "mirror '{}' does not support byte ranges",
                mirror_url
            )));
        }
        match (primary.total_bytes, meta.total_bytes) {
            (Some(p_len), Some(m_len)) if p_len == m_len => {}
            (p, m) => {
                return Err(DomainError::ValidatorMismatch(format!(
                    "mirror '{}' size {:?} does not match primary {:?}",
                    mirror_url, m, p
                )));
            }
        }
        if let (Some(pe), Some(me)) = (&primary.etag, &meta.etag) {
            // Only compare strong ETags strictly; weak CDNs can vary slightly per edge node.
            if !pe.starts_with("W/") && !me.starts_with("W/") && pe != me {
                return Err(DomainError::ValidatorMismatch(format!(
                    "mirror '{}' ETag '{}' mismatches primary '{}'",
                    mirror_url, me, pe
                )));
            }
        }
        Ok(meta)
    }

    /// Starts a byte-range or full-body stream request.
    /// If `range` is `Some((start, Some(end)))`, strictly requires `206 Partial Content`.
    pub async fn fetch_stream(
        &self,
        url: &Url,
        range: Option<(u64, Option<u64>)>,
        if_range: Option<&str>,
        custom_headers: &[(String, String)],
    ) -> Result<Response, DomainError> {
        let mut req = self
            .client
            .get(url.clone())
            .headers(build_custom_headers(custom_headers)?);

        if let Some((start, end_opt)) = range {
            let range_header = match end_opt {
                Some(end) => format!("bytes={start}-{end}"),
                None => format!("bytes={start}-"),
            };
            req = req.header(RANGE, range_header);
            if let Some(validator) = if_range {
                if !validator.trim().is_empty() {
                    req = req.header(IF_RANGE, validator);
                }
            }
        }

        let resp = req.send().await.map_err(classify_reqwest_error)?;
        let status = resp.status();

        if range.is_some() {
            if status == StatusCode::PARTIAL_CONTENT {
                return Ok(resp);
            }
            if status == StatusCode::OK {
                return Err(DomainError::RangeNotSupported);
            }
            if status == StatusCode::PRECONDITION_FAILED
                || status == StatusCode::RANGE_NOT_SATISFIABLE
            {
                return Err(DomainError::ValidatorMismatch(format!(
                    "range request returned HTTP {}",
                    status.as_u16()
                )));
            }
            return Err(classify_status_response(status, resp.headers(), url));
        }

        if status.is_success() {
            Ok(resp)
        } else {
            Err(classify_status_response(status, resp.headers(), url))
        }
    }
}

fn build_custom_headers(pairs: &[(String, String)]) -> Result<HeaderMap, DomainError> {
    let mut map = HeaderMap::new();
    for (k, v) in pairs {
        let name = HeaderName::from_bytes(k.trim().as_bytes())
            .map_err(|e| DomainError::Validation(format!("invalid header name '{k}': {e}")))?;
        let val = HeaderValue::from_str(v.trim())
            .map_err(|e| DomainError::Validation(format!("invalid header value for '{k}': {e}")))?;
        map.insert(name, val);
    }
    Ok(map)
}

fn extract_metadata(original_url: &Url, resp: &Response, is_partial: bool) -> ResourceMetadata {
    let final_url = resp.url().clone();
    let headers = resp.headers();

    let content_range_total = headers
        .get(CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_range_total);

    let content_length = headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok());

    let total_bytes = if is_partial {
        content_range_total
    } else {
        content_range_total.or(content_length)
    };

    let accept_ranges_header = headers
        .get(ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().eq_ignore_ascii_case("bytes"))
        .unwrap_or(false);
    let accept_ranges = is_partial || accept_ranges_header;

    let etag = headers
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());

    let last_modified = headers
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());

    let mime_type = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_string());

    let cd_filename = headers
        .get(CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_disposition_filename);

    let url_filename = final_url
        .path_segments()
        .and_then(|mut segs| segs.next_back())
        .filter(|s| !s.is_empty())
        .map(percent_decode_lossy)
        .or_else(|| {
            original_url
                .path_segments()
                .and_then(|mut segs| segs.next_back())
                .filter(|s| !s.is_empty())
                .map(percent_decode_lossy)
        });

    let raw_name = cd_filename
        .or(url_filename)
        .unwrap_or_else(|| "download.bin".to_string());
    let suggested_filename = sanitize_filename(&raw_name, "download.bin");

    ResourceMetadata {
        final_url,
        total_bytes,
        accept_ranges,
        etag,
        last_modified,
        mime_type,
        suggested_filename,
        probe_latency_ms: 0,
    }
}

/// Parses `Content-Range: bytes 0-0/12345` or `bytes */12345` -> `Some(12345)`.
pub fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total_part) = header_val.split_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

/// Extracts filename from `Content-Disposition`, supporting RFC 5987 `filename*=UTF-8''...` and `filename="..."`.
pub fn parse_content_disposition_filename(header_val: &str) -> Option<String> {
    let mut plain: Option<String> = None;
    for part in header_val.split(';').map(str::trim) {
        let lower = part.to_ascii_lowercase();
        if lower.starts_with("filename*=") {
            let rhs = part["filename*=".len()..].trim().trim_matches('"');
            if let Some((_, encoded)) = rhs.split_once("''") {
                let decoded = percent_decode_lossy(encoded);
                if !decoded.is_empty() {
                    return Some(decoded);
                }
            }
        } else if lower.starts_with("filename=") {
            let rhs = part["filename=".len()..].trim().trim_matches('"');
            if !rhs.is_empty() {
                plain = Some(rhs.to_string());
            }
        }
    }
    plain
}

fn percent_decode_lossy(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn classify_reqwest_error(err: reqwest::Error) -> DomainError {
    if err.is_builder() {
        DomainError::Validation(err.to_string())
    } else {
        DomainError::RecoverableNetwork(err.to_string())
    }
}

pub fn classify_status_error(status: StatusCode, url: &Url) -> DomainError {
    classify_status_response(status, &HeaderMap::new(), url)
}

fn classify_status_response(status: StatusCode, headers: &HeaderMap, _url: &Url) -> DomainError {
    let code = status.as_u16();
    if status == StatusCode::TOO_MANY_REQUESTS {
        let retry_after_secs = headers
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(2)
            .clamp(1, 30);
        return DomainError::RateLimited {
            retry_after_secs,
            message: format!("HTTP 429 Too Many Requests (retry after {retry_after_secs}s)"),
        };
    }
    if status == StatusCode::REQUEST_TIMEOUT || status.is_server_error() {
        DomainError::RecoverableNetwork(format!("HTTP {code}"))
    } else {
        DomainError::PermanentHttp {
            status: code,
            message: status
                .canonical_reason()
                .unwrap_or("HTTP request failed")
                .to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_content_range_and_disposition() {
        assert_eq!(
            parse_content_range_total("bytes 0-0/1048576"),
            Some(1048576)
        );
        assert_eq!(parse_content_range_total("bytes 0-10/*"), None);
        assert_eq!(
            parse_content_disposition_filename("attachment; filename=\"report final.pdf\""),
            Some("report final.pdf".into())
        );
        assert_eq!(
            parse_content_disposition_filename(
                "attachment; filename=\"fallback.txt\"; filename*=UTF-8''hello%20world.txt"
            ),
            Some("hello world.txt".into())
        );
    }
}
