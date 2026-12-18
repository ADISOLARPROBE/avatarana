use avatarana_database::Database;
use avatarana_domain::{
    AddDownloadRequest, ApplicationStatus, Category, DomainError, Download, DownloadChecksum,
    DownloadDetail, DownloadEvent, DownloadFilter, DownloadId, DownloadStatus, SegmentStatus,
    UpdateSettingsRequest,
};
use avatarana_http::{HttpClient, ResourceMetadata};
use avatarana_security::{
    redact_url, sanitize_filename, validate_download_url, validate_output_dir,
};
use avatarana_segments::{
    adaptive_min_steal_slice, plan_segments, recommended_initial_connections, run_segments,
    MirrorPool, SegmentProgressTracker, SegmentRunContext, SpeedLimiter,
};
use avatarana_storage::{
    finalize_download, prepare_temp_file, remove_file_if_exists, temp_part_path,
};
use chrono::Utc;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, Mutex, Semaphore};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use url::Url;
use uuid::Uuid;

const CANCEL_REASON_NONE: u8 = 0;
const CANCEL_REASON_PAUSE: u8 = 1;
const CANCEL_REASON_CANCEL: u8 = 2;
const SMALL_FAST_LANE_MAX_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
struct HostPerfEntry {
    optimal_connections: u32,
    recorded_at: Instant,
}

#[derive(Clone)]
struct ActiveHandle {
    cancel: CancellationToken,
    reason: Arc<AtomicU8>,
    live_downloaded: Arc<AtomicU64>,
    live_speed_bps: Arc<AtomicU64>,
    live_average_speed_bps: Arc<AtomicU64>,
    live_peak_speed_bps: Arc<AtomicU64>,
    live_disk_write_bps: Arc<AtomicU64>,
    live_probe_latency_ms: Arc<AtomicU64>,
    live_eta_seconds: Arc<AtomicU64>,
    live_active_segments: Arc<AtomicU32>,
}

#[derive(Clone)]
pub struct DownloadEngine {
    db: Database,
    http: HttpClient,
    events_tx: broadcast::Sender<DownloadEvent>,
    active: Arc<Mutex<HashMap<DownloadId, ActiveHandle>>>,
    concurrency: Arc<Mutex<ConcurrencyController>>,
    limiter: SpeedLimiter,
    auto_segment_ids: Arc<Mutex<HashSet<DownloadId>>>,
    priority_ids: Arc<Mutex<HashSet<DownloadId>>>,
    host_perf: Arc<Mutex<HashMap<String, HostPerfEntry>>>,
}

struct ConcurrencyController {
    max_concurrent: u32,
    semaphore: Arc<Semaphore>,
    fast_lane_sem: Arc<Semaphore>,
    probe_sem: Arc<Semaphore>,
    max_global_connections: u32,
    global_conn_sem: Arc<Semaphore>,
}

impl DownloadEngine {
    pub async fn new(db: Database) -> Result<Self, DomainError> {
        let http = HttpClient::new()?;
        let settings = db.get_settings().await?;
        let max_conc = settings.max_concurrent_downloads.max(1);
        let max_global = settings.max_global_connections.clamp(4, 128);
        let (events_tx, _) = broadcast::channel(512);
        let limiter = SpeedLimiter::new(settings.max_speed_bps);

        Ok(Self {
            db,
            http,
            events_tx,
            active: Arc::new(Mutex::new(HashMap::new())),
            concurrency: Arc::new(Mutex::new(ConcurrencyController {
                max_concurrent: max_conc,
                semaphore: Arc::new(Semaphore::new(max_conc as usize)),
                fast_lane_sem: Arc::new(Semaphore::new(4)),
                probe_sem: Arc::new(Semaphore::new(8)),
                max_global_connections: max_global,
                global_conn_sem: Arc::new(Semaphore::new(max_global as usize)),
            })),
            limiter,
            auto_segment_ids: Arc::new(Mutex::new(HashSet::new())),
            priority_ids: Arc::new(Mutex::new(HashSet::new())),
            host_perf: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<DownloadEvent> {
        self.events_tx.subscribe()
    }

    #[must_use]
    pub fn event_sender(&self) -> broadcast::Sender<DownloadEvent> {
        self.events_tx.clone()
    }

    fn emit(&self, event: DownloadEvent) {
        let _ = self.events_tx.send(event);
    }

    /// Reconciles downloads left active in SQLite from a previous unclean shutdown.
    pub async fn recover_on_startup(&self) -> Result<(), DomainError> {
        let settings = self.db.get_settings().await?;
        let all = self.db.list_downloads(&DownloadFilter::default()).await?;
        let mut to_resume = Vec::new();

        for mut dl in all {
            if !dl.status.is_active() && dl.status != DownloadStatus::Queued {
                continue;
            }
            if dl.status == DownloadStatus::Queued {
                if settings.auto_resume_on_startup {
                    to_resume.push(dl.id);
                } else {
                    dl.status = DownloadStatus::Paused;
                    dl.updated_at = Utc::now();
                    self.db.update_download(&dl).await?;
                    let _ = self
                        .db
                        .record_event(
                            Some(dl.id),
                            "recovered_paused",
                            "Queued download paused on startup",
                            None,
                        )
                        .await;
                }
                continue;
            }

            let part_exists = dl
                .temp_path
                .as_deref()
                .map(|p| Path::new(p).exists())
                .unwrap_or(false);

            let mut segs = self.db.list_segments(&dl.id).await?;
            for seg in &mut segs {
                if seg.status == SegmentStatus::Downloading {
                    seg.status = SegmentStatus::Paused;
                    seg.updated_at = Utc::now();
                }
            }
            if !segs.is_empty() {
                self.db.replace_segments(&dl.id, &segs).await?;
            }

            if part_exists || dl.downloaded_bytes == 0 {
                dl.status = DownloadStatus::Paused;
                dl.updated_at = Utc::now();
                self.db.update_download(&dl).await?;
                let _ = self
                    .db
                    .record_event(
                        Some(dl.id),
                        "recovered",
                        "Interrupted download recovered to paused state",
                        None,
                    )
                    .await;
                if settings.auto_resume_on_startup {
                    to_resume.push(dl.id);
                }
            } else {
                dl.status = DownloadStatus::Failed;
                dl.error_code = Some("CRASH_TEMP_MISSING".into());
                dl.error_message = Some(
                    "Temporary partial file missing after restart; retry to restart download"
                        .into(),
                );
                dl.updated_at = Utc::now();
                self.db.update_download(&dl).await?;
                let _ = self
                    .db
                    .record_event(
                        Some(dl.id),
                        "recovery_failed",
                        "Temporary file missing after unexpected shutdown",
                        None,
                    )
                    .await;
            }
        }

        for id in to_resume {
            let _ = self.resume_download(id).await;
        }
        Ok(())
    }

    pub async fn add_download(&self, req: AddDownloadRequest) -> Result<Download, DomainError> {
        let parsed_url = validate_download_url(&req.url)?;
        let redacted = redact_url(&parsed_url);
        let settings = self.db.get_settings().await?;
        let categories = self.db.list_categories().await?;

        let explicit_name = req
            .file_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| sanitize_filename(s, "download.bin"));
        let inferred_name = explicit_name
            .clone()
            .or_else(|| infer_filename_from_url(&parsed_url));

        let selected_category = if req.category_id.is_some()
            || explicit_name.is_some()
            || inferred_name.as_deref().is_some_and(|n| n.contains('.'))
        {
            resolve_category(
                req.category_id.as_deref(),
                inferred_name.as_deref(),
                &categories,
            )
        } else {
            None
        };

        let output_dir_str = match req.output_dir.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(custom) => validate_output_dir(custom)?.to_string_lossy().to_string(),
            None => selected_category
                .as_ref()
                .map(|c| c.default_dir.clone())
                .unwrap_or_else(|| settings.default_output_dir.clone()),
        };

        let start_immediately = req.start_immediately.unwrap_or(true);
        let now = Utc::now();
        let id = DownloadId::new();
        let status = if start_immediately {
            DownloadStatus::Queued
        } else {
            DownloadStatus::Paused
        };

        let auto_segments = req.requested_segments.is_none();
        let high_priority = req.priority.unwrap_or(0) > 0;

        let mut clean_mirrors = Vec::new();
        if let Some(mirrors) = req.mirror_urls {
            for m in mirrors {
                if let Ok(u) = validate_download_url(&m) {
                    if u != parsed_url {
                        clean_mirrors.push(u.to_string());
                    }
                }
            }
        }

        let download = Download {
            id,
            source_url: parsed_url.to_string(),
            final_url: None,
            file_name: explicit_name,
            output_dir: output_dir_str,
            output_path: None,
            temp_path: None,
            category_id: selected_category.map(|c| c.id),
            total_bytes: None,
            downloaded_bytes: 0,
            speed_bps: 0,
            average_speed_bps: 0,
            peak_speed_bps: 0,
            disk_write_bps: 0,
            probe_latency_ms: None,
            eta_seconds: None,
            status,
            mime_type: None,
            etag: None,
            last_modified: None,
            accept_ranges: false,
            conflict_policy: req.conflict_policy.unwrap_or(settings.conflict_policy),
            requested_segments: req
                .requested_segments
                .unwrap_or(settings.default_segments)
                .clamp(1, 32),
            active_segments: 0,
            mirror_urls: clean_mirrors,
            custom_headers: req.custom_headers.unwrap_or_default(),
            retry_count: 0,
            error_code: None,
            error_message: None,
            created_at: now,
            updated_at: now,
            completed_at: None,
        };

        self.db
            .insert_download(&download, req.expected_sha256.as_deref())
            .await?;
        if auto_segments {
            self.auto_segment_ids.lock().await.insert(id);
        }
        if high_priority {
            self.priority_ids.lock().await.insert(id);
        }
        let _ = self.db.add_download_to_queue("queue-main", id).await;
        let _ = self
            .db
            .record_event(Some(id), "created", &format!("Added {redacted}"), None)
            .await;
        self.emit(DownloadEvent::Created { download_id: id });

        if start_immediately {
            self.emit(DownloadEvent::Queued { download_id: id });
            self.spawn_download_task(id);
        }

        Ok(download)
    }

    pub async fn pause_download(&self, id: DownloadId) -> Result<Download, DomainError> {
        let mut dl = self
            .db
            .get_download(&id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")))?;

        if dl.status == DownloadStatus::Paused {
            return Ok(dl);
        }

        let handle_opt = { self.active.lock().await.get(&id).cloned() };
        if let Some(handle) = handle_opt {
            handle.reason.store(CANCEL_REASON_PAUSE, Ordering::SeqCst);
            handle.cancel.cancel();
            // Wait briefly for worker shutdown so persisted state matches disk.
            for _ in 0..40 {
                if !self.active.lock().await.contains_key(&id) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            return self
                .db
                .get_download(&id)
                .await?
                .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")));
        }

        dl.status = dl.status.transition_to(DownloadStatus::Paused)?;
        dl.updated_at = Utc::now();
        self.db.update_download(&dl).await?;
        self.emit(DownloadEvent::Paused { download_id: id });
        Ok(dl)
    }

    pub async fn resume_download(&self, id: DownloadId) -> Result<Download, DomainError> {
        let mut dl = self
            .db
            .get_download(&id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")))?;

        if (dl.status.is_active() || dl.status == DownloadStatus::Queued)
            && self.active.lock().await.contains_key(&id)
        {
            return Ok(dl);
        }

        if dl.status == DownloadStatus::Completed {
            return Err(DomainError::InvalidTransition {
                from: dl.status.as_str().into(),
                to: DownloadStatus::Queued.as_str().into(),
            });
        }

        dl.status = dl.status.transition_to(DownloadStatus::Queued)?;
        dl.error_code = None;
        dl.error_message = None;
        dl.updated_at = Utc::now();
        self.db.update_download(&dl).await?;
        self.emit(DownloadEvent::Queued { download_id: id });
        self.spawn_download_task(id);
        Ok(dl)
    }

    pub async fn retry_download(&self, id: DownloadId) -> Result<Download, DomainError> {
        let mut dl = self
            .db
            .get_download(&id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")))?;

        if dl.status == DownloadStatus::Completed {
            return Err(DomainError::InvalidTransition {
                from: dl.status.as_str().into(),
                to: DownloadStatus::Queued.as_str().into(),
            });
        }

        if matches!(
            dl.status,
            DownloadStatus::Failed | DownloadStatus::Cancelled
        ) {
            if let Some(ref tp) = dl.temp_path {
                let _ = remove_file_if_exists(Path::new(tp));
            }
            dl.downloaded_bytes = 0;
            dl.retry_count = 0;
            self.db.replace_segments(&id, &[]).await?;
        }

        dl.status = dl.status.transition_to(DownloadStatus::Queued)?;
        dl.error_code = None;
        dl.error_message = None;
        dl.updated_at = Utc::now();
        self.db.update_download(&dl).await?;
        self.emit(DownloadEvent::Queued { download_id: id });
        self.spawn_download_task(id);
        Ok(dl)
    }

    pub async fn cancel_download(&self, id: DownloadId) -> Result<Download, DomainError> {
        let mut dl = self
            .db
            .get_download(&id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")))?;

        if dl.status == DownloadStatus::Completed {
            return Err(DomainError::InvalidTransition {
                from: dl.status.as_str().into(),
                to: DownloadStatus::Cancelled.as_str().into(),
            });
        }

        let handle_opt = { self.active.lock().await.get(&id).cloned() };
        if let Some(handle) = handle_opt {
            handle.reason.store(CANCEL_REASON_CANCEL, Ordering::SeqCst);
            handle.cancel.cancel();
            for _ in 0..40 {
                if !self.active.lock().await.contains_key(&id) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            return self
                .db
                .get_download(&id)
                .await?
                .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")));
        }

        if let Some(ref tp) = dl.temp_path {
            let _ = remove_file_if_exists(Path::new(tp));
        }
        dl.status = dl.status.transition_to(DownloadStatus::Cancelled)?;
        dl.updated_at = Utc::now();
        self.db.update_download(&dl).await?;
        let _ = self
            .db
            .record_event(Some(id), "cancelled", "Download cancelled", None)
            .await;
        self.emit(DownloadEvent::Cancelled { download_id: id });
        Ok(dl)
    }

    pub async fn remove_download(
        &self,
        id: DownloadId,
        delete_file: bool,
    ) -> Result<(), DomainError> {
        let handle_opt = { self.active.lock().await.get(&id).cloned() };
        if let Some(handle) = handle_opt {
            handle.reason.store(CANCEL_REASON_CANCEL, Ordering::SeqCst);
            handle.cancel.cancel();
            for _ in 0..40 {
                if !self.active.lock().await.contains_key(&id) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }

        let dl = self
            .db
            .get_download(&id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")))?;

        if let Some(ref tp) = dl.temp_path {
            let _ = remove_file_if_exists(Path::new(tp));
        }
        if delete_file {
            if let Some(ref op) = dl.output_path {
                remove_file_if_exists(Path::new(op))?;
            }
        }

        self.db.delete_download(&id).await?;
        self.emit(DownloadEvent::Removed { download_id: id });
        Ok(())
    }

    pub async fn pause_all(&self) -> Result<Vec<Download>, DomainError> {
        let downloads = self.db.list_downloads(&DownloadFilter::default()).await?;
        let mut paused = Vec::new();
        for dl in downloads {
            if dl.status.is_active() || dl.status == DownloadStatus::Queued {
                if let Ok(updated) = self.pause_download(dl.id).await {
                    paused.push(updated);
                }
            }
        }
        Ok(paused)
    }

    pub async fn resume_all(&self) -> Result<Vec<Download>, DomainError> {
        let downloads = self.db.list_downloads(&DownloadFilter::default()).await?;
        let mut resumed = Vec::new();
        for dl in downloads {
            if dl.status == DownloadStatus::Paused {
                if let Ok(updated) = self.resume_download(dl.id).await {
                    resumed.push(updated);
                }
            }
        }
        Ok(resumed)
    }

    pub async fn find_duplicates(&self, url: &str) -> Result<Vec<Download>, DomainError> {
        let parsed = validate_download_url(url)?;
        self.db.find_downloads_by_url(parsed.as_str()).await
    }

    pub async fn start_queue(&self, queue_id: &str) -> Result<(), DomainError> {
        let _ = self
            .db
            .update_queue(
                queue_id,
                avatarana_domain::UpdateQueueRequest {
                    name: None,
                    enabled: Some(true),
                    max_concurrent: None,
                    schedule_start: None,
                    schedule_stop: None,
                    ordering_policy: None,
                    speed_limit_bps: None,
                },
            )
            .await?;
        let items = self.db.list_queue_items(queue_id).await?;
        for item in items {
            if let Some(dl) = self.db.get_download(&item.download_id).await? {
                if dl.status == DownloadStatus::Paused {
                    let _ = self.resume_download(dl.id).await;
                }
            }
        }
        self.emit(DownloadEvent::QueueUpdated {
            queue_id: queue_id.to_string(),
            enabled: true,
        });
        Ok(())
    }

    pub async fn stop_queue(&self, queue_id: &str) -> Result<(), DomainError> {
        let _ = self
            .db
            .update_queue(
                queue_id,
                avatarana_domain::UpdateQueueRequest {
                    name: None,
                    enabled: Some(false),
                    max_concurrent: None,
                    schedule_start: None,
                    schedule_stop: None,
                    ordering_policy: None,
                    speed_limit_bps: None,
                },
            )
            .await?;
        let items = self.db.list_queue_items(queue_id).await?;
        for item in items {
            if let Some(dl) = self.db.get_download(&item.download_id).await? {
                if dl.status.is_active() || dl.status == DownloadStatus::Queued {
                    let _ = self.pause_download(dl.id).await;
                }
            }
        }
        self.emit(DownloadEvent::QueueUpdated {
            queue_id: queue_id.to_string(),
            enabled: false,
        });
        Ok(())
    }

    /// Spawns a background 15s loop evaluating queue `schedule_start` / `schedule_stop` HH:MM windows.
    pub fn spawn_queue_scheduler(&self) {
        let engine = self.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(15));
            loop {
                ticker.tick().await;
                if let Ok(queues) = engine.db.list_queues().await {
                    let now_hhmm = chrono::Local::now().format("%H:%M").to_string();
                    for q in queues {
                        if let Some(ref start) = q.schedule_start {
                            if start == &now_hhmm && !q.enabled {
                                let _ = engine.start_queue(&q.id).await;
                            }
                        }
                        if let Some(ref stop) = q.schedule_stop {
                            if stop == &now_hhmm && q.enabled {
                                let _ = engine.stop_queue(&q.id).await;
                            }
                        }
                    }
                }
            }
        });
    }

    pub async fn get_download_detail(&self, id: DownloadId) -> Result<DownloadDetail, DomainError> {
        let mut dl = self
            .db
            .get_download(&id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")))?;
        self.enrich_live(&mut dl).await;
        let segments = self.db.list_segments(&id).await?;
        let checksum = self.db.get_checksum(&id).await?;
        let events = self.db.list_events_for_download(&id, 50).await?;
        Ok(DownloadDetail {
            download: dl,
            segments,
            checksum,
            events,
        })
    }

    pub async fn list_downloads(
        &self,
        filter: &DownloadFilter,
    ) -> Result<Vec<Download>, DomainError> {
        let mut list = self.db.list_downloads(filter).await?;
        let active_map = self.active.lock().await;
        for dl in &mut list {
            if let Some(handle) = active_map.get(&dl.id) {
                apply_handle_metrics(dl, handle);
            }
        }
        Ok(list)
    }

    pub async fn get_application_status(&self) -> Result<ApplicationStatus, DomainError> {
        let list = self.list_downloads(&DownloadFilter::default()).await?;
        let mut status = ApplicationStatus {
            total_downloads: list.len() as u64,
            active_downloads: 0,
            queued_downloads: 0,
            paused_downloads: 0,
            completed_downloads: 0,
            failed_downloads: 0,
            total_speed_bps: 0,
            total_downloaded_bytes: 0,
            disk_write_bps: 0,
            active_connections: 0,
            process_cpu_percent: 0.0,
            process_memory_bytes: sample_process_memory_bytes(),
        };
        for dl in list {
            status.total_downloaded_bytes = status
                .total_downloaded_bytes
                .saturating_add(dl.downloaded_bytes);
            status.total_speed_bps = status.total_speed_bps.saturating_add(dl.speed_bps);
            status.disk_write_bps = status.disk_write_bps.saturating_add(dl.disk_write_bps);
            status.active_connections =
                status.active_connections.saturating_add(dl.active_segments);
            match dl.status {
                s if s.is_active() => status.active_downloads += 1,
                DownloadStatus::Queued => status.queued_downloads += 1,
                DownloadStatus::Paused => status.paused_downloads += 1,
                DownloadStatus::Completed => status.completed_downloads += 1,
                DownloadStatus::Failed => status.failed_downloads += 1,
                _ => {}
            }
        }
        Ok(status)
    }

    pub async fn apply_settings_update(
        &self,
        patch: UpdateSettingsRequest,
    ) -> Result<avatarana_domain::AppSettings, DomainError> {
        let updated = self.db.update_settings(patch).await?;
        self.limiter.set_limit(updated.max_speed_bps);
        let mut ctrl = self.concurrency.lock().await;
        let target = updated.max_concurrent_downloads.max(1);
        if ctrl.max_concurrent != target {
            ctrl.max_concurrent = target;
            ctrl.semaphore = Arc::new(Semaphore::new(target as usize));
        }
        let target_global = updated.max_global_connections.clamp(4, 128);
        if ctrl.max_global_connections != target_global {
            ctrl.max_global_connections = target_global;
            ctrl.global_conn_sem = Arc::new(Semaphore::new(target_global as usize));
        }
        Ok(updated)
    }

    async fn enrich_live(&self, dl: &mut Download) {
        if let Some(handle) = self.active.lock().await.get(&dl.id) {
            apply_handle_metrics(dl, handle);
        }
    }

    fn spawn_download_task(&self, id: DownloadId) {
        let engine = self.clone();
        tokio::spawn(async move {
            if let Err(err) = engine.execute_download(id).await {
                warn!("download task {id} terminated with error: {err}");
            }
        });
    }

    async fn execute_download(&self, id: DownloadId) -> Result<(), DomainError> {
        let cancel = CancellationToken::new();
        let reason = Arc::new(AtomicU8::new(CANCEL_REASON_NONE));
        let live_downloaded = Arc::new(AtomicU64::new(0));
        let live_speed_bps = Arc::new(AtomicU64::new(0));
        let live_average_speed_bps = Arc::new(AtomicU64::new(0));
        let live_peak_speed_bps = Arc::new(AtomicU64::new(0));
        let live_disk_write_bps = Arc::new(AtomicU64::new(0));
        let live_probe_latency_ms = Arc::new(AtomicU64::new(u64::MAX));
        let live_eta_seconds = Arc::new(AtomicU64::new(u64::MAX));
        let live_active_segments = Arc::new(AtomicU32::new(0));

        let handle = ActiveHandle {
            cancel: cancel.clone(),
            reason: Arc::clone(&reason),
            live_downloaded: Arc::clone(&live_downloaded),
            live_speed_bps: Arc::clone(&live_speed_bps),
            live_average_speed_bps: Arc::clone(&live_average_speed_bps),
            live_peak_speed_bps: Arc::clone(&live_peak_speed_bps),
            live_disk_write_bps: Arc::clone(&live_disk_write_bps),
            live_probe_latency_ms: Arc::clone(&live_probe_latency_ms),
            live_eta_seconds: Arc::clone(&live_eta_seconds),
            live_active_segments: Arc::clone(&live_active_segments),
        };

        {
            let mut active = self.active.lock().await;
            if active.contains_key(&id) {
                return Ok(());
            }
            active.insert(id, handle.clone());
        }

        let (heavy_sem, fast_sem, probe_sem, global_conn_sem) = {
            let c = self.concurrency.lock().await;
            (
                Arc::clone(&c.semaphore),
                Arc::clone(&c.fast_lane_sem),
                Arc::clone(&c.probe_sem),
                Arc::clone(&c.global_conn_sem),
            )
        };

        // Fast metadata pre-probe so small files (<= 5 MiB) route directly to the anti-starvation fast lane.
        let (dl_opt, settings) = match (
            self.db.get_download(&id).await,
            self.db.get_settings().await,
        ) {
            (Ok(d), Ok(s)) => (d, s),
            (Err(e), _) | (_, Err(e)) => {
                self.active.lock().await.remove(&id);
                let _ = self.fail_download(id, &e).await;
                return Err(e);
            }
        };
        let Some(dl) = dl_opt else {
            self.active.lock().await.remove(&id);
            return Ok(());
        };

        let pre_probed = if let Ok(url) = validate_download_url(&dl.source_url) {
            let _probe_permit = tokio::select! {
                () = cancel.cancelled() => {
                    self.active.lock().await.remove(&id);
                    return self.handle_cancellation(id, reason.load(Ordering::SeqCst)).await;
                }
                res = probe_sem.acquire() => res.ok(),
            };
            match self
                .probe_with_retries(&dl, &url, settings.max_retries, &cancel)
                .await
            {
                Ok(m) => {
                    live_probe_latency_ms.store(m.probe_latency_ms, Ordering::Relaxed);
                    Some(m)
                }
                Err(e) if cancel.is_cancelled() => {
                    let _ = e;
                    self.active.lock().await.remove(&id);
                    return self
                        .handle_cancellation(id, reason.load(Ordering::SeqCst))
                        .await;
                }
                Err(e) => {
                    self.active.lock().await.remove(&id);
                    self.fail_download(id, &e).await?;
                    return Ok(());
                }
            }
        } else {
            None
        };

        let is_high_prio = self.priority_ids.lock().await.remove(&id);
        let is_small = pre_probed
            .as_ref()
            .and_then(|m| m.total_bytes)
            .map(|b| b <= SMALL_FAST_LANE_MAX_BYTES)
            .unwrap_or(false);
        let target_sem = if is_high_prio || is_small {
            fast_sem
        } else {
            heavy_sem
        };

        let permit = tokio::select! {
            () = cancel.cancelled() => {
                self.active.lock().await.remove(&id);
                return self.handle_cancellation(id, reason.load(Ordering::SeqCst)).await;
            }
            res = target_sem.acquire_owned() => res.map_err(|e| DomainError::Internal(e.to_string()))?,
        };

        let result = self
            .run_download_lifecycle(id, pre_probed, global_conn_sem, &handle)
            .await;

        drop(permit);
        self.active.lock().await.remove(&id);
        self.auto_segment_ids.lock().await.remove(&id);

        if let Err(err) = result {
            self.fail_download(id, &err).await?;
        }

        Ok(())
    }

    async fn run_download_lifecycle(
        &self,
        id: DownloadId,
        pre_probed: Option<ResourceMetadata>,
        global_conn_sem: Arc<Semaphore>,
        handle: &ActiveHandle,
    ) -> Result<(), DomainError> {
        let cancel = &handle.cancel;
        let reason = &handle.reason;

        let mut dl = self
            .db
            .get_download(&id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")))?;

        if cancel.is_cancelled() {
            return self
                .handle_cancellation(id, reason.load(Ordering::SeqCst))
                .await;
        }

        let settings = self.db.get_settings().await?;
        dl.status = dl.status.transition_to(DownloadStatus::Preparing)?;
        dl.updated_at = Utc::now();
        self.db.update_download(&dl).await?;

        let source_url = validate_download_url(&dl.source_url)?;
        let meta = if let Some(m) = pre_probed {
            m
        } else {
            match self
                .probe_with_retries(&dl, &source_url, settings.max_retries, cancel)
                .await
            {
                Ok(m) => m,
                Err(e) if cancel.is_cancelled() => {
                    let _ = e;
                    return self
                        .handle_cancellation(id, reason.load(Ordering::SeqCst))
                        .await;
                }
                Err(e) => return Err(e),
            }
        };
        handle
            .live_probe_latency_ms
            .store(meta.probe_latency_ms, Ordering::Relaxed);

        if cancel.is_cancelled() {
            return self
                .handle_cancellation(id, reason.load(Ordering::SeqCst))
                .await;
        }

        let existing_segments = self.db.list_segments(&id).await?;
        let is_resuming = !existing_segments.is_empty() && dl.temp_path.is_some();

        if is_resuming {
            validate_resume_identity(&dl, &meta)?;
        }

        let safe_name = dl
            .file_name
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| meta.suggested_filename.clone());
        let safe_name = sanitize_filename(&safe_name, "download.bin");

        let categories = self.db.list_categories().await?;
        if dl.category_id.is_none() {
            if let Some(cat) = resolve_category(None, Some(&safe_name), &categories) {
                dl.category_id = Some(cat.id);
            }
        }

        let out_dir = PathBuf::from(&dl.output_dir);
        let temp_path = match dl.temp_path.as_deref() {
            Some(existing) if is_resuming => PathBuf::from(existing),
            _ => temp_part_path(&out_dir, &safe_name, &id)?,
        };

        prepare_temp_file(&temp_path, meta.total_bytes)?;

        let host_key = meta
            .final_url
            .host_str()
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let cached_optimal = {
            let guard = self.host_perf.lock().await;
            guard.get(&host_key).and_then(|e| {
                if e.recorded_at.elapsed() < Duration::from_secs(1800) {
                    Some(e.optimal_connections)
                } else {
                    None
                }
            })
        };

        let is_auto_segments = self.auto_segment_ids.lock().await.contains(&id);
        let initial_conns = if is_auto_segments {
            recommended_initial_connections(
                meta.total_bytes,
                meta.accept_ranges,
                dl.requested_segments,
                settings.min_segment_size_bytes,
                settings.performance_profile,
                settings.auto_optimize_speed,
                cached_optimal,
            )
        } else {
            dl.requested_segments.clamp(1, 32)
        };

        let segments = if is_resuming && meta.accept_ranges {
            existing_segments
        } else {
            if is_resuming && !meta.accept_ranges {
                prepare_temp_file(&temp_path, meta.total_bytes)?;
            }
            let planned = plan_segments(
                id,
                meta.total_bytes,
                meta.accept_ranges,
                initial_conns,
                settings.min_segment_size_bytes,
            );
            self.db.replace_segments(&id, &planned).await?;
            planned
        };

        // Verify optional mirror URLs against primary file identity before pooling them.
        let mut validated_mirrors = Vec::new();
        for raw_mirror in &dl.mirror_urls {
            if let Ok(mirror_url) = validate_download_url(raw_mirror) {
                match self
                    .http
                    .verify_mirror_compatibility(&meta, &mirror_url, &dl.custom_headers)
                    .await
                {
                    Ok(m_meta) => {
                        validated_mirrors.push((m_meta.final_url, m_meta.probe_latency_ms));
                    }
                    Err(err) => {
                        warn!(mirror = %mirror_url, "skipping incompatible mirror: {err}");
                    }
                }
            }
        }
        let mirror_pool = Arc::new(MirrorPool::new(
            meta.final_url.clone(),
            validated_mirrors,
            meta.probe_latency_ms,
        ));

        dl.final_url = Some(meta.final_url.to_string());
        dl.file_name = Some(safe_name.clone());
        dl.temp_path = Some(temp_path.to_string_lossy().to_string());
        dl.total_bytes = meta.total_bytes;
        dl.mime_type = meta.mime_type.clone();
        dl.etag = meta.etag.clone();
        dl.last_modified = meta.last_modified.clone();
        dl.accept_ranges = meta.accept_ranges;
        dl.downloaded_bytes = segments.iter().map(|s| s.downloaded_bytes).sum();
        dl.status = dl.status.transition_to(DownloadStatus::Downloading)?;
        dl.updated_at = Utc::now();
        self.db.update_download(&dl).await?;

        handle
            .live_downloaded
            .store(dl.downloaded_bytes, Ordering::Relaxed);
        handle
            .live_active_segments
            .store(segments.len() as u32, Ordering::Relaxed);

        self.emit(DownloadEvent::Started {
            download_id: id,
            total_bytes: dl.total_bytes,
            accept_ranges: dl.accept_ranges,
            segments: segments.len() as u32,
        });

        let tracker = Arc::new(SegmentProgressTracker::new(&segments));
        let if_range = dl.etag.clone().or_else(|| dl.last_modified.clone());
        let use_ranges = (dl.accept_ranges && segments.len() > 1)
            || (dl.accept_ranges && segments.iter().any(|s| s.downloaded_bytes > 0))
            || (dl.accept_ranges
                && settings.auto_optimize_speed
                && dl.requested_segments > 1
                && meta.total_bytes.is_some_and(|b| b >= 5 * 1024 * 1024));

        let min_steal = adaptive_min_steal_slice(meta.total_bytes, settings.min_segment_size_bytes);
        let max_conns = if is_auto_segments {
            dl.requested_segments
        } else {
            // Respect explicit caller/UI connection cap when pinned manually.
            dl.requested_segments
        };

        let run_ctx = Arc::new(SegmentRunContext::new(
            self.http.clone(),
            meta.final_url.clone(),
            mirror_pool,
            temp_path.clone(),
            if_range,
            dl.custom_headers.clone(),
            use_ranges,
            settings.max_retries,
            max_conns,
            settings.auto_optimize_speed && is_auto_segments,
            min_steal,
            settings.disk_buffer_bytes as usize,
            self.limiter.clone(),
            global_conn_sem,
            cancel.clone(),
            Arc::clone(&tracker),
        ));

        let ticker_cancel = CancellationToken::new();
        let ticker_handle = self.spawn_progress_ticker(
            id,
            dl.total_bytes,
            Arc::clone(&tracker),
            handle.clone(),
            ticker_cancel.clone(),
        );

        let seg_res = run_segments(Arc::clone(&run_ctx), &segments).await;
        ticker_cancel.cancel();
        let _ = ticker_handle.await;

        let total_downloaded = tracker.total_downloaded();
        let final_segments = tracker.snapshot_segments().await;
        if !final_segments.is_empty() {
            let _ = self.db.replace_segments(&id, &final_segments).await;
        }
        let _ = self
            .db
            .update_download_progress(&id, total_downloaded)
            .await;

        if cancel.is_cancelled() && seg_res.is_ok() {
            return self
                .handle_cancellation(id, reason.load(Ordering::SeqCst))
                .await;
        }

        if let Err(err) = seg_res {
            if cancel.is_cancelled() && reason.load(Ordering::SeqCst) != CANCEL_REASON_NONE {
                return self
                    .handle_cancellation(id, reason.load(Ordering::SeqCst))
                    .await;
            }
            return Err(err);
        }

        // Record learned host optimal connection count if download was substantial.
        if !host_key.is_empty() && total_downloaded >= 5 * 1024 * 1024 && use_ranges {
            let learned = run_ctx.learned_optimal_connections().clamp(2, 32);
            let mut guard = self.host_perf.lock().await;
            guard.insert(
                host_key,
                HostPerfEntry {
                    optimal_connections: learned,
                    recorded_at: Instant::now(),
                },
            );
        }

        // Verify and finalize atomically.
        dl = self
            .db
            .get_download(&id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("download {id} not found")))?;
        dl.downloaded_bytes = total_downloaded;
        dl.status = dl.status.transition_to(DownloadStatus::Verifying)?;
        dl.updated_at = Utc::now();
        self.db.update_download(&dl).await?;
        self.emit(DownloadEvent::Verifying { download_id: id });

        let expected_checksum = self
            .db
            .get_checksum(&id)
            .await?
            .and_then(|c| c.expected_value);

        let expected_size = dl.total_bytes;
        let policy = dl.conflict_policy;
        let temp_clone = temp_path.clone();
        let out_clone = out_dir.clone();
        let name_clone = safe_name.clone();
        let finalized = tokio::task::spawn_blocking(move || {
            finalize_download(
                &temp_clone,
                &out_clone,
                &name_clone,
                expected_size,
                expected_checksum.as_deref(),
                policy,
            )
        })
        .await
        .map_err(|e| DomainError::Internal(format!("finalization task failed: {e}")))??;

        let now = Utc::now();
        let checksum_record = DownloadChecksum {
            id: Uuid::new_v4(),
            download_id: id,
            algorithm: "sha256".into(),
            expected_value: None,
            actual_value: Some(finalized.sha256.clone()),
            verified: true,
            verified_at: Some(now),
        };
        self.db.upsert_checksum(&checksum_record).await?;

        dl.downloaded_bytes = finalized.size_bytes;
        dl.total_bytes = Some(finalized.size_bytes);
        dl.output_path = Some(finalized.output_path.to_string_lossy().to_string());
        dl.temp_path = None;
        dl.status = dl.status.transition_to(DownloadStatus::Completed)?;
        dl.updated_at = now;
        dl.completed_at = Some(now);
        self.db.update_download(&dl).await?;

        let _ = self
            .db
            .record_event(
                Some(id),
                "completed",
                &format!(
                    "Completed {} ({} bytes, sha256: {})",
                    safe_name, finalized.size_bytes, finalized.sha256
                ),
                None,
            )
            .await;

        info!(download_id = %id, bytes = finalized.size_bytes, "download completed");
        self.emit(DownloadEvent::Completed {
            download_id: id,
            output_path: dl.output_path.clone().unwrap_or_default(),
            total_bytes: finalized.size_bytes,
            sha256: finalized.sha256,
        });
        Ok(())
    }

    async fn probe_with_retries(
        &self,
        dl: &Download,
        url: &Url,
        max_retries: u32,
        cancel: &CancellationToken,
    ) -> Result<avatarana_http::ResourceMetadata, DomainError> {
        let mut attempt = 0_u32;
        loop {
            match self.http.probe(url, &dl.custom_headers).await {
                Ok(meta) => return Ok(meta),
                Err(err) if err.is_recoverable() && attempt < max_retries => {
                    attempt += 1;
                    self.emit(DownloadEvent::Retrying {
                        download_id: dl.id,
                        attempt,
                        reason: err.to_string(),
                    });
                    let delay = match &err {
                        DomainError::RateLimited {
                            retry_after_secs, ..
                        } => Duration::from_secs((*retry_after_secs).min(15)),
                        _ => Duration::from_millis(
                            300_u64.saturating_mul(1_u64 << (attempt - 1).min(4)),
                        ),
                    };
                    tokio::select! {
                        () = cancel.cancelled() => return Err(err),
                        () = tokio::time::sleep(delay) => {}
                    }
                }
                Err(err) => return Err(err),
            }
        }
    }

    fn spawn_progress_ticker(
        &self,
        id: DownloadId,
        total_bytes: Option<u64>,
        tracker: Arc<SegmentProgressTracker>,
        handle: ActiveHandle,
        ticker_cancel: CancellationToken,
    ) -> tokio::task::JoinHandle<()> {
        let db = self.db.clone();
        let events_tx = self.events_tx.clone();

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(120));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut last_db_flush = Instant::now();
            let started = Instant::now();
            let mut samples: VecDeque<(Instant, u64)> = VecDeque::with_capacity(20);
            let initial_bytes = tracker.total_live_downloaded();
            samples.push_back((started, initial_bytes));

            loop {
                tokio::select! {
                    () = ticker_cancel.cancelled() => break,
                    _ = interval.tick() => {}
                }

                let now = Instant::now();
                let current_live_bytes = tracker.total_live_downloaded();
                let current_durable_bytes = tracker.total_downloaded();
                samples.push_back((now, current_live_bytes));
                while samples.len() > 2
                    && now.duration_since(samples.front().unwrap().0) > Duration::from_secs(2)
                {
                    samples.pop_front();
                }

                let speed_bps = if let (Some(first), Some(last)) = (samples.front(), samples.back())
                {
                    let dt = last.0.duration_since(first.0).as_secs_f64();
                    if dt > 0.05 && last.1 >= first.1 {
                        ((last.1 - first.1) as f64 / dt) as u64
                    } else {
                        0
                    }
                } else {
                    0
                };

                let total_dt = now.duration_since(started).as_secs_f64().max(0.05);
                let avg_bps =
                    ((current_live_bytes.saturating_sub(initial_bytes) as f64) / total_dt) as u64;
                let disk_bps = tracker.disk_write_bps();

                let eta_seconds = total_bytes.and_then(|total| {
                    if speed_bps > 0 && total > current_live_bytes {
                        Some((total - current_live_bytes) / speed_bps)
                    } else {
                        None
                    }
                });

                let active_segs = tracker.active_segment_count_sync();

                handle
                    .live_downloaded
                    .store(current_live_bytes, Ordering::Relaxed);
                handle.live_speed_bps.store(speed_bps, Ordering::Relaxed);
                handle
                    .live_average_speed_bps
                    .store(avg_bps, Ordering::Relaxed);
                let prev_peak = handle.live_peak_speed_bps.load(Ordering::Relaxed);
                if speed_bps > prev_peak {
                    handle
                        .live_peak_speed_bps
                        .store(speed_bps, Ordering::Relaxed);
                }
                handle
                    .live_disk_write_bps
                    .store(disk_bps, Ordering::Relaxed);
                handle
                    .live_eta_seconds
                    .store(eta_seconds.unwrap_or(u64::MAX), Ordering::Relaxed);
                handle
                    .live_active_segments
                    .store(active_segs, Ordering::Relaxed);

                let _ = events_tx.send(DownloadEvent::Progress {
                    download_id: id,
                    downloaded_bytes: current_live_bytes,
                    total_bytes,
                    speed_bps,
                    eta_seconds,
                    active_segments: active_segs,
                });

                // Persist checkpoint to SQLite only once per second to eliminate lock contention on hot transfers.
                if now.duration_since(last_db_flush) >= Duration::from_secs(1) {
                    last_db_flush = now;
                    let _ = db
                        .update_download_progress(&id, current_durable_bytes)
                        .await;
                    let snap = tracker.snapshot_segments_sync();
                    if !snap.is_empty() {
                        let _ = db.replace_segments(&id, &snap).await;
                    }
                }
            }
        })
    }

    async fn handle_cancellation(&self, id: DownloadId, code: u8) -> Result<(), DomainError> {
        let Some(mut dl) = self.db.get_download(&id).await? else {
            return Ok(());
        };
        if code == CANCEL_REASON_CANCEL {
            if let Some(ref tp) = dl.temp_path {
                let _ = remove_file_if_exists(Path::new(tp));
            }
            dl.status = DownloadStatus::Cancelled;
            dl.updated_at = Utc::now();
            self.db.update_download(&dl).await?;
            let _ = self
                .db
                .record_event(Some(id), "cancelled", "Download cancelled by user", None)
                .await;
            self.emit(DownloadEvent::Cancelled { download_id: id });
        } else {
            dl.status = DownloadStatus::Paused;
            dl.updated_at = Utc::now();
            self.db.update_download(&dl).await?;
            let _ = self
                .db
                .record_event(Some(id), "paused", "Download paused", None)
                .await;
            self.emit(DownloadEvent::Paused { download_id: id });
        }
        Ok(())
    }

    async fn fail_download(&self, id: DownloadId, err: &DomainError) -> Result<(), DomainError> {
        let Some(mut dl) = self.db.get_download(&id).await? else {
            return Ok(());
        };
        if dl.status == DownloadStatus::Completed || dl.status == DownloadStatus::Cancelled {
            return Ok(());
        }
        dl.status = DownloadStatus::Failed;
        dl.error_code = Some(err.code().to_string());
        dl.error_message = Some(err.to_string());
        dl.updated_at = Utc::now();
        self.db.update_download(&dl).await?;
        let _ = self
            .db
            .record_event(Some(id), "failed", &err.to_string(), None)
            .await;
        self.emit(DownloadEvent::Failed {
            download_id: id,
            error_code: err.code().to_string(),
            error_message: err.to_string(),
        });
        Ok(())
    }
}

fn apply_handle_metrics(dl: &mut Download, handle: &ActiveHandle) {
    let live = handle.live_downloaded.load(Ordering::Relaxed);
    if live > dl.downloaded_bytes {
        dl.downloaded_bytes = live;
    }
    dl.speed_bps = handle.live_speed_bps.load(Ordering::Relaxed);
    dl.average_speed_bps = handle.live_average_speed_bps.load(Ordering::Relaxed);
    dl.peak_speed_bps = handle.live_peak_speed_bps.load(Ordering::Relaxed);
    dl.disk_write_bps = handle.live_disk_write_bps.load(Ordering::Relaxed);
    let rtt = handle.live_probe_latency_ms.load(Ordering::Relaxed);
    dl.probe_latency_ms = if rtt == u64::MAX { None } else { Some(rtt) };
    let eta = handle.live_eta_seconds.load(Ordering::Relaxed);
    dl.eta_seconds = if eta == u64::MAX { None } else { Some(eta) };
    dl.active_segments = handle.live_active_segments.load(Ordering::Relaxed);
}

#[cfg(target_os = "windows")]
fn sample_process_memory_bytes() -> u64 {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }
    unsafe {
        let mut mem = ProcessMemoryCounters {
            cb: core::mem::size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut mem, mem.cb) != 0 {
            mem.working_set_size as u64
        } else {
            0
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn sample_process_memory_bytes() -> u64 {
    0
}

fn validate_resume_identity(
    dl: &Download,
    meta: &avatarana_http::ResourceMetadata,
) -> Result<(), DomainError> {
    if let (Some(prev), Some(curr)) = (&dl.etag, &meta.etag) {
        if prev != curr {
            return Err(DomainError::ValidatorMismatch(format!(
                "ETag changed from '{prev}' to '{curr}'"
            )));
        }
    }
    if let (Some(prev), Some(curr)) = (&dl.last_modified, &meta.last_modified) {
        if prev != curr {
            return Err(DomainError::ValidatorMismatch(format!(
                "Last-Modified changed from '{prev}' to '{curr}'"
            )));
        }
    }
    if let (Some(prev), Some(curr)) = (dl.total_bytes, meta.total_bytes) {
        if prev != curr {
            return Err(DomainError::ValidatorMismatch(format!(
                "Content-Length changed from {prev} to {curr}"
            )));
        }
    }
    Ok(())
}

fn infer_filename_from_url(url: &Url) -> Option<String> {
    let seg = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .filter(|s| !s.is_empty())?;
    Some(sanitize_filename(seg, "download.bin"))
}

fn resolve_category(
    requested: Option<&str>,
    file_name: Option<&str>,
    categories: &[Category],
) -> Option<Category> {
    if let Some(req_id) = requested {
        if let Some(found) = categories.iter().find(|c| {
            c.id == req_id
                || c.slug.eq_ignore_ascii_case(req_id)
                || c.name.eq_ignore_ascii_case(req_id)
        }) {
            return Some(found.clone());
        }
    }

    if let Some(name) = file_name {
        if let Some((_, ext)) = name.rsplit_once('.') {
            let ext_lower = ext.to_ascii_lowercase();
            if let Some(matched) = categories
                .iter()
                .find(|c| c.extensions.iter().any(|e| e == &ext_lower))
            {
                return Some(matched.clone());
            }
        }
    }

    categories.iter().find(|c| c.slug == "other").cloned()
}
