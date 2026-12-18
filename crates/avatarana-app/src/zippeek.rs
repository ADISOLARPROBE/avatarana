use avatarana_domain::DomainError;
use avatarana_http::HttpClient;
use avatarana_security::validate_public_url;
use serde::{Deserialize, Serialize};
use url::Url;

const EOCD_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];
const CD_HEADER_SIGNATURE: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const MAX_TAIL_BYTES: u64 = 65_536 + 22;
const MAX_CENTRAL_DIR_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ZipEntryInfo {
    pub name: String,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZipPeekResult {
    pub url: String,
    pub total_archive_bytes: u64,
    pub entries: Vec<ZipEntryInfo>,
}

/// Fetches only the tail and Central Directory of a remote ZIP archive using HTTP `Range`
/// requests without downloading the full archive body.
pub async fn peek_remote_zip(
    http: &HttpClient,
    raw_url: &str,
) -> Result<ZipPeekResult, DomainError> {
    let url = validate_public_url(raw_url)?;
    peek_remote_zip_url(http, &url).await
}

/// Same as `peek_remote_zip`, exposed for local test servers targeting `127.0.0.1`.
#[doc(hidden)]
pub async fn peek_remote_zip_url(
    http: &HttpClient,
    url: &Url,
) -> Result<ZipPeekResult, DomainError> {
    let meta = http.probe(url, &[]).await?;
    let total = meta.total_bytes.ok_or_else(|| {
        DomainError::Validation("remote server did not report ZIP Content-Length".into())
    })?;
    if total < 22 {
        return Err(DomainError::Validation(
            "remote file is too small to be a valid ZIP archive".into(),
        ));
    }
    if !meta.accept_ranges && total > MAX_TAIL_BYTES {
        return Err(DomainError::Validation(
            "remote server does not support HTTP Range requests for remote ZIP peek".into(),
        ));
    }

    let tail_len = total.min(MAX_TAIL_BYTES);
    let tail_start = total - tail_len;
    let tail_bytes = fetch_range_bytes(http, &meta.final_url, tail_start, total - 1).await?;
    let (cd_offset, cd_size) = find_eocd_central_directory(&tail_bytes)?;

    if cd_size > MAX_CENTRAL_DIR_BYTES {
        return Err(DomainError::Validation(format!(
            "ZIP central directory ({cd_size} bytes) exceeds 8 MiB inspection limit"
        )));
    }
    if cd_offset.saturating_add(cd_size) > total {
        return Err(DomainError::Validation(
            "ZIP central directory extends past end of file".into(),
        ));
    }

    let cd_bytes = if cd_offset >= tail_start {
        let local_start = (cd_offset - tail_start) as usize;
        let local_end = local_start.saturating_add(cd_size as usize);
        if local_end <= tail_bytes.len() {
            tail_bytes[local_start..local_end].to_vec()
        } else {
            fetch_range_bytes(
                http,
                &meta.final_url,
                cd_offset,
                cd_offset + cd_size.saturating_sub(1),
            )
            .await?
        }
    } else {
        fetch_range_bytes(
            http,
            &meta.final_url,
            cd_offset,
            cd_offset + cd_size.saturating_sub(1),
        )
        .await?
    };

    let entries = parse_zip_central_directory(&cd_bytes)?;
    Ok(ZipPeekResult {
        url: meta.final_url.to_string(),
        total_archive_bytes: total,
        entries,
    })
}

async fn fetch_range_bytes(
    http: &HttpClient,
    url: &Url,
    start: u64,
    end: u64,
) -> Result<Vec<u8>, DomainError> {
    let resp = http
        .fetch_stream(url, Some((start, Some(end))), None, &[])
        .await?;
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| DomainError::RecoverableNetwork(format!("ZIP range read failed: {e}")))?;
    Ok(bytes.to_vec())
}

pub fn find_eocd_central_directory(tail: &[u8]) -> Result<(u64, u64), DomainError> {
    if tail.len() < 22 {
        return Err(DomainError::Validation("ZIP EOCD buffer too short".into()));
    }
    let mut pos = tail.len() - 22;
    loop {
        if tail[pos..pos + 4] == EOCD_SIGNATURE {
            let comment_len = u16::from_le_bytes([tail[pos + 20], tail[pos + 21]]) as usize;
            if pos + 22 + comment_len == tail.len() {
                let cd_size = u64::from(u32::from_le_bytes([
                    tail[pos + 12],
                    tail[pos + 13],
                    tail[pos + 14],
                    tail[pos + 15],
                ]));
                let cd_offset = u64::from(u32::from_le_bytes([
                    tail[pos + 16],
                    tail[pos + 17],
                    tail[pos + 18],
                    tail[pos + 19],
                ]));
                return Ok((cd_offset, cd_size));
            }
        }
        if pos == 0 {
            break;
        }
        pos -= 1;
    }
    Err(DomainError::Validation(
        "ZIP End of Central Directory signature not found".into(),
    ))
}

pub fn parse_zip_central_directory(cd: &[u8]) -> Result<Vec<ZipEntryInfo>, DomainError> {
    let mut entries = Vec::new();
    let mut offset = 0_usize;

    while offset + 46 <= cd.len() {
        if cd[offset..offset + 4] != CD_HEADER_SIGNATURE {
            break;
        }
        let compressed_size_32 = u32::from_le_bytes([
            cd[offset + 20],
            cd[offset + 21],
            cd[offset + 22],
            cd[offset + 23],
        ]);
        let uncompressed_size_32 = u32::from_le_bytes([
            cd[offset + 24],
            cd[offset + 25],
            cd[offset + 26],
            cd[offset + 27],
        ]);
        let name_len = u16::from_le_bytes([cd[offset + 28], cd[offset + 29]]) as usize;
        let extra_len = u16::from_le_bytes([cd[offset + 30], cd[offset + 31]]) as usize;
        let comment_len = u16::from_le_bytes([cd[offset + 32], cd[offset + 33]]) as usize;

        let total_rec = 46 + name_len + extra_len + comment_len;
        if offset + total_rec > cd.len() {
            return Err(DomainError::Validation(
                "truncated ZIP central directory record".into(),
            ));
        }

        let name = String::from_utf8_lossy(&cd[offset + 46..offset + 46 + name_len]).into_owned();
        let is_dir = name.ends_with('/');
        entries.push(ZipEntryInfo {
            name,
            compressed_size: u64::from(compressed_size_32),
            uncompressed_size: u64::from(uncompressed_size_32),
            is_dir,
        });
        offset += total_rec;
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_zip_central_directory() {
        // Minimal valid Central Directory record + EOCD for "hello/world.txt"
        let name = b"hello/world.txt";
        let mut cd = Vec::new();
        cd.extend_from_slice(&CD_HEADER_SIGNATURE);
        cd.extend_from_slice(&[0u8; 16]);
        cd.extend_from_slice(&120_u32.to_le_bytes()); // compressed_size
        cd.extend_from_slice(&250_u32.to_le_bytes()); // uncompressed_size
        cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0_u16.to_le_bytes()); // extra
        cd.extend_from_slice(&0_u16.to_le_bytes()); // comment
        cd.extend_from_slice(&[0u8; 12]);
        cd.extend_from_slice(name);

        let mut eocd = Vec::new();
        eocd.extend_from_slice(&EOCD_SIGNATURE);
        eocd.extend_from_slice(&[0u8; 8]);
        eocd.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        eocd.extend_from_slice(&100_u32.to_le_bytes()); // cd_offset
        eocd.extend_from_slice(&0_u16.to_le_bytes()); // comment_len

        let (offset, size) = find_eocd_central_directory(&eocd).unwrap();
        assert_eq!(offset, 100);
        assert_eq!(size, cd.len() as u64);

        let entries = parse_zip_central_directory(&cd).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "hello/world.txt");
        assert_eq!(entries[0].compressed_size, 120);
        assert_eq!(entries[0].uncompressed_size, 250);
        assert!(!entries[0].is_dir);
    }
}
