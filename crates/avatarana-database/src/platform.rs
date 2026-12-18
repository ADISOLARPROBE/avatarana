use crate::{db_err, parse_ts, row_to_download, ser_err, Database};
use avatarana_domain::{
    ApiScope, ApiTokenRecord, CrawlJob, CrawlStatus, CrawlUrlRecord, CreateQueueRequest,
    DomainError, Download, DownloadId, MediaAsset, MediaFormat, MediaProtocol, PluginCapability,
    PluginRecord, Queue, QueueItem, SecurityAuditRecord, TorrentFileEntry, TorrentJob,
    TorrentStatus, UpdateQueueRequest,
};
use chrono::{DateTime, Utc};
use sqlx::Row;
use std::str::FromStr;
use uuid::Uuid;

impl Database {
    pub async fn find_downloads_by_url(
        &self,
        source_url: &str,
    ) -> Result<Vec<Download>, DomainError> {
        let rows =
            sqlx::query("SELECT * FROM downloads WHERE source_url = ? ORDER BY created_at DESC")
                .bind(source_url)
                .fetch_all(&self.pool)
                .await
                .map_err(db_err)?;
        rows.into_iter().map(row_to_download).collect()
    }

    pub async fn list_queues(&self) -> Result<Vec<Queue>, DomainError> {
        let rows = sqlx::query("SELECT * FROM queues ORDER BY created_at ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(row_to_queue).collect()
    }

    pub async fn get_queue(&self, id: &str) -> Result<Option<Queue>, DomainError> {
        let row = sqlx::query("SELECT * FROM queues WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.map(row_to_queue).transpose()
    }

    pub async fn create_queue(&self, req: CreateQueueRequest) -> Result<Queue, DomainError> {
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(DomainError::Validation("queue name cannot be empty".into()));
        }
        let id = format!("queue-{}", Uuid::new_v4());
        let now = Utc::now();
        let max_concurrent = req.max_concurrent.unwrap_or(2).clamp(1, 16);
        let ordering_policy = req.ordering_policy.unwrap_or_else(|| "fifo".into());
        let speed_limit_bps = req.speed_limit_bps.unwrap_or(0);

        sqlx::query(
            "INSERT INTO queues (id, name, enabled, max_concurrent, schedule_start, schedule_stop, ordering_policy, speed_limit_bps, created_at)
             VALUES (?, ?, 1, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&name)
        .bind(i64::from(max_concurrent))
        .bind(&req.schedule_start)
        .bind(&req.schedule_stop)
        .bind(&ordering_policy)
        .bind(speed_limit_bps as i64)
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        Ok(Queue {
            id,
            name,
            enabled: true,
            max_concurrent,
            schedule_start: req.schedule_start,
            schedule_stop: req.schedule_stop,
            ordering_policy,
            speed_limit_bps,
            created_at: now,
        })
    }

    pub async fn update_queue(
        &self,
        id: &str,
        patch: UpdateQueueRequest,
    ) -> Result<Queue, DomainError> {
        let mut q = self
            .get_queue(id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("queue '{id}' not found")))?;
        if let Some(name) = patch.name {
            let trimmed = name.trim().to_string();
            if !trimmed.is_empty() {
                q.name = trimmed;
            }
        }
        if let Some(enabled) = patch.enabled {
            q.enabled = enabled;
        }
        if let Some(max_c) = patch.max_concurrent {
            q.max_concurrent = max_c.clamp(1, 16);
        }
        if let Some(start) = patch.schedule_start {
            q.schedule_start = start;
        }
        if let Some(stop) = patch.schedule_stop {
            q.schedule_stop = stop;
        }
        if let Some(policy) = patch.ordering_policy {
            q.ordering_policy = policy;
        }
        if let Some(limit) = patch.speed_limit_bps {
            q.speed_limit_bps = limit;
        }

        sqlx::query(
            "UPDATE queues SET name = ?, enabled = ?, max_concurrent = ?, schedule_start = ?, schedule_stop = ?, ordering_policy = ?, speed_limit_bps = ? WHERE id = ?",
        )
        .bind(&q.name)
        .bind(i64::from(q.enabled))
        .bind(i64::from(q.max_concurrent))
        .bind(&q.schedule_start)
        .bind(&q.schedule_stop)
        .bind(&q.ordering_policy)
        .bind(q.speed_limit_bps as i64)
        .bind(&q.id)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        Ok(q)
    }

    pub async fn delete_queue(&self, id: &str) -> Result<(), DomainError> {
        if id == "queue-main" {
            return Err(DomainError::Validation(
                "cannot delete the default Main Queue".into(),
            ));
        }
        sqlx::query("DELETE FROM queues WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn add_download_to_queue(
        &self,
        queue_id: &str,
        download_id: DownloadId,
    ) -> Result<QueueItem, DomainError> {
        let row = sqlx::query(
            "SELECT COALESCE(MAX(position), 0) + 1 AS next_pos FROM queue_items WHERE queue_id = ?",
        )
        .bind(queue_id)
        .fetch_one(&self.pool)
        .await
        .map_err(db_err)?;
        let pos: i64 = row.try_get("next_pos").map_err(db_err)?;
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();

        sqlx::query(
            "INSERT INTO queue_items (id, queue_id, download_id, position, added_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(queue_id, download_id) DO NOTHING",
        )
        .bind(&id)
        .bind(queue_id)
        .bind(download_id.to_string())
        .bind(pos)
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        Ok(QueueItem {
            id,
            queue_id: queue_id.to_string(),
            download_id,
            position: pos,
            added_at: now,
        })
    }

    pub async fn remove_download_from_queue(
        &self,
        queue_id: &str,
        download_id: DownloadId,
    ) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM queue_items WHERE queue_id = ? AND download_id = ?")
            .bind(queue_id)
            .bind(download_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn list_queue_items(&self, queue_id: &str) -> Result<Vec<QueueItem>, DomainError> {
        let rows = sqlx::query(
            "SELECT * FROM queue_items WHERE queue_id = ? ORDER BY position ASC, added_at ASC",
        )
        .bind(queue_id)
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(row_to_queue_item).collect()
    }

    pub async fn upsert_media_asset(&self, asset: &MediaAsset) -> Result<(), DomainError> {
        let formats_json = serde_json::to_string(&asset.formats).map_err(ser_err)?;
        sqlx::query(
            "INSERT INTO media_assets (id, source_page_url, media_url, title, protocol, mime_type, formats_json, is_drm_protected, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(media_url) DO UPDATE SET
                source_page_url = excluded.source_page_url,
                title = COALESCE(excluded.title, media_assets.title),
                protocol = excluded.protocol,
                mime_type = excluded.mime_type,
                formats_json = excluded.formats_json,
                is_drm_protected = excluded.is_drm_protected",
        )
        .bind(asset.id.to_string())
        .bind(&asset.source_page_url)
        .bind(&asset.media_url)
        .bind(&asset.title)
        .bind(asset.protocol.as_str())
        .bind(&asset.mime_type)
        .bind(formats_json)
        .bind(i64::from(asset.is_drm_protected))
        .bind(asset.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn get_media_asset(&self, id: Uuid) -> Result<Option<MediaAsset>, DomainError> {
        let row = sqlx::query("SELECT * FROM media_assets WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.map(row_to_media_asset).transpose()
    }

    pub async fn list_media_assets(&self) -> Result<Vec<MediaAsset>, DomainError> {
        let rows = sqlx::query("SELECT * FROM media_assets ORDER BY created_at DESC LIMIT 100")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(row_to_media_asset).collect()
    }

    pub async fn clear_media_assets(&self) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM media_assets")
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn insert_crawl_job(&self, job: &CrawlJob) -> Result<(), DomainError> {
        let domains_json = serde_json::to_string(&job.allowed_domains).map_err(ser_err)?;
        let exts_json = serde_json::to_string(&job.extensions).map_err(ser_err)?;
        sqlx::query(
            "INSERT INTO crawl_jobs (id, root_url, allowed_domains_json, max_depth, max_pages, extensions_json, url_pattern, crawl_delay_ms, respect_robots, status, pages_visited, resources_found, error_message, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(job.id.to_string())
        .bind(&job.root_url)
        .bind(domains_json)
        .bind(i64::from(job.max_depth))
        .bind(i64::from(job.max_pages))
        .bind(exts_json)
        .bind(&job.url_pattern)
        .bind(job.crawl_delay_ms as i64)
        .bind(i64::from(job.respect_robots))
        .bind(job.status.as_str())
        .bind(i64::from(job.pages_visited))
        .bind(i64::from(job.resources_found))
        .bind(&job.error_message)
        .bind(job.created_at.to_rfc3339())
        .bind(job.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn update_crawl_job(&self, job: &CrawlJob) -> Result<(), DomainError> {
        sqlx::query(
            "UPDATE crawl_jobs SET status = ?, pages_visited = ?, resources_found = ?, error_message = ?, updated_at = ? WHERE id = ?",
        )
        .bind(job.status.as_str())
        .bind(i64::from(job.pages_visited))
        .bind(i64::from(job.resources_found))
        .bind(&job.error_message)
        .bind(job.updated_at.to_rfc3339())
        .bind(job.id.to_string())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn get_crawl_job(&self, id: Uuid) -> Result<Option<CrawlJob>, DomainError> {
        let row = sqlx::query("SELECT * FROM crawl_jobs WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.map(row_to_crawl_job).transpose()
    }

    pub async fn list_crawl_jobs(&self) -> Result<Vec<CrawlJob>, DomainError> {
        let rows = sqlx::query("SELECT * FROM crawl_jobs ORDER BY created_at DESC LIMIT 50")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(row_to_crawl_job).collect()
    }

    pub async fn delete_crawl_job(&self, id: Uuid) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM crawl_urls WHERE crawl_job_id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        sqlx::query("DELETE FROM crawl_jobs WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn clear_crawl_jobs(&self) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM crawl_urls")
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        sqlx::query("DELETE FROM crawl_jobs")
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn upsert_crawl_url(&self, rec: &CrawlUrlRecord) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO crawl_urls (id, crawl_job_id, normalized_url, raw_url, depth, kind, mime_type, content_length, status, error_message, queued_download_id, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(crawl_job_id, normalized_url) DO UPDATE SET
                status = excluded.status,
                mime_type = COALESCE(excluded.mime_type, crawl_urls.mime_type),
                content_length = COALESCE(excluded.content_length, crawl_urls.content_length),
                error_message = excluded.error_message",
        )
        .bind(rec.id.to_string())
        .bind(rec.crawl_job_id.to_string())
        .bind(&rec.normalized_url)
        .bind(&rec.raw_url)
        .bind(i64::from(rec.depth))
        .bind(&rec.kind)
        .bind(&rec.mime_type)
        .bind(rec.content_length.map(|v| v as i64))
        .bind(&rec.status)
        .bind(&rec.error_message)
        .bind(rec.queued_download_id.map(|d| d.to_string()))
        .bind(rec.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn list_crawl_urls(
        &self,
        crawl_job_id: Uuid,
    ) -> Result<Vec<CrawlUrlRecord>, DomainError> {
        let rows = sqlx::query(
            "SELECT * FROM crawl_urls WHERE crawl_job_id = ? ORDER BY depth ASC, created_at ASC",
        )
        .bind(crawl_job_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.into_iter().map(row_to_crawl_url).collect()
    }

    pub async fn mark_crawl_url_queued(
        &self,
        crawl_url_id: Uuid,
        download_id: DownloadId,
    ) -> Result<(), DomainError> {
        sqlx::query("UPDATE crawl_urls SET queued_download_id = ?, status = 'queued' WHERE id = ?")
            .bind(download_id.to_string())
            .bind(crawl_url_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn upsert_torrent_job(&self, job: &TorrentJob) -> Result<(), DomainError> {
        let trackers_json = serde_json::to_string(&job.trackers).map_err(ser_err)?;
        let files_json = serde_json::to_string(&job.files).map_err(ser_err)?;
        sqlx::query(
            "INSERT INTO torrent_jobs (
                id, info_hash, name, source_uri, output_dir, total_bytes, downloaded_bytes,
                uploaded_bytes, download_speed_bps, upload_speed_bps, download_limit_bps,
                upload_limit_bps, piece_count, pieces_completed, peers_connected, trackers_json,
                files_json, sequential, status, error_message, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(info_hash) DO UPDATE SET
                name = excluded.name,
                total_bytes = excluded.total_bytes,
                downloaded_bytes = excluded.downloaded_bytes,
                uploaded_bytes = excluded.uploaded_bytes,
                download_speed_bps = excluded.download_speed_bps,
                upload_speed_bps = excluded.upload_speed_bps,
                download_limit_bps = excluded.download_limit_bps,
                upload_limit_bps = excluded.upload_limit_bps,
                piece_count = excluded.piece_count,
                pieces_completed = excluded.pieces_completed,
                peers_connected = excluded.peers_connected,
                trackers_json = excluded.trackers_json,
                files_json = excluded.files_json,
                sequential = excluded.sequential,
                status = excluded.status,
                error_message = excluded.error_message,
                updated_at = excluded.updated_at",
        )
        .bind(job.id.to_string())
        .bind(&job.info_hash)
        .bind(&job.name)
        .bind(&job.source_uri)
        .bind(&job.output_dir)
        .bind(job.total_bytes as i64)
        .bind(job.downloaded_bytes as i64)
        .bind(job.uploaded_bytes as i64)
        .bind(job.download_speed_bps as i64)
        .bind(job.upload_speed_bps as i64)
        .bind(job.download_limit_bps as i64)
        .bind(job.upload_limit_bps as i64)
        .bind(i64::from(job.piece_count))
        .bind(i64::from(job.pieces_completed))
        .bind(i64::from(job.peers_connected))
        .bind(trackers_json)
        .bind(files_json)
        .bind(i64::from(job.sequential))
        .bind(job.status.as_str())
        .bind(&job.error_message)
        .bind(job.created_at.to_rfc3339())
        .bind(job.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn get_torrent_job(&self, id: Uuid) -> Result<Option<TorrentJob>, DomainError> {
        let row = sqlx::query("SELECT * FROM torrent_jobs WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.map(row_to_torrent_job).transpose()
    }

    pub async fn list_torrent_jobs(&self) -> Result<Vec<TorrentJob>, DomainError> {
        let rows = sqlx::query("SELECT * FROM torrent_jobs ORDER BY created_at DESC")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(row_to_torrent_job).collect()
    }

    pub async fn delete_torrent_job(&self, id: Uuid) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM torrent_jobs WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn upsert_plugin(&self, plugin: &PluginRecord) -> Result<(), DomainError> {
        let caps_json = serde_json::to_string(&plugin.capabilities).map_err(ser_err)?;
        sqlx::query(
            "INSERT INTO plugins (id, name, version, api_version, description, wasm_path, sha256, capabilities_json, enabled, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(name) DO UPDATE SET
                version = excluded.version,
                api_version = excluded.api_version,
                description = excluded.description,
                wasm_path = excluded.wasm_path,
                sha256 = excluded.sha256,
                capabilities_json = excluded.capabilities_json,
                updated_at = excluded.updated_at",
        )
        .bind(plugin.id.to_string())
        .bind(&plugin.name)
        .bind(&plugin.version)
        .bind(i64::from(plugin.api_version))
        .bind(&plugin.description)
        .bind(&plugin.wasm_path)
        .bind(&plugin.sha256)
        .bind(caps_json)
        .bind(i64::from(plugin.enabled))
        .bind(plugin.created_at.to_rfc3339())
        .bind(plugin.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn get_plugin(&self, id: Uuid) -> Result<Option<PluginRecord>, DomainError> {
        let row = sqlx::query("SELECT * FROM plugins WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.map(row_to_plugin).transpose()
    }

    pub async fn list_plugins(&self) -> Result<Vec<PluginRecord>, DomainError> {
        let rows = sqlx::query("SELECT * FROM plugins ORDER BY name ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(row_to_plugin).collect()
    }

    pub async fn set_plugin_enabled(
        &self,
        id: Uuid,
        enabled: bool,
    ) -> Result<PluginRecord, DomainError> {
        sqlx::query("UPDATE plugins SET enabled = ?, updated_at = ? WHERE id = ?")
            .bind(i64::from(enabled))
            .bind(Utc::now().to_rfc3339())
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        self.get_plugin(id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("plugin {id} not found")))
    }

    pub async fn delete_plugin(&self, id: Uuid) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM plugins WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn insert_api_token(
        &self,
        rec: &ApiTokenRecord,
        token_hash: &str,
    ) -> Result<(), DomainError> {
        let scopes_json = serde_json::to_string(&rec.scopes).map_err(ser_err)?;
        sqlx::query(
            "INSERT INTO api_tokens (id, name, token_prefix, token_hash, scopes_json, revoked, expires_at, last_used_at, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(rec.id.to_string())
        .bind(&rec.name)
        .bind(&rec.token_prefix)
        .bind(token_hash)
        .bind(scopes_json)
        .bind(i64::from(rec.revoked))
        .bind(rec.expires_at.map(|t| t.to_rfc3339()))
        .bind(rec.last_used_at.map(|t| t.to_rfc3339()))
        .bind(rec.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn find_api_token_by_hash(
        &self,
        token_hash: &str,
    ) -> Result<Option<(ApiTokenRecord, String)>, DomainError> {
        let row = sqlx::query("SELECT * FROM api_tokens WHERE token_hash = ?")
            .bind(token_hash)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        match row {
            Some(r) => {
                let stored_hash: String = r.try_get("token_hash").map_err(db_err)?;
                Ok(Some((row_to_api_token(r)?, stored_hash)))
            }
            None => Ok(None),
        }
    }

    pub async fn list_api_tokens(&self) -> Result<Vec<ApiTokenRecord>, DomainError> {
        let rows = sqlx::query("SELECT * FROM api_tokens ORDER BY created_at DESC")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.into_iter().map(row_to_api_token).collect()
    }

    pub async fn revoke_api_token(&self, id: Uuid) -> Result<(), DomainError> {
        sqlx::query("UPDATE api_tokens SET revoked = 1 WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn touch_api_token(&self, id: Uuid) -> Result<(), DomainError> {
        sqlx::query("UPDATE api_tokens SET last_used_at = ? WHERE id = ?")
            .bind(Utc::now().to_rfc3339())
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    pub async fn record_audit(
        &self,
        actor: &str,
        action: &str,
        resource: &str,
        outcome: &str,
        details: Option<&str>,
    ) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO security_audit_logs (id, actor, action, resource, outcome, details, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(actor)
        .bind(action)
        .bind(resource)
        .bind(outcome)
        .bind(details)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    pub async fn list_audit_logs(
        &self,
        limit: i64,
    ) -> Result<Vec<SecurityAuditRecord>, DomainError> {
        let rows =
            sqlx::query("SELECT * FROM security_audit_logs ORDER BY created_at DESC LIMIT ?")
                .bind(limit.clamp(1, 500))
                .fetch_all(&self.pool)
                .await
                .map_err(db_err)?;
        rows.into_iter().map(row_to_audit).collect()
    }
}

fn row_to_queue(row: sqlx::sqlite::SqliteRow) -> Result<Queue, DomainError> {
    let enabled: i64 = row.try_get("enabled").map_err(db_err)?;
    let max_c: i64 = row.try_get("max_concurrent").map_err(db_err)?;
    let speed: i64 = row.try_get("speed_limit_bps").unwrap_or(0);
    let created: String = row.try_get("created_at").map_err(db_err)?;
    Ok(Queue {
        id: row.try_get("id").map_err(db_err)?,
        name: row.try_get("name").map_err(db_err)?,
        enabled: enabled != 0,
        max_concurrent: u32::try_from(max_c).unwrap_or(2),
        schedule_start: row.try_get("schedule_start").ok().flatten(),
        schedule_stop: row.try_get("schedule_stop").ok().flatten(),
        ordering_policy: row
            .try_get("ordering_policy")
            .unwrap_or_else(|_| "fifo".into()),
        speed_limit_bps: u64::try_from(speed).unwrap_or(0),
        created_at: parse_ts(&created)?,
    })
}

fn row_to_queue_item(row: sqlx::sqlite::SqliteRow) -> Result<QueueItem, DomainError> {
    let dl_id_raw: String = row.try_get("download_id").map_err(db_err)?;
    let added: String = row.try_get("added_at").map_err(db_err)?;
    Ok(QueueItem {
        id: row.try_get("id").map_err(db_err)?,
        queue_id: row.try_get("queue_id").map_err(db_err)?,
        download_id: DownloadId::from_str(&dl_id_raw)
            .map_err(|e| DomainError::Database(e.to_string()))?,
        position: row.try_get("position").map_err(db_err)?,
        added_at: parse_ts(&added)?,
    })
}

fn row_to_media_asset(row: sqlx::sqlite::SqliteRow) -> Result<MediaAsset, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let proto_raw: String = row.try_get("protocol").map_err(db_err)?;
    let formats_raw: String = row.try_get("formats_json").map_err(db_err)?;
    let formats: Vec<MediaFormat> = serde_json::from_str(&formats_raw).unwrap_or_default();
    let drm: i64 = row.try_get("is_drm_protected").map_err(db_err)?;
    let created: String = row.try_get("created_at").map_err(db_err)?;
    Ok(MediaAsset {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        source_page_url: row.try_get("source_page_url").map_err(db_err)?,
        media_url: row.try_get("media_url").map_err(db_err)?,
        title: row.try_get("title").map_err(db_err)?,
        protocol: MediaProtocol::parse(&proto_raw)?,
        mime_type: row.try_get("mime_type").map_err(db_err)?,
        formats,
        is_drm_protected: drm != 0,
        created_at: parse_ts(&created)?,
    })
}

fn row_to_crawl_job(row: sqlx::sqlite::SqliteRow) -> Result<CrawlJob, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let doms_raw: String = row.try_get("allowed_domains_json").map_err(db_err)?;
    let exts_raw: String = row.try_get("extensions_json").map_err(db_err)?;
    let status_raw: String = row.try_get("status").map_err(db_err)?;
    let created: String = row.try_get("created_at").map_err(db_err)?;
    let updated: String = row.try_get("updated_at").map_err(db_err)?;
    let robots: i64 = row.try_get("respect_robots").map_err(db_err)?;
    Ok(CrawlJob {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        root_url: row.try_get("root_url").map_err(db_err)?,
        allowed_domains: serde_json::from_str(&doms_raw).unwrap_or_default(),
        max_depth: u32::try_from(row.try_get::<i64, _>("max_depth").map_err(db_err)?).unwrap_or(2),
        max_pages: u32::try_from(row.try_get::<i64, _>("max_pages").map_err(db_err)?).unwrap_or(50),
        extensions: serde_json::from_str(&exts_raw).unwrap_or_default(),
        url_pattern: row.try_get("url_pattern").map_err(db_err)?,
        crawl_delay_ms: u64::try_from(row.try_get::<i64, _>("crawl_delay_ms").map_err(db_err)?)
            .unwrap_or(250),
        respect_robots: robots != 0,
        status: CrawlStatus::parse(&status_raw)?,
        pages_visited: u32::try_from(row.try_get::<i64, _>("pages_visited").map_err(db_err)?)
            .unwrap_or(0),
        resources_found: u32::try_from(row.try_get::<i64, _>("resources_found").map_err(db_err)?)
            .unwrap_or(0),
        error_message: row.try_get("error_message").map_err(db_err)?,
        created_at: parse_ts(&created)?,
        updated_at: parse_ts(&updated)?,
    })
}

fn row_to_crawl_url(row: sqlx::sqlite::SqliteRow) -> Result<CrawlUrlRecord, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let job_raw: String = row.try_get("crawl_job_id").map_err(db_err)?;
    let q_dl_raw: Option<String> = row.try_get("queued_download_id").map_err(db_err)?;
    let cl_raw: Option<i64> = row.try_get("content_length").map_err(db_err)?;
    let created: String = row.try_get("created_at").map_err(db_err)?;
    Ok(CrawlUrlRecord {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        crawl_job_id: Uuid::parse_str(&job_raw)
            .map_err(|e| DomainError::Database(e.to_string()))?,
        normalized_url: row.try_get("normalized_url").map_err(db_err)?,
        raw_url: row.try_get("raw_url").map_err(db_err)?,
        depth: u32::try_from(row.try_get::<i64, _>("depth").map_err(db_err)?).unwrap_or(0),
        kind: row.try_get("kind").map_err(db_err)?,
        mime_type: row.try_get("mime_type").map_err(db_err)?,
        content_length: cl_raw.and_then(|v| u64::try_from(v).ok()),
        status: row.try_get("status").map_err(db_err)?,
        error_message: row.try_get("error_message").map_err(db_err)?,
        queued_download_id: q_dl_raw
            .as_deref()
            .map(DownloadId::from_str)
            .transpose()
            .map_err(|e| DomainError::Database(e.to_string()))?,
        created_at: parse_ts(&created)?,
    })
}

fn row_to_torrent_job(row: sqlx::sqlite::SqliteRow) -> Result<TorrentJob, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let trackers_raw: String = row.try_get("trackers_json").map_err(db_err)?;
    let files_raw: String = row.try_get("files_json").map_err(db_err)?;
    let trackers: Vec<String> = serde_json::from_str(&trackers_raw).unwrap_or_default();
    let files: Vec<TorrentFileEntry> = serde_json::from_str(&files_raw).unwrap_or_default();
    let seq: i64 = row.try_get("sequential").map_err(db_err)?;
    let status_raw: String = row.try_get("status").map_err(db_err)?;
    let created: String = row.try_get("created_at").map_err(db_err)?;
    let updated: String = row.try_get("updated_at").map_err(db_err)?;
    Ok(TorrentJob {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        info_hash: row.try_get("info_hash").map_err(db_err)?,
        name: row.try_get("name").map_err(db_err)?,
        source_uri: row.try_get("source_uri").map_err(db_err)?,
        output_dir: row.try_get("output_dir").map_err(db_err)?,
        total_bytes: u64::try_from(row.try_get::<i64, _>("total_bytes").map_err(db_err)?)
            .unwrap_or(0),
        downloaded_bytes: u64::try_from(row.try_get::<i64, _>("downloaded_bytes").map_err(db_err)?)
            .unwrap_or(0),
        uploaded_bytes: u64::try_from(row.try_get::<i64, _>("uploaded_bytes").map_err(db_err)?)
            .unwrap_or(0),
        download_speed_bps: u64::try_from(
            row.try_get::<i64, _>("download_speed_bps")
                .map_err(db_err)?,
        )
        .unwrap_or(0),
        upload_speed_bps: u64::try_from(row.try_get::<i64, _>("upload_speed_bps").map_err(db_err)?)
            .unwrap_or(0),
        download_limit_bps: u64::try_from(
            row.try_get::<i64, _>("download_limit_bps")
                .map_err(db_err)?,
        )
        .unwrap_or(0),
        upload_limit_bps: u64::try_from(row.try_get::<i64, _>("upload_limit_bps").map_err(db_err)?)
            .unwrap_or(0),
        piece_count: u32::try_from(row.try_get::<i64, _>("piece_count").map_err(db_err)?)
            .unwrap_or(0),
        pieces_completed: u32::try_from(row.try_get::<i64, _>("pieces_completed").map_err(db_err)?)
            .unwrap_or(0),
        peers_connected: u32::try_from(row.try_get::<i64, _>("peers_connected").map_err(db_err)?)
            .unwrap_or(0),
        trackers,
        files,
        sequential: seq != 0,
        status: TorrentStatus::parse(&status_raw)?,
        error_message: row.try_get("error_message").map_err(db_err)?,
        created_at: parse_ts(&created)?,
        updated_at: parse_ts(&updated)?,
    })
}

fn row_to_plugin(row: sqlx::sqlite::SqliteRow) -> Result<PluginRecord, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let caps_raw: String = row.try_get("capabilities_json").map_err(db_err)?;
    let capabilities: Vec<PluginCapability> = serde_json::from_str(&caps_raw).unwrap_or_default();
    let enabled: i64 = row.try_get("enabled").map_err(db_err)?;
    let created: String = row.try_get("created_at").map_err(db_err)?;
    let updated: String = row.try_get("updated_at").map_err(db_err)?;
    Ok(PluginRecord {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        name: row.try_get("name").map_err(db_err)?,
        version: row.try_get("version").map_err(db_err)?,
        api_version: u32::try_from(row.try_get::<i64, _>("api_version").map_err(db_err)?)
            .unwrap_or(1),
        description: row.try_get("description").map_err(db_err)?,
        wasm_path: row.try_get("wasm_path").map_err(db_err)?,
        sha256: row.try_get("sha256").map_err(db_err)?,
        capabilities,
        enabled: enabled != 0,
        created_at: parse_ts(&created)?,
        updated_at: parse_ts(&updated)?,
    })
}

fn row_to_api_token(row: sqlx::sqlite::SqliteRow) -> Result<ApiTokenRecord, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let scopes_raw: String = row.try_get("scopes_json").map_err(db_err)?;
    let scopes: Vec<ApiScope> = serde_json::from_str(&scopes_raw).unwrap_or_default();
    let revoked: i64 = row.try_get("revoked").map_err(db_err)?;
    let expires_raw: Option<String> = row.try_get("expires_at").map_err(db_err)?;
    let last_raw: Option<String> = row.try_get("last_used_at").map_err(db_err)?;
    let created: String = row.try_get("created_at").map_err(db_err)?;
    let opt_ts = |r: Option<String>| -> Result<Option<DateTime<Utc>>, DomainError> {
        r.as_deref().map(parse_ts).transpose()
    };
    Ok(ApiTokenRecord {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        name: row.try_get("name").map_err(db_err)?,
        token_prefix: row.try_get("token_prefix").map_err(db_err)?,
        scopes,
        revoked: revoked != 0,
        expires_at: opt_ts(expires_raw)?,
        last_used_at: opt_ts(last_raw)?,
        created_at: parse_ts(&created)?,
    })
}

fn row_to_audit(row: sqlx::sqlite::SqliteRow) -> Result<SecurityAuditRecord, DomainError> {
    let id_raw: String = row.try_get("id").map_err(db_err)?;
    let created: String = row.try_get("created_at").map_err(db_err)?;
    Ok(SecurityAuditRecord {
        id: Uuid::parse_str(&id_raw).map_err(|e| DomainError::Database(e.to_string()))?,
        actor: row.try_get("actor").map_err(db_err)?,
        action: row.try_get("action").map_err(db_err)?,
        resource: row.try_get("resource").map_err(db_err)?,
        outcome: row.try_get("outcome").map_err(db_err)?,
        details: row.try_get("details").map_err(db_err)?,
        created_at: parse_ts(&created)?,
    })
}
