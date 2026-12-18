use crate::bencode::{decode_with_info_slice, BValue};
use avatarana_domain::{DomainError, TorrentFileEntry};
use avatarana_security::sanitize_filename;
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use url::Url;

#[derive(Debug, Clone)]
pub struct ParsedTorrent {
    pub info_hash: [u8; 20],
    pub info_hash_hex: String,
    pub name: String,
    pub trackers: Vec<String>,
    pub piece_length: u64,
    pub piece_hashes: Vec<[u8; 20]>,
    pub files: Vec<TorrentFileEntry>,
    pub total_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct ParsedMagnet {
    pub info_hash: [u8; 20],
    pub info_hash_hex: String,
    pub name: String,
    pub trackers: Vec<String>,
}

/// Parses a `.torrent` file byte buffer and validates every path against traversal attacks.
pub fn parse_torrent_bytes(data: &[u8]) -> Result<ParsedTorrent, DomainError> {
    let (root, info_slice) = decode_with_info_slice(data)?;
    let root_dict = root
        .as_dict()
        .ok_or_else(|| DomainError::Validation("torrent root is not a dictionary".into()))?;

    let info_bytes = info_slice
        .ok_or_else(|| DomainError::Validation("torrent missing 'info' dictionary".into()))?;
    let mut hasher = Sha1::new();
    hasher.update(info_bytes);
    let info_hash: [u8; 20] = hasher.finalize().into();
    let info_hash_hex = hex::encode(info_hash);

    let info_dict = root_dict
        .get(b"info".as_slice())
        .and_then(BValue::as_dict)
        .ok_or_else(|| DomainError::Validation("torrent 'info' is not a dictionary".into()))?;

    let raw_name = info_dict
        .get(b"name".as_slice())
        .and_then(BValue::as_str)
        .ok_or_else(|| DomainError::Validation("torrent missing 'info.name'".into()))?;
    let safe_name = sanitize_filename(raw_name, "torrent");

    let piece_length_i = info_dict
        .get(b"piece length".as_slice())
        .and_then(BValue::as_int)
        .ok_or_else(|| DomainError::Validation("torrent missing 'piece length'".into()))?;
    if piece_length_i <= 0 {
        return Err(DomainError::Validation(
            "invalid torrent piece length".into(),
        ));
    }
    let piece_length = piece_length_i as u64;

    let pieces_raw = info_dict
        .get(b"pieces".as_slice())
        .and_then(BValue::as_bytes)
        .ok_or_else(|| DomainError::Validation("torrent missing 'pieces'".into()))?;
    if pieces_raw.len() % 20 != 0 || pieces_raw.is_empty() {
        return Err(DomainError::Validation(
            "torrent 'pieces' length must be a non-empty multiple of 20".into(),
        ));
    }
    let piece_hashes: Vec<[u8; 20]> = pieces_raw
        .chunks_exact(20)
        .map(|c| {
            let mut arr = [0u8; 20];
            arr.copy_from_slice(c);
            arr
        })
        .collect();

    let mut trackers = Vec::new();
    if let Some(announce) = root_dict
        .get(b"announce".as_slice())
        .and_then(BValue::as_str)
    {
        if !announce.trim().is_empty() {
            trackers.push(announce.trim().to_string());
        }
    }
    if let Some(announce_list) = root_dict
        .get(b"announce-list".as_slice())
        .and_then(BValue::as_list)
    {
        for tier in announce_list {
            if let Some(urls) = tier.as_list() {
                for u in urls {
                    if let Some(s) = u.as_str() {
                        let s = s.trim();
                        if !s.is_empty() && !trackers.iter().any(|t| t == s) {
                            trackers.push(s.to_string());
                        }
                    }
                }
            }
        }
    }

    let mut files = Vec::new();
    let mut offset = 0_u64;
    if let Some(multi_files) = info_dict.get(b"files".as_slice()).and_then(BValue::as_list) {
        for f in multi_files {
            let fd = f
                .as_dict()
                .ok_or_else(|| DomainError::Validation("invalid file entry in torrent".into()))?;
            let length_i = fd
                .get(b"length".as_slice())
                .and_then(BValue::as_int)
                .ok_or_else(|| {
                    DomainError::Validation("torrent file entry missing length".into())
                })?;
            if length_i < 0 {
                return Err(DomainError::Validation(
                    "negative torrent file length".into(),
                ));
            }
            let length = length_i as u64;
            let path_parts = fd
                .get(b"path".as_slice())
                .and_then(BValue::as_list)
                .ok_or_else(|| DomainError::Validation("torrent file entry missing path".into()))?;
            let rel_path = validate_torrent_file_path(raw_name, path_parts)?;
            files.push(TorrentFileEntry {
                path: rel_path.to_string_lossy().to_string(),
                length,
                offset,
            });
            offset = offset.saturating_add(length);
        }
    } else {
        let length_i = info_dict
            .get(b"length".as_slice())
            .and_then(BValue::as_int)
            .ok_or_else(|| {
                DomainError::Validation("single-file torrent missing 'length'".into())
            })?;
        if length_i <= 0 {
            return Err(DomainError::Validation(
                "invalid torrent file length".into(),
            ));
        }
        let length = length_i as u64;
        files.push(TorrentFileEntry {
            path: safe_name.clone(),
            length,
            offset: 0,
        });
        offset = length;
    }

    Ok(ParsedTorrent {
        info_hash,
        info_hash_hex,
        name: safe_name,
        trackers,
        piece_length,
        piece_hashes,
        files,
        total_bytes: offset,
    })
}

fn validate_torrent_file_path(root_name: &str, parts: &[BValue]) -> Result<PathBuf, DomainError> {
    if parts.is_empty() {
        return Err(DomainError::Security(
            "torrent file entry has empty path".into(),
        ));
    }
    let mut pb = PathBuf::from(sanitize_filename(root_name, "torrent"));
    for part_val in parts {
        let part = part_val
            .as_str()
            .ok_or_else(|| DomainError::Validation("non-UTF-8 torrent path segment".into()))?;
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.contains('/')
            || part.contains('\\')
            || part.contains(':')
        {
            return Err(DomainError::Security(format!(
                "path traversal or illegal segment '{part}' rejected in torrent metadata"
            )));
        }
        pb.push(sanitize_filename(part, "file"));
    }
    Ok(pb)
}

/// Parses a `magnet:?xt=urn:btih:...` URI (40-char hex or 32-char base32 info hash).
pub fn parse_magnet_uri(uri: &str) -> Result<ParsedMagnet, DomainError> {
    let url = Url::parse(uri.trim())
        .map_err(|e| DomainError::Validation(format!("invalid magnet URI: {e}")))?;
    if url.scheme() != "magnet" {
        return Err(DomainError::Validation("URI is not a magnet link".into()));
    }

    let mut hash: Option<[u8; 20]> = None;
    let mut name: Option<String> = None;
    let mut trackers = Vec::new();

    for (k, v) in url.query_pairs() {
        if k == "xt" {
            if let Some(btih) = v.strip_prefix("urn:btih:") {
                if btih.len() == 40 {
                    let bytes = hex::decode(btih).map_err(|e| {
                        DomainError::Validation(format!("invalid hex btih in magnet: {e}"))
                    })?;
                    let mut arr = [0u8; 20];
                    arr.copy_from_slice(&bytes);
                    hash = Some(arr);
                } else if btih.len() == 32 {
                    hash = Some(decode_base32_20(btih)?);
                }
            }
        } else if k == "dn" && !v.trim().is_empty() {
            name = Some(sanitize_filename(&v, "magnet-download"));
        } else if k == "tr" && !v.trim().is_empty() {
            trackers.push(v.trim().to_string());
        }
    }

    let info_hash = hash.ok_or_else(|| {
        DomainError::Validation("magnet URI missing valid urn:btih info hash".into())
    })?;
    let info_hash_hex = hex::encode(info_hash);
    Ok(ParsedMagnet {
        info_hash,
        info_hash_hex: info_hash_hex.clone(),
        name: name.unwrap_or_else(|| format!("torrent-{}", &info_hash_hex[..8])),
        trackers,
    })
}

fn decode_base32_20(s: &str) -> Result<[u8; 20], DomainError> {
    let mut bits = 0_u32;
    let mut val = 0_u32;
    let mut out = Vec::with_capacity(20);
    for ch in s.bytes() {
        let d = match ch {
            b'A'..=b'Z' => (ch - b'A') as u32,
            b'a'..=b'z' => (ch - b'a') as u32,
            b'2'..=b'7' => (ch - b'2' + 26) as u32,
            _ => {
                return Err(DomainError::Validation(
                    "invalid base32 character in magnet btih".into(),
                ))
            }
        };
        val = (val << 5) | d;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((val >> bits) & 0xff) as u8);
        }
    }
    if out.len() != 20 {
        return Err(DomainError::Validation(
            "base32 btih did not decode to 20 bytes".into(),
        ));
    }
    let mut arr = [0u8; 20];
    arr.copy_from_slice(&out);
    Ok(arr)
}

/// Resolves a torrent relative file path strictly inside `output_dir`.
pub fn safe_torrent_output_path(output_dir: &Path, rel: &str) -> Result<PathBuf, DomainError> {
    let mut full = output_dir.to_path_buf();
    for comp in Path::new(rel).components() {
        match comp {
            std::path::Component::Normal(c) => full.push(c),
            _ => {
                return Err(DomainError::Security(format!(
                    "unsafe torrent output component in '{rel}'"
                )))
            }
        }
    }
    Ok(full)
}
