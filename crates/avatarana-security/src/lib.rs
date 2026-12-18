use avatarana_domain::DomainError;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Component, Path, PathBuf};
use url::Url;

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "auth",
    "authorization",
    "key",
    "api_key",
    "apikey",
    "signature",
    "sig",
    "password",
    "secret",
    "x-amz-signature",
    "x-amz-security-token",
    "x-goog-signature",
];

/// Validates that a user-provided download URL uses HTTP or HTTPS with a valid host.
pub fn validate_download_url(raw: &str) -> Result<Url, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation("URL cannot be empty".into()));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(DomainError::Security(
            "URL contains forbidden control characters".into(),
        ));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|e| DomainError::Validation(format!("invalid URL '{trimmed}': {e}")))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(DomainError::Security(format!(
                "unsupported URL scheme '{other}'; only http and https are allowed"
            )));
        }
    }
    if parsed.host_str().is_none() {
        return Err(DomainError::Validation("URL must contain a host".into()));
    }
    Ok(parsed)
}

/// Validates that a URL uses HTTP/HTTPS and does not target localhost, `.local`, `.internal`,
/// or non-public IP addresses (preventing SSRF from untrusted browser/web inputs).
pub fn validate_public_url(raw: &str) -> Result<Url, DomainError> {
    let parsed = validate_download_url(raw)?;
    check_url_host_is_public(&parsed)?;
    Ok(parsed)
}

/// Checks a parsed URL's host against loopback/private/link-local targets.
pub fn check_url_host_is_public(url: &Url) -> Result<(), DomainError> {
    let host = url
        .host_str()
        .ok_or_else(|| DomainError::Validation("URL must contain a host".into()))?;
    let trimmed = host.trim_start_matches('[').trim_end_matches(']');
    let lower = trimmed.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return Err(DomainError::Security(format!(
            "prohibited local hostname '{host}'"
        )));
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        validate_public_ip(ip)?;
    }
    Ok(())
}

/// Resolves DNS for a public URL and rejects any resolved non-public IPs (anti-DNS-rebinding SSRF guard).
pub async fn resolve_and_validate_public_url(url: &Url) -> Result<(), DomainError> {
    check_url_host_is_public(url)?;
    let Some(host) = url.host_str() else {
        return Err(DomainError::Validation("URL must contain a host".into()));
    };
    let port = url.port_or_known_default().unwrap_or(80);
    let trimmed = host.trim_start_matches('[').trim_end_matches(']');
    if trimmed.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    if let Ok(addrs) = tokio::net::lookup_host((trimmed, port)).await {
        for addr in addrs {
            validate_public_ip(addr.ip())?;
        }
    }
    Ok(())
}

/// Redacts embedded credentials and sensitive query parameters for logs and event records.
#[must_use]
pub fn redact_url(url: &Url) -> String {
    let mut clone = url.clone();
    if !clone.username().is_empty() {
        let _ = clone.set_username("***");
    }
    if clone.password().is_some() {
        let _ = clone.set_password(Some("***"));
    }
    let pairs: Vec<(String, String)> = clone
        .query_pairs()
        .map(|(k, v)| {
            let lower = k.to_ascii_lowercase();
            if SENSITIVE_QUERY_KEYS.contains(&lower.as_str()) {
                (k.into_owned(), "***".to_string())
            } else {
                (k.into_owned(), v.into_owned())
            }
        })
        .collect();
    if pairs.is_empty() {
        clone.set_query(None);
    } else {
        let mut ser = clone.query_pairs_mut();
        ser.clear();
        for (k, v) in pairs {
            ser.append_pair(&k, &v);
        }
    }
    clone.to_string()
}

/// Sanitizes an untrusted filename from a URL or `Content-Disposition` header.
#[must_use]
pub fn sanitize_filename(raw: &str, fallback_stem: &str) -> String {
    // Strip any path components regardless of OS separator.
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| c.is_whitespace() || c == '.');

    let mut cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();

    cleaned = cleaned
        .trim_matches(|c: char| c.is_whitespace() || c == '.')
        .to_string();

    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        cleaned = fallback_stem.to_string();
    }

    // Check Windows reserved device names against the stem before the first dot.
    let stem = cleaned.split('.').next().unwrap_or("");
    if WINDOWS_RESERVED_NAMES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
    {
        cleaned = format!("_{cleaned}");
    }

    clamp_filename_length(&cleaned, 200)
}

fn clamp_filename_length(name: &str, max_chars: usize) -> String {
    if name.chars().count() <= max_chars {
        return name.to_string();
    }
    if let Some(dot_idx) = name.rfind('.') {
        let ext = &name[dot_idx..];
        let ext_len = ext.chars().count();
        if ext_len < 24 && ext_len + 8 <= max_chars {
            let keep = max_chars - ext_len;
            let prefix: String = name[..dot_idx].chars().take(keep).collect();
            return format!("{prefix}{ext}");
        }
    }
    name.chars().take(max_chars).collect()
}

/// Ensures `filename` resolves strictly within `dir` without traversal or nested components.
pub fn ensure_path_within_dir(dir: &Path, filename: &str) -> Result<PathBuf, DomainError> {
    if filename.is_empty() || filename == "." || filename == ".." {
        return Err(DomainError::Security(
            "invalid empty or relative filename".into(),
        ));
    }
    let rel = Path::new(filename);
    let mut components = rel.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(single)), None) => Ok(dir.join(single)),
        _ => Err(DomainError::Security(format!(
            "filename '{filename}' contains forbidden path traversal or directory components"
        ))),
    }
}

/// Validates that a destination directory is non-empty and free of parent-dir (`..`) traversal.
pub fn validate_output_dir(raw: &str) -> Result<PathBuf, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation(
            "output directory cannot be empty".into(),
        ));
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(DomainError::Security(
                "output directory must not contain '..' path traversal".into(),
            ));
        }
    }
    Ok(path)
}

/// SSRF defense helper for future crawler & remote metadata fetches: blocks loopback,
/// private, link-local, multicast, and unspecified IP ranges.
pub fn validate_public_ip(ip: IpAddr) -> Result<(), DomainError> {
    match ip {
        IpAddr::V4(v4) => validate_public_ipv4(v4),
        IpAddr::V6(v6) => validate_public_ipv6(v6),
    }
}

fn validate_public_ipv4(ip: Ipv4Addr) -> Result<(), DomainError> {
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (64..=127).contains(&octets[1]);
    if ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_documentation()
        || is_cgnat
    {
        return Err(DomainError::Security(format!(
            "prohibited non-public IPv4 address: {ip}"
        )));
    }
    Ok(())
}

fn validate_public_ipv6(ip: Ipv6Addr) -> Result<(), DomainError> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return validate_public_ipv4(mapped);
    }
    let segs = ip.segments();
    let is_unique_local = (segs[0] & 0xfe00) == 0xfc00;
    let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
    if ip.is_loopback()
        || ip.is_multicast()
        || ip.is_unspecified()
        || is_unique_local
        || is_link_local
    {
        return Err(DomainError::Security(format!(
            "prohibited non-public IPv6 address: {ip}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_http_schemes() {
        assert!(validate_download_url("file:///C:/Windows/System32").is_err());
        assert!(validate_download_url("javascript:alert(1)").is_err());
        assert!(validate_download_url("ftp://example.com/a.zip").is_err());
        assert!(validate_download_url("https://example.com/file.zip").is_ok());
        assert!(validate_download_url("http://127.0.0.1:8080/test.bin").is_ok());
    }

    #[test]
    fn redacts_secrets_in_urls() {
        let url =
            Url::parse("https://alice:s3cr3t@example.com/dl?id=42&token=abcd&sig=xyz").unwrap();
        let redacted = redact_url(&url);
        assert!(!redacted.contains("s3cr3t"));
        assert!(!redacted.contains("abcd"));
        assert!(!redacted.contains("xyz"));
        assert!(redacted.contains("id=42"));
    }

    #[test]
    fn sanitizes_traversal_and_windows_reserved_names() {
        assert_eq!(sanitize_filename("../../evil\\file.zip", "dl"), "file.zip");
        assert_eq!(sanitize_filename("CON.txt", "dl"), "_CON.txt");
        assert_eq!(sanitize_filename("nul", "dl"), "_nul");
        assert_eq!(sanitize_filename("a<b>c:d?.bin", "dl"), "a_b_c_d_.bin");
        assert_eq!(sanitize_filename("...", "fallback"), "fallback");
    }

    #[test]
    fn enforces_path_containment() {
        let dir = Path::new("C:\\Downloads");
        assert!(ensure_path_within_dir(dir, "../escape.zip").is_err());
        assert!(ensure_path_within_dir(dir, "sub/file.zip").is_err());
        assert_eq!(
            ensure_path_within_dir(dir, "archive.zip").unwrap(),
            dir.join("archive.zip")
        );
    }

    #[test]
    fn blocks_ssrf_private_ips() {
        assert!(validate_public_ip("127.0.0.1".parse().unwrap()).is_err());
        assert!(validate_public_ip("10.0.0.5".parse().unwrap()).is_err());
        assert!(validate_public_ip("169.254.169.254".parse().unwrap()).is_err());
        assert!(validate_public_ip("192.168.1.1".parse().unwrap()).is_err());
        assert!(validate_public_ip("::1".parse().unwrap()).is_err());
        assert!(validate_public_ip("fc00::1".parse().unwrap()).is_err());
        assert!(validate_public_ip("93.184.216.34".parse().unwrap()).is_ok());

        assert!(validate_public_url("http://127.0.0.1:8080/a.mp4").is_err());
        assert!(validate_public_url("http://localhost/a.mp4").is_err());
        assert!(validate_public_url("http://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_public_url("http://[::1]/a.mp4").is_err());
        assert!(validate_public_url("https://cdn.example.com/a.mp4").is_ok());
    }
}
