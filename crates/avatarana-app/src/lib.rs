pub mod batch;
pub mod huggingface;
pub mod media_runner;
pub mod zippeek;

use avatarana_browser::{
    parse_add_download_payload, parse_detect_media_payload, parse_download_media_payload,
    parse_get_download_status_payload, NativeRequest, NativeResponse,
};
use avatarana_crawler::{run_crawl, CrawlPolicy};
use avatarana_database::Database;
use avatarana_domain::{
    AddDownloadRequest, AddTorrentRequest, ApiTokenRecord, AppSettings, ApplicationStatus,
    Category, ConflictPolicy, CrawlDetail, CrawlJob, CreateApiTokenRequest, CreateCategoryRequest,
    CreateQueueRequest, CreatedApiToken, DomainError, Download, DownloadDetail, DownloadEvent,
    DownloadEventRecord, DownloadFilter, DownloadId, DownloadMediaRequest, DownloadStatus,
    InstallPluginRequest, MediaAsset, MediaProtocol, PluginHookResult, PluginRecord,
    ProbeMediaRequest, Queue, QueueDetail, SecurityAuditRecord, StartCrawlRequest, TorrentJob,
    UpdateQueueRequest, UpdateSettingsRequest, UpdateTorrentLimitsRequest,
};
use avatarana_engine::DownloadEngine;
use avatarana_http::HttpClient;
use avatarana_media::{ensure_no_drm, ExternalMediaAdapter, FfmpegAdapter, YtDlpAdapter};
pub use avatarana_media::{is_instagram_media_url, resolve_tool_binary};
use avatarana_plugin::{install_plugin, run_plugin_hook};
use avatarana_remote::create_api_token;
use avatarana_security::{sanitize_filename, validate_output_dir};
use avatarana_streaming::{
    download_stream_asset, download_stream_asset_with_progress, probe_media,
};
use avatarana_torrent::TorrentEngine;
use directories::{ProjectDirs, UserDirs};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use uuid::Uuid;

const MAX_EPHEMERAL_MEDIA_PROBES: usize = 32;

#[derive(Clone)]
pub struct AvataranaPaths {
    pub db_path: PathBuf,
    pub default_download_dir: PathBuf,
}

impl AvataranaPaths {
    #[must_use]
    pub fn system_default(custom_db: Option<PathBuf>) -> Self {
        let proj = ProjectDirs::from("org", "avatarana", "Avatarana");
        let data_dir = proj
            .as_ref()
            .map(|p| p.data_local_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".avatarana"));

        let env_db = std::env::var_os("AVATARANA_DB")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let db_path = custom_db
            .or(env_db)
            .unwrap_or_else(|| data_dir.join("avatarana.db"));

        let default_download_dir = UserDirs::new()
            .and_then(|u| u.download_dir().map(Path::to_path_buf))
            .map(|d| d.join("Avatarana"))
            .unwrap_or_else(|| PathBuf::from("Downloads").join("Avatarana"));

        Self {
            db_path,
            default_download_dir,
        }
    }
}

/// Shared application service facade used identically by the CLI, Desktop UI, Native Host, and Remote API.
#[derive(Clone)]
pub struct AvataranaApp {
    db: Database,
    engine: DownloadEngine,
    http: HttpClient,
    torrent: TorrentEngine,
    events_tx: broadcast::Sender<DownloadEvent>,
    default_download_dir: PathBuf,
    /// Ephemeral in-memory media stream probes (never persisted to SQLite history).
    ephemeral_media: Arc<RwLock<VecDeque<MediaAsset>>>,
}

impl AvataranaApp {
    pub async fn open(paths: AvataranaPaths) -> Result<Self, DomainError> {
        Self::open_with_options(paths, true).await
    }

    /// Opens an application instance without pausing/recovering active downloads owned by another running process.
    pub async fn open_without_recovery(paths: AvataranaPaths) -> Result<Self, DomainError> {
        Self::open_with_options(paths, false).await
    }

    async fn open_with_options(
        paths: AvataranaPaths,
        recover_active: bool,
    ) -> Result<Self, DomainError> {
        let db = Database::connect(&paths.db_path, &paths.default_download_dir).await?;
        // Purge any legacy persisted media grabber history so media probes remain strictly ephemeral.
        let _ = db.clear_media_assets().await;
        let engine = DownloadEngine::new(db.clone()).await?;
        let http = HttpClient::new()?;
        let events_tx = engine.event_sender();
        let torrent = TorrentEngine::new(db.clone(), events_tx.clone());
        let app = Self {
            db,
            engine,
            http,
            torrent,
            events_tx,
            default_download_dir: paths.default_download_dir,
            ephemeral_media: Arc::new(RwLock::new(VecDeque::new())),
        };
        if recover_active {
            app.engine.recover_on_startup().await?;
        }
        app.engine.spawn_queue_scheduler();
        Ok(app)
    }

    pub async fn open_in_memory(default_download_dir: PathBuf) -> Result<Self, DomainError> {
        let db = Database::connect_in_memory(&default_download_dir).await?;
        let engine = DownloadEngine::new(db.clone()).await?;
        let http = HttpClient::new()?;
        let events_tx = engine.event_sender();
        let torrent = TorrentEngine::new(db.clone(), events_tx.clone());
        let app = Self {
            db,
            engine,
            http,
            torrent,
            events_tx,
            default_download_dir,
            ephemeral_media: Arc::new(RwLock::new(VecDeque::new())),
        };
        app.engine.recover_on_startup().await?;
        Ok(app)
    }

    #[must_use]
    pub fn subscribe_events(&self) -> broadcast::Receiver<DownloadEvent> {
        self.engine.subscribe()
    }

    // --- Downloads ---

    pub async fn add_download(&self, req: AddDownloadRequest) -> Result<Download, DomainError> {
        self.engine.add_download(req).await
    }

    pub async fn find_duplicates(&self, url: &str) -> Result<Vec<Download>, DomainError> {
        self.engine.find_duplicates(url).await
    }

    pub async fn pause_download(&self, id: DownloadId) -> Result<Download, DomainError> {
        self.engine.pause_download(id).await
    }

    pub async fn resume_download(&self, id: DownloadId) -> Result<Download, DomainError> {
        self.engine.resume_download(id).await
    }

    pub async fn cancel_download(&self, id: DownloadId) -> Result<Download, DomainError> {
        self.engine.cancel_download(id).await
    }

    pub async fn retry_download(&self, id: DownloadId) -> Result<Download, DomainError> {
        self.engine.retry_download(id).await
    }

    pub async fn remove_download(
        &self,
        id: DownloadId,
        delete_file: bool,
    ) -> Result<(), DomainError> {
        self.engine.remove_download(id, delete_file).await
    }

    pub async fn pause_all(&self) -> Result<Vec<Download>, DomainError> {
        self.engine.pause_all().await
    }

    pub async fn resume_all(&self) -> Result<Vec<Download>, DomainError> {
        self.engine.resume_all().await
    }

    pub async fn get_download(&self, id: DownloadId) -> Result<DownloadDetail, DomainError> {
        self.engine.get_download_detail(id).await
    }

    pub async fn list_downloads(
        &self,
        filter: DownloadFilter,
    ) -> Result<Vec<Download>, DomainError> {
        self.engine.list_downloads(&filter).await
    }

    pub async fn export_downloads_json(&self) -> Result<String, DomainError> {
        let list = self.list_downloads(DownloadFilter::default()).await?;
        serde_json::to_string_pretty(&list)
            .map_err(|e| DomainError::Internal(format!("export failed: {e}")))
    }

    pub async fn import_urls(&self, urls: Vec<String>) -> Result<Vec<Download>, DomainError> {
        let mut added = Vec::new();
        for raw in urls {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let dl = self
                .add_download(AddDownloadRequest {
                    url: trimmed.to_string(),
                    start_immediately: Some(true),
                    ..Default::default()
                })
                .await?;
            added.push(dl);
        }
        Ok(added)
    }

    // --- Categories & Settings ---

    pub async fn list_categories(&self) -> Result<Vec<Category>, DomainError> {
        self.db.list_categories().await
    }

    pub async fn create_category(
        &self,
        mut req: CreateCategoryRequest,
    ) -> Result<Category, DomainError> {
        if let Some(ref dir) = req.default_dir {
            if !dir.trim().is_empty() {
                let validated = validate_output_dir(dir)?;
                req.default_dir = Some(validated.to_string_lossy().to_string());
            }
        }
        self.db
            .create_category(req, &self.default_download_dir)
            .await
    }

    pub async fn get_settings(&self) -> Result<AppSettings, DomainError> {
        self.db.get_settings().await
    }

    pub async fn update_settings(
        &self,
        mut req: UpdateSettingsRequest,
    ) -> Result<AppSettings, DomainError> {
        if let Some(ref dir) = req.default_output_dir {
            let validated = validate_output_dir(dir)?;
            std::fs::create_dir_all(&validated).map_err(|e| {
                DomainError::Storage(format!(
                    "failed creating download folder '{}': {e}",
                    validated.display()
                ))
            })?;
            req.default_output_dir = Some(validated.to_string_lossy().to_string());
        }
        self.engine.apply_settings_update(req).await
    }

    pub async fn update_category_dir(
        &self,
        category_id: &str,
        default_dir: &str,
    ) -> Result<Category, DomainError> {
        let validated = validate_output_dir(default_dir)?;
        std::fs::create_dir_all(&validated).map_err(|e| {
            DomainError::Storage(format!(
                "failed creating category folder '{}': {e}",
                validated.display()
            ))
        })?;
        self.db
            .update_category_dir(category_id, &validated.to_string_lossy())
            .await
    }

    pub async fn check_db_integrity(&self) -> Result<String, DomainError> {
        self.db.check_db_integrity().await
    }

    pub async fn vacuum_db(&self) -> Result<(), DomainError> {
        self.db.vacuum_db().await
    }

    pub async fn cleanup_old_history(&self, older_than_days: u32) -> Result<u64, DomainError> {
        self.db.cleanup_old_history(older_than_days).await
    }

    pub async fn export_settings_json(&self) -> Result<String, DomainError> {
        let s = self.db.get_settings().await?;
        serde_json::to_string_pretty(&s)
            .map_err(|e| DomainError::Internal(format!("settings export failed: {e}")))
    }

    pub async fn import_settings_json(&self, raw_json: &str) -> Result<AppSettings, DomainError> {
        let patch: UpdateSettingsRequest = serde_json::from_str(raw_json)
            .map_err(|e| DomainError::Validation(format!("invalid settings JSON: {e}")))?;
        self.update_settings(patch).await
    }

    pub async fn get_application_status(&self) -> Result<ApplicationStatus, DomainError> {
        self.engine.get_application_status().await
    }

    pub async fn list_recent_events(
        &self,
        limit: i64,
    ) -> Result<Vec<DownloadEventRecord>, DomainError> {
        self.db.list_recent_events(limit.clamp(1, 500)).await
    }

    // --- Queues & Scheduler ---

    pub async fn list_queues(&self) -> Result<Vec<Queue>, DomainError> {
        self.db.list_queues().await
    }

    pub async fn get_queue_detail(&self, queue_id: &str) -> Result<QueueDetail, DomainError> {
        let queue = self
            .db
            .get_queue(queue_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("queue '{queue_id}' not found")))?;
        let items = self.db.list_queue_items(queue_id).await?;
        Ok(QueueDetail { queue, items })
    }

    pub async fn create_queue(&self, req: CreateQueueRequest) -> Result<Queue, DomainError> {
        self.db.create_queue(req).await
    }

    pub async fn update_queue(
        &self,
        queue_id: &str,
        req: UpdateQueueRequest,
    ) -> Result<Queue, DomainError> {
        self.db.update_queue(queue_id, req).await
    }

    pub async fn delete_queue(&self, queue_id: &str) -> Result<(), DomainError> {
        self.db.delete_queue(queue_id).await
    }

    pub async fn start_queue(&self, queue_id: &str) -> Result<(), DomainError> {
        self.engine.start_queue(queue_id).await
    }

    pub async fn stop_queue(&self, queue_id: &str) -> Result<(), DomainError> {
        self.engine.stop_queue(queue_id).await
    }

    // --- Media Grabber & Streaming ---

    async fn cache_ephemeral_media(&self, asset: &MediaAsset) {
        let mut guard = self.ephemeral_media.write().await;
        guard.retain(|existing| existing.id != asset.id && existing.media_url != asset.media_url);
        guard.push_front(asset.clone());
        while guard.len() > MAX_EPHEMERAL_MEDIA_PROBES {
            guard.pop_back();
        }
    }

    async fn find_ephemeral_media(&self, id: Uuid) -> Option<MediaAsset> {
        let guard = self.ephemeral_media.read().await;
        guard.iter().find(|a| a.id == id).cloned()
    }

    pub async fn probe_media(&self, req: ProbeMediaRequest) -> Result<MediaAsset, DomainError> {
        if avatarana_media::is_instagram_media_url(&req.url) {
            let yt = YtDlpAdapter::new();
            if !yt.is_available() {
                return Err(DomainError::Validation(
                    "Instagram Reel/Post downloads require 'yt-dlp'; install external media tools in Settings → Media Capture first"
                        .into(),
                ));
            }
            let ig_asset = yt.probe_public_media(&req.url, req.source_page_url.as_deref())?;
            self.cache_ephemeral_media(&ig_asset).await;
            return Ok(ig_asset);
        }
        let probed = probe_media(&self.http, &req.url, req.source_page_url.as_deref()).await;
        let asset = match probed {
            Ok(a)
                if a.protocol == MediaProtocol::Direct
                    && a.mime_type
                        .as_deref()
                        .map(|m| m.to_ascii_lowercase().starts_with("text/html"))
                        .unwrap_or(false) =>
            {
                let yt = YtDlpAdapter::new();
                if yt.is_available() {
                    yt.probe_public_media(&req.url, req.source_page_url.as_deref())?
                } else {
                    return Err(DomainError::Validation(
                        "URL resolved to a webpage (text/html), not a direct media stream; install external media tools in Settings or supply a direct/HLS/DASH URL"
                            .into(),
                    ));
                }
            }
            Ok(a) => a,
            Err(e) => return Err(e),
        };
        self.cache_ephemeral_media(&asset).await;
        Ok(asset)
    }

    pub async fn peek_remote_zip(&self, url: &str) -> Result<zippeek::ZipPeekResult, DomainError> {
        zippeek::peek_remote_zip(&self.http, url).await
    }

    pub fn expand_batch_urls(&self, pattern: &str) -> Result<Vec<String>, DomainError> {
        batch::expand_batch_pattern(pattern, batch::MAX_BATCH_URLS)
    }

    pub async fn queue_batch_pattern(&self, pattern: &str) -> Result<Vec<Download>, DomainError> {
        let urls = self.expand_batch_urls(pattern)?;
        self.import_urls(urls).await
    }

    pub async fn probe_huggingface_model(
        &self,
        repo_or_url: &str,
        mirror_base: Option<String>,
        token: Option<String>,
    ) -> Result<huggingface::HfModelInfo, DomainError> {
        huggingface::probe_huggingface_model(
            &self.http,
            repo_or_url,
            mirror_base.as_deref(),
            token.as_deref(),
        )
        .await
    }

    pub async fn queue_huggingface_files(
        &self,
        files: Vec<huggingface::HfModelFile>,
    ) -> Result<Vec<Download>, DomainError> {
        let mut added = Vec::with_capacity(files.len());
        for f in files {
            let file_name = f
                .path
                .rsplit(['/', '\\'])
                .next()
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let dl = self
                .add_download(AddDownloadRequest {
                    url: f.download_url,
                    file_name,
                    category_id: Some("cat-programs".into()),
                    expected_sha256: f.sha256,
                    start_immediately: Some(true),
                    ..Default::default()
                })
                .await?;
            added.push(dl);
        }
        Ok(added)
    }

    #[must_use]
    pub fn external_tools_status(&self) -> serde_json::Value {
        serde_json::json!({
            "toolsDir": avatarana_media::managed_tools_dir().to_string_lossy(),
            "ffmpegAvailable": FfmpegAdapter::new().is_available(),
            "ytdlpAvailable": YtDlpAdapter::new().is_available(),
        })
    }

    pub async fn install_external_media_tools(&self) -> Result<serde_json::Value, DomainError> {
        media_runner::install_external_media_tools(self).await
    }

    pub async fn list_media_assets(&self) -> Result<Vec<MediaAsset>, DomainError> {
        // Media Grabber intentionally does not persist or expose stream probe history.
        Ok(Vec::new())
    }

    pub async fn download_media(&self, req: DownloadMediaRequest) -> Result<String, DomainError> {
        let asset = self
            .find_ephemeral_media(req.asset_id)
            .await
            .ok_or_else(|| {
                DomainError::NotFound(format!(
                    "media session {} expired; re-analyze stream",
                    req.asset_id
                ))
            })?;
        ensure_no_drm(&asset)?;

        let chosen_format = req
            .format_id
            .as_deref()
            .and_then(|fid| asset.formats.iter().find(|f| f.format_id == fid))
            .or_else(|| asset.formats.first());

        if chosen_format
            .map(|f| f.format_id.starts_with("ytdlp-"))
            .unwrap_or(false)
        {
            let dl = self.start_media_download(req).await?;
            return Ok(dl.id.to_string());
        }

        if asset.protocol == avatarana_domain::MediaProtocol::Direct {
            let dl = self
                .add_download(AddDownloadRequest {
                    url: asset.media_url,
                    file_name: req.file_name,
                    output_dir: req.output_dir,
                    category_id: Some("cat-videos".into()),
                    start_immediately: Some(true),
                    ..Default::default()
                })
                .await?;
            return Ok(dl.id.to_string());
        }

        let settings = self.db.get_settings().await?;
        let out_dir = match req.output_dir.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(dir) => validate_output_dir(dir)?,
            None => PathBuf::from(&settings.default_output_dir),
        };
        let finalized = download_stream_asset(
            &self.http,
            &asset,
            req.format_id.as_deref(),
            &out_dir,
            req.file_name.as_deref(),
        )
        .await?;
        Ok(finalized.output_path.to_string_lossy().to_string())
    }

    /// Starts a probed media asset download as a tracked background `Download` job so progress
    /// and completion events stream to both the Desktop UI and Browser Floating Panel.
    pub async fn start_media_download(
        &self,
        req: DownloadMediaRequest,
    ) -> Result<Download, DomainError> {
        let asset = self
            .find_ephemeral_media(req.asset_id)
            .await
            .ok_or_else(|| {
                DomainError::NotFound(format!(
                    "media session {} expired; re-analyze stream",
                    req.asset_id
                ))
            })?;
        ensure_no_drm(&asset)?;

        let chosen_format = req
            .format_id
            .as_deref()
            .and_then(|fid| asset.formats.iter().find(|f| f.format_id == fid))
            .or_else(|| asset.formats.first())
            .cloned()
            .ok_or_else(|| {
                DomainError::Validation("media asset has no downloadable formats".into())
            })?;

        let is_audio = chosen_format
            .mime_type
            .as_deref()
            .map(|m| m.to_ascii_lowercase().starts_with("audio/"))
            .unwrap_or(false);
        let category_id = Some(if is_audio { "cat-music" } else { "cat-videos" }.to_string());

        let clip_range = avatarana_media::validate_clip_range(
            req.clip_start.as_deref(),
            req.clip_end.as_deref(),
        )?;

        let settings = self.db.get_settings().await?;
        let out_dir = match req.output_dir.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(dir) => validate_output_dir(dir)?,
            None => {
                if let Some(ref cid) = category_id {
                    self.db
                        .get_category(cid)
                        .await
                        .ok()
                        .flatten()
                        .map(|c| PathBuf::from(c.default_dir))
                        .unwrap_or_else(|| PathBuf::from(&settings.default_output_dir))
                } else {
                    PathBuf::from(&settings.default_output_dir)
                }
            }
        };

        if chosen_format.format_id.starts_with("ytdlp-") {
            return media_runner::start_ytdlp_tracked_download(
                self,
                &asset,
                &chosen_format,
                &out_dir,
                req.file_name.as_deref(),
                category_id,
                clip_range,
            )
            .await;
        }

        if clip_range.is_some() {
            return Err(DomainError::Validation(
                "time-range clipping is currently supported for analyzed video pages (YouTube, Instagram Reels/Posts, and yt-dlp-supported URLs) with ffmpeg installed"
                    .into(),
            ));
        }

        if asset.protocol == MediaProtocol::Direct {
            return self
                .add_download(AddDownloadRequest {
                    url: chosen_format.stream_url,
                    file_name: req.file_name.or(asset.title),
                    output_dir: Some(out_dir.to_string_lossy().to_string()),
                    category_id,
                    start_immediately: Some(true),
                    ..Default::default()
                })
                .await;
        }
        let default_ext = match (asset.protocol, is_audio) {
            (MediaProtocol::Hls, true) | (MediaProtocol::Dash, true) => "m4a",
            (MediaProtocol::Hls, false) => "ts",
            (MediaProtocol::Dash, false) => "mp4",
            (MediaProtocol::Direct, _) => "bin",
        };
        let base_title = req
            .file_name
            .as_deref()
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

        let now = chrono::Utc::now();
        let dl = Download {
            id: DownloadId::new(),
            source_url: chosen_format.stream_url.clone(),
            final_url: Some(asset.media_url.clone()),
            file_name: Some(safe_name.clone()),
            output_dir: out_dir.to_string_lossy().to_string(),
            output_path: None,
            temp_path: None,
            category_id,
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bps: 0,
            average_speed_bps: 0,
            peak_speed_bps: 0,
            disk_write_bps: 0,
            probe_latency_ms: None,
            eta_seconds: None,
            status: DownloadStatus::Downloading,
            mime_type: chosen_format.mime_type.clone(),
            etag: None,
            last_modified: None,
            accept_ranges: false,
            conflict_policy: ConflictPolicy::Rename,
            requested_segments: 1,
            active_segments: 1,
            mirror_urls: Vec::new(),
            custom_headers: Vec::new(),
            retry_count: 0,
            error_code: None,
            error_message: None,
            created_at: now,
            updated_at: now,
            completed_at: None,
        };
        self.db.insert_download(&dl, None).await?;
        let _ = self
            .db
            .record_event(
                Some(dl.id),
                "created",
                &format!(
                    "Started {} stream download ({})",
                    asset.protocol.as_str(),
                    chosen_format.label
                ),
                None,
            )
            .await;
        let _ = self
            .events_tx
            .send(DownloadEvent::Created { download_id: dl.id });

        let app = self.clone();
        let format_id = chosen_format.format_id.clone();
        let override_name = safe_name.clone();
        let mut bg_dl = dl.clone();
        tokio::spawn(async move {
            let (prog_tx, mut prog_rx) =
                tokio::sync::mpsc::unbounded_channel::<(u64, usize, usize)>();
            let reporter_app = app.clone();
            let mut progress_dl = bg_dl.clone();
            let reporter = tokio::spawn(async move {
                let started = std::time::Instant::now();
                let mut last_emit = std::time::Instant::now();
                while let Some((bytes, _done_seg, _total_seg)) = prog_rx.recv().await {
                    if last_emit.elapsed() >= std::time::Duration::from_millis(250) {
                        let elapsed = started.elapsed().as_secs_f64().max(0.05);
                        let speed = (bytes as f64 / elapsed) as u64;
                        progress_dl.downloaded_bytes = bytes;
                        progress_dl.speed_bps = speed;
                        progress_dl.updated_at = chrono::Utc::now();
                        let _ = reporter_app.db.update_download(&progress_dl).await;
                        let _ = reporter_app.events_tx.send(DownloadEvent::Progress {
                            download_id: progress_dl.id,
                            downloaded_bytes: bytes,
                            total_bytes: None,
                            speed_bps: speed,
                            eta_seconds: None,
                            active_segments: 1,
                        });
                        last_emit = std::time::Instant::now();
                    }
                }
            });

            let result = download_stream_asset_with_progress(
                &app.http,
                &asset,
                Some(&format_id),
                &out_dir,
                Some(&override_name),
                |bytes, done_seg, total_seg| {
                    let _ = prog_tx.send((bytes, done_seg, total_seg));
                },
            )
            .await;
            drop(prog_tx);
            let _ = reporter.await;

            match result {
                Ok(finalized) => {
                    bg_dl.status = DownloadStatus::Completed;
                    bg_dl.downloaded_bytes = finalized.size_bytes;
                    bg_dl.total_bytes = Some(finalized.size_bytes);
                    bg_dl.output_path = Some(finalized.output_path.to_string_lossy().to_string());
                    bg_dl.speed_bps = 0;
                    bg_dl.active_segments = 0;
                    bg_dl.completed_at = Some(chrono::Utc::now());
                    bg_dl.updated_at = chrono::Utc::now();
                    let _ = app.db.update_download(&bg_dl).await;
                    let _ = app
                        .db
                        .record_event(
                            Some(bg_dl.id),
                            "completed",
                            &format!("Saved stream to {}", finalized.output_path.display()),
                            None,
                        )
                        .await;
                    let _ = app.events_tx.send(DownloadEvent::Completed {
                        download_id: bg_dl.id,
                        output_path: finalized.output_path.to_string_lossy().to_string(),
                        total_bytes: finalized.size_bytes,
                        sha256: finalized.sha256,
                    });
                }
                Err(err) => {
                    bg_dl.status = DownloadStatus::Failed;
                    bg_dl.error_code = Some(err.code().into());
                    bg_dl.error_message = Some(err.to_string());
                    bg_dl.speed_bps = 0;
                    bg_dl.active_segments = 0;
                    bg_dl.updated_at = chrono::Utc::now();
                    let _ = app.db.update_download(&bg_dl).await;
                    let _ = app
                        .db
                        .record_event(Some(bg_dl.id), "failed", &err.to_string(), None)
                        .await;
                    let _ = app.events_tx.send(DownloadEvent::Failed {
                        download_id: bg_dl.id,
                        error_code: err.code().into(),
                        error_message: err.to_string(),
                    });
                }
            }
        });

        Ok(dl)
    }

    // --- Website Crawler ---

    pub async fn start_crawl(&self, req: StartCrawlRequest) -> Result<CrawlJob, DomainError> {
        run_crawl(&self.db, Some(&self.events_tx), req, CrawlPolicy::default()).await
    }

    /// Exposed for local HTTP integration tests where private/loopback crawling is explicitly opted in.
    #[doc(hidden)]
    pub async fn start_crawl_with_policy(
        &self,
        req: StartCrawlRequest,
        policy: CrawlPolicy,
    ) -> Result<CrawlJob, DomainError> {
        run_crawl(&self.db, Some(&self.events_tx), req, policy).await
    }

    pub async fn list_crawl_jobs(&self) -> Result<Vec<CrawlJob>, DomainError> {
        self.db.list_crawl_jobs().await
    }

    pub async fn delete_crawl_job(&self, crawl_job_id: Uuid) -> Result<(), DomainError> {
        self.db.delete_crawl_job(crawl_job_id).await
    }

    pub async fn clear_crawl_jobs(&self) -> Result<(), DomainError> {
        self.db.clear_crawl_jobs().await
    }

    pub async fn get_crawl_detail(&self, crawl_job_id: Uuid) -> Result<CrawlDetail, DomainError> {
        let job =
            self.db.get_crawl_job(crawl_job_id).await?.ok_or_else(|| {
                DomainError::NotFound(format!("crawl job {crawl_job_id} not found"))
            })?;
        let urls = self.db.list_crawl_urls(crawl_job_id).await?;
        Ok(CrawlDetail { job, urls })
    }

    pub async fn queue_crawl_urls(
        &self,
        crawl_job_id: Uuid,
        crawl_url_ids: Vec<Uuid>,
    ) -> Result<Vec<Download>, DomainError> {
        let all_urls = self.db.list_crawl_urls(crawl_job_id).await?;
        let mut queued = Vec::new();
        for rec in all_urls {
            if !crawl_url_ids.is_empty() && !crawl_url_ids.contains(&rec.id) {
                continue;
            }
            if rec.kind != "resource" {
                continue;
            }
            let dl = self
                .add_download(AddDownloadRequest {
                    url: rec.raw_url,
                    start_immediately: Some(true),
                    ..Default::default()
                })
                .await?;
            let _ = self.db.mark_crawl_url_queued(rec.id, dl.id).await;
            queued.push(dl);
        }
        Ok(queued)
    }

    // --- BitTorrent ---

    pub async fn add_torrent(&self, req: AddTorrentRequest) -> Result<TorrentJob, DomainError> {
        let settings = self.db.get_settings().await?;
        let default_dir = PathBuf::from(&settings.default_output_dir).join("Torrents");
        self.torrent.add_torrent(req, &default_dir).await
    }

    pub async fn list_torrents(&self) -> Result<Vec<TorrentJob>, DomainError> {
        self.db.list_torrent_jobs().await
    }

    pub async fn pause_torrent(&self, id: Uuid) -> Result<TorrentJob, DomainError> {
        self.torrent.pause_torrent(id).await
    }

    pub async fn resume_torrent(&self, id: Uuid) -> Result<TorrentJob, DomainError> {
        self.torrent.resume_torrent(id).await
    }

    pub async fn update_torrent_limits(
        &self,
        id: Uuid,
        req: UpdateTorrentLimitsRequest,
    ) -> Result<TorrentJob, DomainError> {
        self.torrent.update_limits(id, req).await
    }

    pub async fn remove_torrent(&self, id: Uuid) -> Result<(), DomainError> {
        self.torrent.remove_torrent(id).await
    }

    // --- Remote API Tokens & Security Audit ---

    pub async fn create_api_token(
        &self,
        req: CreateApiTokenRequest,
    ) -> Result<CreatedApiToken, DomainError> {
        create_api_token(&self.db, req).await
    }

    pub async fn list_api_tokens(&self) -> Result<Vec<ApiTokenRecord>, DomainError> {
        self.db.list_api_tokens().await
    }

    pub async fn revoke_api_token(&self, id: Uuid) -> Result<(), DomainError> {
        self.db.revoke_api_token(id).await?;
        let _ = self
            .db
            .record_audit(
                "local",
                "revoke_api_token",
                &id.to_string(),
                "allowed",
                None,
            )
            .await;
        Ok(())
    }

    pub async fn list_audit_logs(
        &self,
        limit: i64,
    ) -> Result<Vec<SecurityAuditRecord>, DomainError> {
        self.db.list_audit_logs(limit).await
    }

    // --- WASM Plugins ---

    pub async fn install_plugin(
        &self,
        req: InstallPluginRequest,
    ) -> Result<PluginRecord, DomainError> {
        install_plugin(&self.db, req).await
    }

    pub async fn list_plugins(&self) -> Result<Vec<PluginRecord>, DomainError> {
        self.db.list_plugins().await
    }

    pub async fn set_plugin_enabled(
        &self,
        id: Uuid,
        enabled: bool,
    ) -> Result<PluginRecord, DomainError> {
        let rec = self.db.set_plugin_enabled(id, enabled).await?;
        let _ = self
            .db
            .record_audit(
                "local",
                if enabled {
                    "enable_plugin"
                } else {
                    "disable_plugin"
                },
                &rec.name,
                "allowed",
                None,
            )
            .await;
        Ok(rec)
    }

    pub async fn run_plugin_hook(
        &self,
        id: Uuid,
        hook_name: &str,
        arg: i32,
    ) -> Result<PluginHookResult, DomainError> {
        run_plugin_hook(&self.db, id, hook_name, arg).await
    }

    pub async fn remove_plugin(&self, id: Uuid) -> Result<(), DomainError> {
        self.db.delete_plugin(id).await
    }

    /// Executes a browser Native Messaging request against this running application instance.
    pub async fn dispatch_native_request(&self, req: NativeRequest) -> NativeResponse {
        let req_id = req.id.clone();
        match self.execute_native_operation(req).await {
            Ok(val) => NativeResponse::success(req_id, val),
            Err(err) => NativeResponse::failure(req_id, &err),
        }
    }

    async fn execute_native_operation(
        &self,
        req: NativeRequest,
    ) -> Result<serde_json::Value, DomainError> {
        match req.kind.as_str() {
            "ping" => {
                let status = self.get_application_status().await?;
                Ok(serde_json::json!({
                    "connected": true,
                    "version": env!("CARGO_PKG_VERSION"),
                    "activeDownloads": status.active_downloads,
                    "queuedDownloads": status.queued_downloads,
                    "totalDownloads": status.total_downloads,
                }))
            }
            "add_download" => {
                let add_req = parse_add_download_payload(&req.payload)?;
                let dl = self.add_download(add_req).await?;
                Ok(serde_json::json!({
                    "downloadId": dl.id.to_string(),
                    "fileName": dl.file_name,
                    "status": dl.status,
                }))
            }
            "detect_media" => {
                let (probe_req, title_hint) = parse_detect_media_payload(&req.payload)?;
                let mut asset = self.probe_media(probe_req).await?;
                if let Some(hint) = title_hint {
                    if asset
                        .title
                        .as_deref()
                        .map(|t| {
                            t == "master.m3u8"
                                || t == "manifest.mpd"
                                || t == "playlist.m3u8"
                                || t == "download.bin"
                        })
                        .unwrap_or(true)
                    {
                        asset.title = Some(hint);
                        self.cache_ephemeral_media(&asset).await;
                    }
                }
                let formats_json: Vec<serde_json::Value> = asset
                    .formats
                    .iter()
                    .map(|f| {
                        let is_audio = f
                            .mime_type
                            .as_deref()
                            .map(|m| m.to_ascii_lowercase().starts_with("audio/"))
                            .unwrap_or(false)
                            || f.label.to_ascii_lowercase().starts_with("audio only");
                        serde_json::json!({
                            "formatId": f.format_id,
                            "label": f.label,
                            "mimeType": f.mime_type,
                            "codecs": f.codecs,
                            "resolution": f.resolution,
                            "bandwidthBps": f.bandwidth_bps,
                            "streamUrl": f.stream_url,
                            "isAudioOnly": is_audio,
                        })
                    })
                    .collect();
                Ok(serde_json::json!({
                    "assetId": asset.id.to_string(),
                    "title": asset.title,
                    "protocol": asset.protocol,
                    "mimeType": asset.mime_type,
                    "formats": formats_json,
                    "isDrmProtected": asset.is_drm_protected,
                }))
            }
            "download_media" => {
                let parsed = parse_download_media_payload(&req.payload)?;
                let mut resolved_asset_id: Option<Uuid> = None;
                if let Some(ref aid_raw) = parsed.asset_id {
                    let parsed_id = aid_raw.parse::<Uuid>().map_err(|_| {
                        DomainError::Validation(format!("invalid assetId '{aid_raw}'"))
                    })?;
                    if self.find_ephemeral_media(parsed_id).await.is_some() {
                        resolved_asset_id = Some(parsed_id);
                    } else if let Some(ref fallback_url) = parsed.url {
                        if let Ok(reprobed) = self
                            .probe_media(ProbeMediaRequest {
                                url: fallback_url.clone(),
                                source_page_url: parsed.page_url.clone(),
                            })
                            .await
                        {
                            resolved_asset_id = Some(reprobed.id);
                        }
                    }
                }

                let dl = if let Some(asset_id) = resolved_asset_id {
                    self.start_media_download(DownloadMediaRequest {
                        asset_id,
                        format_id: parsed.format_id,
                        file_name: parsed.file_name,
                        output_dir: None,
                        clip_start: parsed.clip_start,
                        clip_end: parsed.clip_end,
                    })
                    .await?
                } else {
                    let raw_url = parsed.url.ok_or_else(|| {
                        DomainError::Validation("download_media missing assetId and url".into())
                    })?;
                    let is_audio = parsed
                        .media_type
                        .as_deref()
                        .map(|m| m.eq_ignore_ascii_case("audio"))
                        .unwrap_or(false);
                    let headers = parsed
                        .referrer
                        .or(parsed.page_url)
                        .and_then(|r| avatarana_security::validate_public_url(&r).ok())
                        .map(|u| vec![("Referer".to_string(), u.to_string())]);
                    self.add_download(AddDownloadRequest {
                        url: raw_url,
                        file_name: parsed.file_name,
                        category_id: Some(
                            if is_audio { "cat-music" } else { "cat-videos" }.to_string(),
                        ),
                        custom_headers: headers,
                        start_immediately: Some(true),
                        ..Default::default()
                    })
                    .await?
                };
                Ok(serde_json::json!({
                    "downloadId": dl.id.to_string(),
                    "fileName": dl.file_name,
                    "status": dl.status,
                }))
            }
            "get_download_status" => {
                let dl_id = parse_get_download_status_payload(&req.payload)?;
                let detail = self.get_download(dl_id).await?;
                let dl = detail.download;
                Ok(serde_json::json!({
                    "downloadId": dl.id.to_string(),
                    "fileName": dl.file_name,
                    "status": dl.status,
                    "downloadedBytes": dl.downloaded_bytes,
                    "totalBytes": dl.total_bytes,
                    "speedBps": dl.speed_bps,
                    "etaSeconds": dl.eta_seconds,
                    "outputPath": dl.output_path,
                    "errorMessage": dl.error_message,
                }))
            }
            "list_recent" => {
                let items = self.list_downloads(DownloadFilter::default()).await?;
                let top: Vec<_> = items.into_iter().take(15).collect();
                serde_json::to_value(top)
                    .map_err(|e| DomainError::Internal(format!("json encode failed: {e}")))
            }
            other => Err(DomainError::Validation(format!(
                "unsupported native messaging operation '{other}'"
            ))),
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn database(&self) -> &Database {
        &self.db
    }

    pub(crate) fn emit_download_event(&self, ev: DownloadEvent) {
        let _ = self.events_tx.send(ev);
    }

    pub(crate) fn emit_download_created(&self, id: DownloadId) {
        let _ = self
            .events_tx
            .send(DownloadEvent::Created { download_id: id });
    }

    pub(crate) fn emit_download_failed(&self, id: DownloadId, code: &str, msg: &str) {
        let _ = self.events_tx.send(DownloadEvent::Failed {
            download_id: id,
            error_code: code.to_string(),
            error_message: msg.to_string(),
        });
    }
}
