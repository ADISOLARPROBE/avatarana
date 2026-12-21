mod platform;

use avatarana_domain::{
    AppSettings, Category, ConflictPolicy, CreateCategoryRequest, DomainError, Download,
    DownloadChecksum, DownloadEventRecord, DownloadFilter, DownloadId, DownloadSegment,
    DownloadStatus, SegmentStatus, UpdateSettingsRequest,
};
use chrono::{DateTime, Utc};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    /// Opens (or creates) a local SQLite database file, configures WAL + FKs, runs migrations,
    /// and seeds default categories/queue/settings.
    pub async fn connect(db_path: &Path, default_output_dir: &Path) -> Result<Self, DomainError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                DomainError::Database(format!(
                    "failed to create database directory '{}': {e}",
                    parent.display()
                ))
            })?;
        }

        let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path.display()))
            .map_err(|e| DomainError::Database(format!("invalid sqlite path: {e}")))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(opts)
            .await
            .map_err(|e| DomainError::Database(format!("sqlite connect failed: {e}")))?;

        let db = Self { pool };
        db.init(default_output_dir).await?;
        Ok(db)
    }

    /// Creates an isolated in-memory SQLite database for tests.
    pub async fn connect_in_memory(default_output_dir: &Path) -> Result<Self, DomainError> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| DomainError::Database(format!("invalid memory sqlite url: {e}")))?
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .map_err(|e| DomainError::Database(format!("sqlite memory connect failed: {e}")))?;

        let db = Self { pool };
        db.init(default_output_dir).await?;
        Ok(db)
    }

    async fn init(&self, default_output_dir: &Path) -> Result<(), DomainError> {
        sqlx::migrate!("../../migrations")
            .run(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("migration failed: {e}")))?;

        self.seed_defaults(default_output_dir).await?;
        Ok(())
    }

    async fn seed_defaults(&self, default_output_dir: &Path) -> Result<(), DomainError> {
        let now = Utc::now().to_rfc3339();
        let base_dir = default_output_dir.to_string_lossy().to_string();

        let defaults: &[(&str, &str, &str, &[&str])] = &[
            (
                "cat-documents",
                "Documents",
                "documents",
                &[
                    "pdf", "doc", "docx", "txt", "md", "csv", "xlsx", "pptx", "epub",
                ],
            ),
            (
                "cat-archives",
                "Archives",
                "archives",
                &["zip", "7z", "rar", "tar", "gz", "xz", "bz2", "zst", "iso"],
            ),
            (
                "cat-videos",
                "Videos",
                "videos",
                &["mp4", "mkv", "webm", "mov", "avi", "flv", "m4v"],
            ),
            (
                "cat-music",
                "Music",
                "music",
                &["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus"],
            ),
            (
                "cat-programs",
                "Programs",
                "programs",
                &["exe", "msi", "msix", "appimage", "deb", "rpm", "dmg", "pkg"],
            ),
            (
                "cat-images",
                "Images",
                "images",
                &["png", "jpg", "jpeg", "webp", "svg", "gif", "bmp", "ico"],
            ),
            ("cat-other", "Other", "other", &[]),
        ];

        for (id, name, slug, exts) in defaults {
            let dir = default_output_dir.join(name).to_string_lossy().to_string();
            let exts_json = serde_json::to_string(exts).unwrap_or_else(|_| "[]".into());
            sqlx::query(
                "INSERT OR IGNORE INTO categories (id, name, slug, default_dir, extensions_json, is_system, created_at)
                 VALUES (?, ?, ?, ?, ?, 1, ?)",
            )
            .bind(id)
            .bind(name)
            .bind(slug)
            .bind(dir)
            .bind(exts_json)
            .bind(&now)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        }

        // Seed default queue.
        sqlx::query(
            "INSERT OR IGNORE INTO queues (id, name, enabled, max_concurrent, created_at)
             VALUES ('queue-main', 'Main Queue', 1, 3, ?)",
        )
        .bind(&now)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        // Seed initial settings if missing.
        let existing_settings = sqlx::query("SELECT key FROM settings WHERE key = 'app'")
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        if existing_settings.is_none() {
            let initial = AppSettings {
                default_output_dir: base_dir,
                ..AppSettings::default()
            };
            let json = serde_json::to_string(&initial).map_err(ser_err)?;
            sqlx::query("INSERT INTO settings (key, value_json, updated_at) VALUES ('app', ?, ?)")
                .bind(json)
                .bind(&now)
                .execute(&self.pool)
                .await
                .map_err(db_err)?;
        }

        Ok(())
    }

    pub async fn get_settings(&self) -> Result<AppSettings, DomainError> {
        let row = sqlx::query("SELECT value_json FROM settings WHERE key = 'app'")
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        match row {
            Some(r) => {
                let raw: String = r.try_get("value_json").map_err(db_err)?;
                serde_json::from_str(&raw).map_err(ser_err)
            }
            None => Ok(AppSettings::default()),
        }
    }

    pub async fn update_settings(
        &self,
        patch: UpdateSettingsRequest,
    ) -> Result<AppSettings, DomainError> {
        let mut current = self.get_settings().await?;
        let old_output_dir = current.default_output_dir.clone();
        let mut dir_changed_to: Option<String> = None;
        if let Some(dir) = patch.default_output_dir {
            if dir != old_output_dir && !dir.trim().is_empty() {
                dir_changed_to = Some(dir.clone());
            }
            current.default_output_dir = dir;
        }
        if let Some(v) = patch.max_concurrent_downloads {
            current.max_concurrent_downloads = v.clamp(1, 16);
        }
        if let Some(v) = patch.default_segments {
            current.default_segments = v.clamp(1, 32);
        }
        if let Some(v) = patch.min_segment_size_bytes {
            current.min_segment_size_bytes = v.max(64 * 1024);
        }
        if let Some(v) = patch.max_speed_bps {
            current.max_speed_bps = v;
        }
        if let Some(v) = patch.conflict_policy {
            current.conflict_policy = v;
        }
        if let Some(v) = patch.auto_resume_on_startup {
            current.auto_resume_on_startup = v;
        }
        if let Some(v) = patch.max_retries {
            current.max_retries = v.min(20);
        }
        if let Some(v) = patch.auto_optimize_speed {
            current.auto_optimize_speed = v;
        }
        if let Some(v) = patch.max_global_connections {
            current.max_global_connections = v.clamp(4, 128);
        }
        if let Some(v) = patch.disk_buffer_bytes {
            current.disk_buffer_bytes = v.clamp(64 * 1024, 4 * 1024 * 1024);
        }
        if let Some(v) = patch.performance_profile {
            current.performance_profile = v;
        }
        if let Some(v) = patch.show_mini_window {
            current.show_mini_window = v;
        }
        macro_rules! set_opt {
            ($field:ident) => {
                if let Some(v) = patch.$field {
                    current.$field = v;
                }
            };
        }
        set_opt!(start_minimized);
        set_opt!(close_to_tray);
        set_opt!(theme_accent);
        set_opt!(portable_mode);
        set_opt!(remember_window_position);
        set_opt!(confirm_exit_when_active);
        set_opt!(snail_mode_enabled);
        set_opt!(snail_mode_speed_bps);
        if let Some(v) = patch.retry_interval_secs {
            current.retry_interval_secs = v.clamp(1, 300);
        }
        if let Some(v) = patch.connect_timeout_secs {
            current.connect_timeout_secs = v.clamp(3, 120);
        }
        if let Some(v) = patch.read_timeout_secs {
            current.read_timeout_secs = v.clamp(5, 600);
        }
        set_opt!(custom_user_agent);
        if let Some(v) = patch.per_server_max_connections {
            current.per_server_max_connections = v.clamp(1, 32);
        }
        set_opt!(prefer_ipv4);
        set_opt!(temp_download_dir);
        set_opt!(preallocate_files);
        set_opt!(preserve_server_timestamps);
        set_opt!(auto_cleanup_incomplete);
        set_opt!(custom_naming_template);
        set_opt!(disk_space_warning_mb);
        set_opt!(auto_organize_by_category);
        set_opt!(browser_bridge_enabled);
        set_opt!(auto_intercept_downloads);
        set_opt!(intercept_extensions);
        set_opt!(intercept_min_size_kb);
        set_opt!(domain_allowlist);
        set_opt!(domain_blocklist);
        set_opt!(modifier_key_bypass);
        set_opt!(browser_native_fallback);
        set_opt!(proxy_mode);
        set_opt!(proxy_url);
        set_opt!(network_interface);
        set_opt!(dns_server);
        set_opt!(post_queue_action);
        set_opt!(auto_extract_archives);
        set_opt!(delete_archive_after_extract);
        set_opt!(auto_verify_checksum);
        set_opt!(post_download_script);
        set_opt!(antivirus_command);
        set_opt!(night_mode_enabled);
        set_opt!(night_mode_start);
        set_opt!(night_mode_stop);
        set_opt!(night_mode_speed_bps);
        set_opt!(night_mode_days);
        set_opt!(auto_resume_scheduled_queues);
        set_opt!(torrent_upload_limit_bps);
        set_opt!(torrent_seed_ratio_limit);
        set_opt!(torrent_seed_time_mins);
        if let Some(v) = patch.torrent_max_peers {
            current.torrent_max_peers = v.clamp(1, 500);
        }
        set_opt!(torrent_sequential_default);
        set_opt!(notify_on_start);
        set_opt!(notify_on_complete);
        set_opt!(notify_on_failure);
        set_opt!(notify_on_queue_complete);
        set_opt!(notify_on_url_expiry);
        set_opt!(notify_on_disk_low);
        set_opt!(silent_mode);
        set_opt!(auto_cleanup_history_days);
        set_opt!(log_level);
        set_opt!(language);
        set_opt!(file_handlers);
        set_opt!(instagram_default_dir);
        set_opt!(instagram_preferred_quality);
        set_opt!(instagram_auto_subfolder);

        let json = serde_json::to_string(&current).map_err(ser_err)?;
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "INSERT INTO settings (key, value_json, updated_at) VALUES ('app', ?, ?)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        )
        .bind(json)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        // Update category subdirectories that still live under the previous default folder.
        if let Some(new_base_str) = dir_changed_to {
            if !old_output_dir.trim().is_empty() {
                let old_base = Path::new(&old_output_dir);
                let new_base = Path::new(&new_base_str);
                let _ = std::fs::create_dir_all(new_base);
                if let Ok(cats) = self.list_categories().await {
                    for cat in cats {
                        let cat_path = Path::new(&cat.default_dir);
                        if let Ok(rel) = cat_path.strip_prefix(old_base) {
                            let updated_dir = if rel.as_os_str().is_empty() {
                                new_base.to_path_buf()
                            } else {
                                new_base.join(rel)
                            };
                            let _ = std::fs::create_dir_all(&updated_dir);
                            let updated_str = updated_dir.to_string_lossy().to_string();
                            let _ = sqlx::query(
                                "UPDATE categories SET default_dir = ? WHERE id = ?",
                            )
                            .bind(&updated_str)
                            .bind(&cat.id)
                            .execute(&self.pool)
                            .await;
                        }
                    }
                }
            }
        }
        Ok(current)
    }

    pub async fn list_categories(&self) -> Result<Vec<Category>, DomainError> {
        let rows = sqlx::query(
            "SELECT id, name, slug, default_dir, extensions_json, is_system, created_at
             FROM categories ORDER BY is_system DESC, name ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;

        rows.into_iter().map(row_to_category).collect()
    }

    pub async fn get_category(&self, id_or_slug: &str) -> Result<Option<Category>, DomainError> {
        let row = sqlx::query(
            "SELECT id, name, slug, default_dir, extensions_json, is_system, created_at
             FROM categories WHERE id = ? OR slug = ?",
        )
        .bind(id_or_slug)
        .bind(id_or_slug)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_err)?;
        row.map(row_to_category).transpose()
    }

    pub async fn update_category_dir(
        &self,
        id: &str,
        default_dir: &str,
    ) -> Result<Category, DomainError> {
        let updated = sqlx::query("UPDATE categories SET default_dir = ? WHERE id = ?")
            .bind(default_dir)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        if updated.rows_affected() == 0 {
            return Err(DomainError::NotFound(format!("category '{id}' not found")));
        }
        self.get_category(id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("category '{id}' not found")))
    }

    pub async fn check_db_integrity(&self) -> Result<String, DomainError> {
        let row = sqlx::query("PRAGMA integrity_check")
            .fetch_one(&self.pool)
            .await
            .map_err(db_err)?;
        let status: String = row.try_get(0).map_err(db_err)?;
        Ok(status)
    }

    pub async fn vacuum_db(&self) -> Result<(), DomainError> {
        sqlx::query("VACUUM")
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn cleanup_old_history(&self, older_than_days: u32) -> Result<u64, DomainError> {
        let cutoff = (Utc::now() - chrono::Duration::days(i64::from(older_than_days))).to_rfc3339();
        let res = sqlx::query(
            "DELETE FROM downloads
             WHERE status IN ('completed', 'failed', 'cancelled')
             AND updated_at < ?",
        )
        .bind(cutoff)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(res.rows_affected())
    }

    pub async fn create_category(
        &self,
        req: CreateCategoryRequest,
        fallback_base_dir: &Path,
    ) -> Result<Category, DomainError> {
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(DomainError::Validation(
                "category name cannot be empty".into(),
            ));
        }
        let slug: String = name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        if slug.is_empty() {
            return Err(DomainError::Validation(
                "category name must include alphanumeric characters".into(),
            ));
        }

        let id = format!("cat-{}", Uuid::new_v4());
        let default_dir = req
            .default_dir
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| fallback_base_dir.join(&name).to_string_lossy().to_string());
        let exts: Vec<String> = req
            .extensions
            .into_iter()
            .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .collect();
        let exts_json = serde_json::to_string(&exts).map_err(ser_err)?;
        let now = Utc::now();

        sqlx::query(
            "INSERT INTO categories (id, name, slug, default_dir, extensions_json, is_system, created_at)
             VALUES (?, ?, ?, ?, ?, 0, ?)",
        )
        .bind(&id)
        .bind(&name)
        .bind(&slug)
        .bind(&default_dir)
        .bind(&exts_json)
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        Ok(Category {
            id,
            name,
            slug,
            default_dir,
            extensions: exts,
            is_system: false,
            created_at: now,
        })
    }

    pub async fn insert_download(
        &self,
        download: &Download,
        expected_sha256: Option<&str>,
    ) -> Result<(), DomainError> {
        let headers_json = serde_json::to_string(&download.custom_headers).map_err(ser_err)?;
        let mirrors_json = serde_json::to_string(&download.mirror_urls).map_err(ser_err)?;
        sqlx::query(
            "INSERT INTO downloads (
                id, source_url, final_url, file_name, output_dir, output_path, temp_path,
                category_id, total_bytes, downloaded_bytes, status, mime_type, etag,
                last_modified, accept_ranges, conflict_policy, requested_segments,
                custom_headers_json, mirror_urls_json, retry_count, error_code, error_message,
                created_at, updated_at, completed_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(download.id.to_string())
        .bind(&download.source_url)
        .bind(&download.final_url)
        .bind(&download.file_name)
        .bind(&download.output_dir)
        .bind(&download.output_path)
        .bind(&download.temp_path)
        .bind(&download.category_id)
        .bind(download.total_bytes.map(|v| v as i64))
        .bind(download.downloaded_bytes as i64)
        .bind(download.status.as_str())
        .bind(&download.mime_type)
        .bind(&download.etag)
        .bind(&download.last_modified)
        .bind(i64::from(download.accept_ranges))
        .bind(download.conflict_policy.as_str())
        .bind(i64::from(download.requested_segments))
        .bind(headers_json)
        .bind(mirrors_json)
        .bind(i64::from(download.retry_count))
        .bind(&download.error_code)
        .bind(&download.error_message)
        .bind(download.created_at.to_rfc3339())
        .bind(download.updated_at.to_rfc3339())
        .bind(download.completed_at.map(|t| t.to_rfc3339()))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        if let Some(expected) = expected_sha256 {
            let trimmed = expected.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                let checksum = DownloadChecksum {
                    id: Uuid::new_v4(),
                    download_id: download.id,
                    algorithm: "sha256".into(),
                    expected_value: Some(trimmed),
                    actual_value: None,
                    verified: false,
                    verified_at: None,
                };
                self.upsert_checksum(&checksum).await?;
            }
        }

        Ok(())
    }

    pub async fn update_download(&self, download: &Download) -> Result<(), DomainError> {
        let headers_json = serde_json::to_string(&download.custom_headers).map_err(ser_err)?;
        let mirrors_json = serde_json::to_string(&download.mirror_urls).map_err(ser_err)?;
        sqlx::query(
            "UPDATE downloads SET
                final_url = ?, file_name = ?, output_dir = ?, output_path = ?, temp_path = ?,
                category_id = ?, total_bytes = ?, downloaded_bytes = ?, status = ?,
                mime_type = ?, etag = ?, last_modified = ?, accept_ranges = ?,
                conflict_policy = ?, requested_segments = ?, custom_headers_json = ?,
                mirror_urls_json = ?, retry_count = ?, error_code = ?, error_message = ?,
                updated_at = ?, completed_at = ?
             WHERE id = ?",
        )
        .bind(&download.final_url)
        .bind(&download.file_name)
        .bind(&download.output_dir)
        .bind(&download.output_path)
        .bind(&download.temp_path)
        .bind(&download.category_id)
        .bind(download.total_bytes.map(|v| v as i64))
        .bind(download.downloaded_bytes as i64)
        .bind(download.status.as_str())
        .bind(&download.mime_type)
        .bind(&download.etag)
        .bind(&download.last_modified)
        .bind(i64::from(download.accept_ranges))
        .bind(download.conflict_policy.as_str())
        .bind(i64::from(download.requested_segments))
        .bind(headers_json)
        .bind(mirrors_json)
        .bind(i64::from(download.retry_count))
        .bind(&download.error_code)
        .bind(&download.error_message)
        .bind(download.updated_at.to_rfc3339())
        .bind(download.completed_at.map(|t| t.to_rfc3339()))
        .bind(download.id.to_string())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn update_download_progress(
        &self,
        id: &DownloadId,
        downloaded_bytes: u64,
    ) -> Result<(), DomainError> {
        sqlx::query("UPDATE downloads SET downloaded_bytes = ?, updated_at = ? WHERE id = ?")
            .bind(downloaded_bytes as i64)
            .bind(Utc::now().to_rfc3339())
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn get_download(&self, id: &DownloadId) -> Result<Option<Download>, DomainError> {
        let row = sqlx::query("SELECT * FROM downloads WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.map(row_to_download).transpose()
    }

    pub async fn list_downloads(
        &self,
        filter: &DownloadFilter,
    ) -> Result<Vec<Download>, DomainError> {
        let mut rows = sqlx::query("SELECT * FROM downloads ORDER BY created_at DESC")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(row_to_download)
            .collect::<Result<Vec<_>, _>>()?;

        if let Some(status) = filter.status {
            rows.retain(|d| d.status == status);
        }
        if let Some(ref cat) = filter.category_id {
            rows.retain(|d| d.category_id.as_deref() == Some(cat.as_str()));
        }
        if let Some(ref q) = filter.search {
            let needle = q.trim().to_ascii_lowercase();
            if !needle.is_empty() {
                rows.retain(|d| {
                    d.file_name
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&needle)
                        || d.source_url.to_ascii_lowercase().contains(&needle)
                });
            }
        }
        Ok(rows)
    }

    pub async fn delete_download(&self, id: &DownloadId) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM downloads WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn replace_segments(
        &self,
        download_id: &DownloadId,
        segments: &[DownloadSegment],
    ) -> Result<(), DomainError> {
        let mut tx = self.pool.begin().await.map_err(db_err)?;
        sqlx::query("DELETE FROM download_segments WHERE download_id = ?")
            .bind(download_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;

        for seg in segments {
            sqlx::query(
                "INSERT INTO download_segments (
                    id, download_id, segment_index, start_byte, end_byte, downloaded_bytes, status, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(seg.id.to_string())
            .bind(seg.download_id.to_string())
            .bind(i64::from(seg.segment_index))
            .bind(seg.start_byte as i64)
            .bind(seg.end_byte.map_or(-1_i64, |v| v as i64))
            .bind(seg.downloaded_bytes as i64)
            .bind(seg.status.as_str())
            .bind(seg.updated_at.to_rfc3339())
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)?;
        Ok(())
    }

    pub async fn update_segment_progress(
        &self,
        segment_id: &Uuid,
        downloaded_bytes: u64,
        status: SegmentStatus,
    ) -> Result<(), DomainError> {
        sqlx::query(
            "UPDATE download_segments SET downloaded_bytes = ?, status = ?, updated_at = ? WHERE id = ?",
        )
        .bind(downloaded_bytes as i64)
        .bind(status.as_str())
        .bind(Utc::now().to_rfc3339())
        .bind(segment_id.to_string())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn list_segments(
        &self,
        download_id: &DownloadId,
    ) -> Result<Vec<DownloadSegment>, DomainError> {
        let rows = sqlx::query(
            "SELECT * FROM download_segments WHERE download_id = ? ORDER BY segment_index ASC",
        )
        .bind(download_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(row_to_segment).collect()
    }

    pub async fn upsert_checksum(&self, checksum: &DownloadChecksum) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO download_checksums (
                id, download_id, algorithm, expected_value, actual_value, verified, verified_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(download_id) DO UPDATE SET
                algorithm = excluded.algorithm,
                expected_value = COALESCE(excluded.expected_value, download_checksums.expected_value),
                actual_value = excluded.actual_value,
                verified = excluded.verified,
                verified_at = excluded.verified_at",
        )
        .bind(checksum.id.to_string())
        .bind(checksum.download_id.to_string())
        .bind(&checksum.algorithm)
        .bind(&checksum.expected_value)
        .bind(&checksum.actual_value)
        .bind(i64::from(checksum.verified))
        .bind(checksum.verified_at.map(|t| t.to_rfc3339()))
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn get_checksum(
        &self,
        download_id: &DownloadId,
    ) -> Result<Option<DownloadChecksum>, DomainError> {
        let row = sqlx::query("SELECT * FROM download_checksums WHERE download_id = ?")
            .bind(download_id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.map(row_to_checksum).transpose()
    }

    pub async fn record_event(
        &self,
        download_id: Option<DownloadId>,
        event_type: &str,
        message: &str,
        details_json: Option<&str>,
    ) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO download_events (id, download_id, event_type, message, details_json, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(download_id.map(|d| d.to_string()))
        .bind(event_type)
        .bind(message)
        .bind(details_json)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn list_events_for_download(
        &self,
        download_id: &DownloadId,
        limit: i64,
    ) -> Result<Vec<DownloadEventRecord>, DomainError> {
        let rows = sqlx::query(
            "SELECT * FROM download_events WHERE download_id = ? ORDER BY created_at DESC LIMIT ?",
        )
        .bind(download_id.to_string())
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(row_to_event).collect()
    }

    pub async fn list_recent_events(
        &self,
        limit: i64,
    ) -> Result<Vec<DownloadEventRecord>, DomainError> {
        let rows = sqlx::query("SELECT * FROM download_events ORDER BY created_at DESC LIMIT ?")
            .bind(limit)
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(row_to_event).collect()
    }
}

fn db_err(err: sqlx::Error) -> DomainError {
    DomainError::Database(err.to_string())
}

fn ser_err(err: serde_json::Error) -> DomainError {
    DomainError::Internal(format!("serialization error: {err}"))
}

fn parse_ts(raw: &str) -> Result<DateTime<Utc>, DomainError> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| DomainError::Database(format!("invalid timestamp '{raw}': {e}")))
}

fn row_to_category(row: sqlx::sqlite::SqliteRow) -> Result<Category, DomainError> {
    let exts_raw: String = row.try_get("extensions_json").map_err(db_err)?;
    let extensions: Vec<String> = serde_json::from_str(&exts_raw).unwrap_or_default();
    let is_sys: i64 = row.try_get("is_system").map_err(db_err)?;
    let created_raw: String = row.try_get("created_at").map_err(db_err)?;
    Ok(Category {
        id: row.try_get("id").map_err(db_err)?,
        name: row.try_get("name").map_err(db_err)?,
        slug: row.try_get("slug").map_err(db_err)?,
        default_dir: row.try_get("default_dir").map_err(db_err)?,
        extensions,
        is_system: is_sys != 0,
        created_at: parse_ts(&created_raw)?,
    })
}

fn row_to_download(row: sqlx::sqlite::SqliteRow) -> Result<Download, DomainError> {
    let id_str: String = row.try_get("id").map_err(db_err)?;
    let id = DownloadId::from_str(&id_str)
        .map_err(|e| DomainError::Database(format!("invalid download uuid '{id_str}': {e}")))?;
    let status_raw: String = row.try_get("status").map_err(db_err)?;
    let policy_raw: String = row.try_get("conflict_policy").map_err(db_err)?;
    let headers_raw: String = row.try_get("custom_headers_json").map_err(db_err)?;
    let custom_headers: Vec<(String, String)> =
        serde_json::from_str(&headers_raw).unwrap_or_default();
    let mirrors_raw: String = row
        .try_get("mirror_urls_json")
        .unwrap_or_else(|_| "[]".to_string());
    let mirror_urls: Vec<String> = serde_json::from_str(&mirrors_raw).unwrap_or_default();
    let total_raw: Option<i64> = row.try_get("total_bytes").map_err(db_err)?;
    let downloaded_raw: i64 = row.try_get("downloaded_bytes").map_err(db_err)?;
    let accept_raw: i64 = row.try_get("accept_ranges").map_err(db_err)?;
    let req_segs: i64 = row.try_get("requested_segments").map_err(db_err)?;
    let retries: i64 = row.try_get("retry_count").map_err(db_err)?;
    let created_raw: String = row.try_get("created_at").map_err(db_err)?;
    let updated_raw: String = row.try_get("updated_at").map_err(db_err)?;
    let completed_raw: Option<String> = row.try_get("completed_at").map_err(db_err)?;

    Ok(Download {
        id,
        source_url: row.try_get("source_url").map_err(db_err)?,
        final_url: row.try_get("final_url").map_err(db_err)?,
        file_name: row.try_get("file_name").map_err(db_err)?,
        output_dir: row.try_get("output_dir").map_err(db_err)?,
        output_path: row.try_get("output_path").map_err(db_err)?,
        temp_path: row.try_get("temp_path").map_err(db_err)?,
        category_id: row.try_get("category_id").map_err(db_err)?,
        total_bytes: total_raw.and_then(|v| u64::try_from(v).ok()),
        downloaded_bytes: u64::try_from(downloaded_raw).unwrap_or(0),
        speed_bps: 0,
        average_speed_bps: 0,
        peak_speed_bps: 0,
        disk_write_bps: 0,
        probe_latency_ms: None,
        eta_seconds: None,
        status: DownloadStatus::parse(&status_raw)?,
        mime_type: row.try_get("mime_type").map_err(db_err)?,
        etag: row.try_get("etag").map_err(db_err)?,
        last_modified: row.try_get("last_modified").map_err(db_err)?,
        accept_ranges: accept_raw != 0,
        conflict_policy: ConflictPolicy::parse(&policy_raw)?,
        requested_segments: u32::try_from(req_segs).unwrap_or(16),
        active_segments: 0,
        mirror_urls,
        custom_headers,
        retry_count: u32::try_from(retries).unwrap_or(0),
        error_code: row.try_get("error_code").map_err(db_err)?,
        error_message: row.try_get("error_message").map_err(db_err)?,
        created_at: parse_ts(&created_raw)?,
        updated_at: parse_ts(&updated_raw)?,
        completed_at: completed_raw.as_deref().map(parse_ts).transpose()?,
    })
}

fn row_to_segment(row: sqlx::sqlite::SqliteRow) -> Result<DownloadSegment, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let dl_raw: String = row.try_get("download_id").map_err(db_err)?;
    let idx: i64 = row.try_get("segment_index").map_err(db_err)?;
    let start: i64 = row.try_get("start_byte").map_err(db_err)?;
    let end: i64 = row.try_get("end_byte").map_err(db_err)?;
    let downloaded: i64 = row.try_get("downloaded_bytes").map_err(db_err)?;
    let status_raw: String = row.try_get("status").map_err(db_err)?;
    let updated_raw: String = row.try_get("updated_at").map_err(db_err)?;

    Ok(DownloadSegment {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        download_id: DownloadId::from_str(&dl_raw)
            .map_err(|e| DomainError::Database(e.to_string()))?,
        segment_index: u32::try_from(idx).unwrap_or(0),
        start_byte: u64::try_from(start).unwrap_or(0),
        end_byte: if end < 0 {
            None
        } else {
            u64::try_from(end).ok()
        },
        downloaded_bytes: u64::try_from(downloaded).unwrap_or(0),
        status: SegmentStatus::parse(&status_raw)?,
        updated_at: parse_ts(&updated_raw)?,
    })
}

fn row_to_checksum(row: sqlx::sqlite::SqliteRow) -> Result<DownloadChecksum, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let dl_raw: String = row.try_get("download_id").map_err(db_err)?;
    let verified: i64 = row.try_get("verified").map_err(db_err)?;
    let verified_raw: Option<String> = row.try_get("verified_at").map_err(db_err)?;
    Ok(DownloadChecksum {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        download_id: DownloadId::from_str(&dl_raw)
            .map_err(|e| DomainError::Database(e.to_string()))?,
        algorithm: row.try_get("algorithm").map_err(db_err)?,
        expected_value: row.try_get("expected_value").map_err(db_err)?,
        actual_value: row.try_get("actual_value").map_err(db_err)?,
        verified: verified != 0,
        verified_at: verified_raw.as_deref().map(parse_ts).transpose()?,
    })
}

fn row_to_event(row: sqlx::sqlite::SqliteRow) -> Result<DownloadEventRecord, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let dl_raw: Option<String> = row.try_get("download_id").map_err(db_err)?;
    let created_raw: String = row.try_get("created_at").map_err(db_err)?;
    Ok(DownloadEventRecord {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        download_id: dl_raw
            .as_deref()
            .map(DownloadId::from_str)
            .transpose()
            .map_err(|e| DomainError::Database(e.to_string()))?,
        event_type: row.try_get("event_type").map_err(db_err)?,
        message: row.try_get("message").map_err(db_err)?,
        details_json: row.try_get("details_json").map_err(db_err)?,
        created_at: parse_ts(&created_raw)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[tokio::test]
    async fn seeds_categories_and_persists_downloads_with_segments() {
        let db = Database::connect_in_memory(&PathBuf::from("C:/Downloads"))
            .await
            .unwrap();
        let cats = db.list_categories().await.unwrap();
        assert!(cats.len() >= 6);

        let now = Utc::now();
        let id = DownloadId::new();
        let dl = Download {
            id,
            source_url: "https://example.com/archive.zip".into(),
            final_url: None,
            file_name: Some("archive.zip".into()),
            output_dir: "C:/Downloads".into(),
            output_path: None,
            temp_path: None,
            category_id: Some("cat-archives".into()),
            total_bytes: Some(2048),
            downloaded_bytes: 0,
            speed_bps: 0,
            average_speed_bps: 0,
            peak_speed_bps: 0,
            disk_write_bps: 0,
            probe_latency_ms: None,
            eta_seconds: None,
            status: DownloadStatus::Queued,
            mime_type: None,
            etag: None,
            last_modified: None,
            accept_ranges: true,
            conflict_policy: ConflictPolicy::Rename,
            requested_segments: 2,
            active_segments: 0,
            mirror_urls: vec![],
            custom_headers: vec![],
            retry_count: 0,
            error_code: None,
            error_message: None,
            created_at: now,
            updated_at: now,
            completed_at: None,
        };

        db.insert_download(&dl, Some("abcd")).await.unwrap();
        let segs = vec![
            DownloadSegment {
                id: Uuid::new_v4(),
                download_id: id,
                segment_index: 0,
                start_byte: 0,
                end_byte: Some(1023),
                downloaded_bytes: 0,
                status: SegmentStatus::Pending,
                updated_at: now,
            },
            DownloadSegment {
                id: Uuid::new_v4(),
                download_id: id,
                segment_index: 1,
                start_byte: 1024,
                end_byte: Some(2047),
                downloaded_bytes: 0,
                status: SegmentStatus::Pending,
                updated_at: now,
            },
        ];
        db.replace_segments(&id, &segs).await.unwrap();

        let fetched = db.get_download(&id).await.unwrap().unwrap();
        assert_eq!(fetched.file_name.as_deref(), Some("archive.zip"));
        assert_eq!(db.list_segments(&id).await.unwrap().len(), 2);
        assert!(db.get_checksum(&id).await.unwrap().is_some());

        db.delete_download(&id).await.unwrap();
        assert!(db.get_download(&id).await.unwrap().is_none());
        assert!(db.list_segments(&id).await.unwrap().is_empty());
    }
}
