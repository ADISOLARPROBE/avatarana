use avatarana_domain::{ConflictPolicy, DomainError, DownloadId};
use avatarana_security::ensure_path_within_dir;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
#[cfg(any(target_os = "windows", unix))]
use std::io::Read;
#[cfg(not(any(target_os = "windows", unix)))]
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedPath {
    WriteTo(PathBuf),
    SkipExisting(PathBuf),
}

#[derive(Debug, Clone)]
pub struct FinalizedFile {
    pub output_path: PathBuf,
    pub size_bytes: u64,
    pub sha256: String,
    pub skipped: bool,
}

/// Builds the temporary `.avatarana.part` path inside `output_dir`.
pub fn temp_part_path(
    output_dir: &Path,
    safe_filename: &str,
    id: &DownloadId,
) -> Result<PathBuf, DomainError> {
    let short_id = &id.to_string()[..8];
    let part_name = format!(".{safe_filename}.{short_id}.avatarana.part");
    ensure_path_within_dir(output_dir, &part_name)
}

/// Resolves output file path conflicts according to the configured `ConflictPolicy`.
pub fn resolve_conflict(
    output_dir: &Path,
    safe_filename: &str,
    policy: ConflictPolicy,
) -> Result<ResolvedPath, DomainError> {
    let candidate = ensure_path_within_dir(output_dir, safe_filename)?;
    if !candidate.exists() {
        return Ok(ResolvedPath::WriteTo(candidate));
    }

    match policy {
        ConflictPolicy::Overwrite => Ok(ResolvedPath::WriteTo(candidate)),
        ConflictPolicy::Skip => Ok(ResolvedPath::SkipExisting(candidate)),
        ConflictPolicy::Fail => Err(DomainError::FileConflict(candidate.display().to_string())),
        ConflictPolicy::Rename => {
            let (stem, ext) = split_stem_ext(safe_filename);
            for idx in 1..=9999 {
                let alt_name = if ext.is_empty() {
                    format!("{stem} ({idx})")
                } else {
                    format!("{stem} ({idx}).{ext}")
                };
                let alt_path = ensure_path_within_dir(output_dir, &alt_name)?;
                if !alt_path.exists() {
                    return Ok(ResolvedPath::WriteTo(alt_path));
                }
            }
            Err(DomainError::FileConflict(
                "exhausted unique filename suffixes".into(),
            ))
        }
    }
}

fn split_stem_ext(filename: &str) -> (&str, &str) {
    match filename.rfind('.') {
        Some(idx) if idx > 0 => (&filename[..idx], &filename[idx + 1..]),
        _ => (filename, ""),
    }
}

/// Ensures parent directories exist and creates/opens the `.avatarana.part` file.
/// Preallocates to `total_bytes` when newly created or smaller than expected.
pub fn prepare_temp_file(temp_path: &Path, total_bytes: Option<u64>) -> Result<(), DomainError> {
    if let Some(parent) = temp_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            DomainError::Storage(format!(
                "failed to create directory '{}': {e}",
                parent.display()
            ))
        })?;
    }

    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(temp_path)
        .map_err(|e| {
            DomainError::Storage(format!(
                "failed to open temp file '{}': {e}",
                temp_path.display()
            ))
        })?;

    if let Some(expected) = total_bytes {
        let current_len = file
            .metadata()
            .map_err(|e| classify_storage_io_error("stat temp file", e))?
            .len();
        if current_len != expected {
            file.set_len(expected).map_err(|e| {
                classify_storage_io_error(&format!("preallocate {expected} bytes"), e)
            })?;
        }
    }

    Ok(())
}

/// Opens an existing temp file for lock-free positional writing at arbitrary disjoint offsets.
pub fn open_temp_writer(temp_path: &Path) -> Result<File, DomainError> {
    OpenOptions::new().write(true).open(temp_path).map_err(|e| {
        classify_storage_io_error(&format!("open temp writer '{}'", temp_path.display()), e)
    })
}

/// Writes `data` at exact `offset` within `file` using OS positional write primitives where supported
/// (`FileExt::seek_write` on Windows, `FileExt::write_all_at` on Unix).
pub fn write_all_positional(file: &File, offset: u64, mut data: &[u8]) -> Result<(), DomainError> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::FileExt;
        let mut cursor = offset;
        while !data.is_empty() {
            let written = file.seek_write(data, cursor).map_err(|e| {
                classify_storage_io_error(&format!("positional write at {cursor}"), e)
            })?;
            if written == 0 {
                return Err(DomainError::Storage(format!(
                    "positional write at {cursor} returned 0 bytes"
                )));
            }
            data = &data[written..];
            cursor = cursor.saturating_add(written as u64);
        }
        Ok(())
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.write_all_at(data, offset)
            .map_err(|e| classify_storage_io_error(&format!("positional write at {offset}"), e))
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        let mut handle = file;
        handle
            .seek(SeekFrom::Start(offset))
            .and_then(|_| handle.write_all(data))
            .map_err(|e| classify_storage_io_error(&format!("seek write at {offset}"), e))
    }
}

/// Writes `data` at exact `offset` within `file`.
pub fn write_at_offset(file: &mut File, offset: u64, data: &[u8]) -> Result<(), DomainError> {
    write_all_positional(file, offset, data)
}

fn classify_storage_io_error(context: &str, err: std::io::Error) -> DomainError {
    if matches!(err.raw_os_error(), Some(112 | 39 | 28 | 122))
        || err.to_string().to_lowercase().contains("no space")
    {
        return DomainError::Storage(format!(
            "disk full during {context}: free up storage space and resume ({err})"
        ));
    }
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        return DomainError::Storage(format!(
            "permission denied during {context}: check destination folder permissions ({err})"
        ));
    }
    DomainError::Storage(format!("{context} failed: {err}"))
}

/// Computes lowercase hex SHA-256 checksum via high-throughput streaming 1 MiB reads.
pub fn compute_sha256(path: &Path) -> Result<String, DomainError> {
    let mut file = File::open(path).map_err(|e| {
        classify_storage_io_error(&format!("open '{}' for hashing", path.display()), e)
    })?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| classify_storage_io_error("read while verifying checksum", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Verifies size + optional SHA-256 and atomically renames `temp_path` to the resolved destination.
pub fn finalize_download(
    temp_path: &Path,
    output_dir: &Path,
    safe_filename: &str,
    expected_size: Option<u64>,
    expected_sha256: Option<&str>,
    policy: ConflictPolicy,
) -> Result<FinalizedFile, DomainError> {
    let meta = fs::metadata(temp_path).map_err(|e| {
        DomainError::Storage(format!(
            "cannot inspect temp file '{}': {e}",
            temp_path.display()
        ))
    })?;
    let actual_size = meta.len();

    if let Some(expected) = expected_size {
        if actual_size != expected {
            return Err(DomainError::VerificationFailed(format!(
                "expected {expected} bytes, got {actual_size} bytes"
            )));
        }
    }

    let sha256 = compute_sha256(temp_path)?;
    if let Some(expected_hash) = expected_sha256 {
        let normalized = expected_hash.trim().to_ascii_lowercase();
        if !normalized.is_empty() && sha256 != normalized {
            return Err(DomainError::VerificationFailed(format!(
                "SHA-256 mismatch: expected {normalized}, got {sha256}"
            )));
        }
    }

    match resolve_conflict(output_dir, safe_filename, policy)? {
        ResolvedPath::SkipExisting(existing) => {
            let _ = fs::remove_file(temp_path);
            let existing_size = fs::metadata(&existing).map(|m| m.len()).unwrap_or(0);
            let existing_hash = compute_sha256(&existing).unwrap_or(sha256);
            Ok(FinalizedFile {
                output_path: existing,
                size_bytes: existing_size,
                sha256: existing_hash,
                skipped: true,
            })
        }
        ResolvedPath::WriteTo(dest) => {
            if policy == ConflictPolicy::Overwrite && dest.exists() {
                fs::remove_file(&dest).map_err(|e| {
                    DomainError::Storage(format!(
                        "failed to remove existing file '{}' for overwrite: {e}",
                        dest.display()
                    ))
                })?;
            }
            fs::rename(temp_path, &dest).map_err(|e| {
                DomainError::Storage(format!(
                    "failed to finalize '{}' -> '{}': {e}",
                    temp_path.display(),
                    dest.display()
                ))
            })?;
            Ok(FinalizedFile {
                output_path: dest,
                size_bytes: actual_size,
                sha256,
                skipped: false,
            })
        }
    }
}

/// Safely removes a temporary or output file if it exists.
pub fn remove_file_if_exists(path: &Path) -> Result<(), DomainError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(DomainError::Storage(format!(
            "failed to remove '{}': {e}",
            path.display()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn resolves_conflicts_across_policies() {
        let dir = tempdir().unwrap();
        let existing = dir.path().join("report.pdf");
        fs::write(&existing, b"old").unwrap();

        assert_eq!(
            resolve_conflict(dir.path(), "report.pdf", ConflictPolicy::Rename).unwrap(),
            ResolvedPath::WriteTo(dir.path().join("report (1).pdf"))
        );
        assert_eq!(
            resolve_conflict(dir.path(), "report.pdf", ConflictPolicy::Overwrite).unwrap(),
            ResolvedPath::WriteTo(existing.clone())
        );
        assert_eq!(
            resolve_conflict(dir.path(), "report.pdf", ConflictPolicy::Skip).unwrap(),
            ResolvedPath::SkipExisting(existing.clone())
        );
        assert!(resolve_conflict(dir.path(), "report.pdf", ConflictPolicy::Fail).is_err());
    }

    #[test]
    fn writes_disjoint_offsets_and_verifies_sha256() {
        let dir = tempdir().unwrap();
        let id = DownloadId::new();
        let temp = temp_part_path(dir.path(), "data.bin", &id).unwrap();
        prepare_temp_file(&temp, Some(10)).unwrap();

        let mut w1 = open_temp_writer(&temp).unwrap();
        let mut w2 = open_temp_writer(&temp).unwrap();
        write_at_offset(&mut w1, 0, b"hello").unwrap();
        write_at_offset(&mut w2, 5, b"world").unwrap();
        w1.sync_data().unwrap();
        w2.sync_data().unwrap();
        drop(w1);
        drop(w2);

        let expected_hash = {
            let mut h = Sha256::new();
            h.update(b"helloworld");
            hex::encode(h.finalize())
        };

        let finalized = finalize_download(
            &temp,
            dir.path(),
            "data.bin",
            Some(10),
            Some(&expected_hash),
            ConflictPolicy::Rename,
        )
        .unwrap();

        assert_eq!(finalized.size_bytes, 10);
        assert_eq!(finalized.sha256, expected_hash);
        assert_eq!(fs::read(&finalized.output_path).unwrap(), b"helloworld");
        assert!(!temp.exists());
    }
}
