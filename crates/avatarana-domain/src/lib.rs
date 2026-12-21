use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;
use uuid::Uuid;

/// Stable identifier for a download job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DownloadId(pub Uuid);

impl DownloadId {
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for DownloadId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for DownloadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::str::FromStr for DownloadId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uuid::parse_str(s).map(Self)
    }
}

/// Explicit lifecycle states for a download job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Created,
    Queued,
    Preparing,
    Downloading,
    Paused,
    Verifying,
    Completed,
    Retrying,
    Failed,
    Cancelled,
}

impl DownloadStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Queued => "queued",
            Self::Preparing => "preparing",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Verifying => "verifying",
            Self::Completed => "completed",
            Self::Retrying => "retrying",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "created" => Ok(Self::Created),
            "queued" => Ok(Self::Queued),
            "preparing" => Ok(Self::Preparing),
            "downloading" => Ok(Self::Downloading),
            "paused" => Ok(Self::Paused),
            "verifying" => Ok(Self::Verifying),
            "completed" => Ok(Self::Completed),
            "retrying" => Ok(Self::Retrying),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            other => Err(DomainError::InvalidState(format!(
                "unknown download status: {other}"
            ))),
        }
    }

    #[must_use]
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Preparing | Self::Downloading | Self::Verifying | Self::Retrying
        )
    }

    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    /// Validates allowed state transitions per the lifecycle state machine.
    #[must_use]
    pub fn can_transition_to(self, next: Self) -> bool {
        if self == next {
            return true;
        }
        match self {
            Self::Created => matches!(next, Self::Queued | Self::Cancelled | Self::Failed),
            Self::Queued => matches!(
                next,
                Self::Preparing | Self::Paused | Self::Cancelled | Self::Failed
            ),
            Self::Preparing => matches!(
                next,
                Self::Downloading
                    | Self::Paused
                    | Self::Retrying
                    | Self::Failed
                    | Self::Cancelled
                    | Self::Completed
            ),
            Self::Downloading => matches!(
                next,
                Self::Paused | Self::Verifying | Self::Retrying | Self::Failed | Self::Cancelled
            ),
            Self::Paused => matches!(next, Self::Queued | Self::Preparing | Self::Cancelled),
            Self::Verifying => matches!(
                next,
                Self::Completed | Self::Failed | Self::Cancelled | Self::Paused
            ),
            Self::Retrying => matches!(
                next,
                Self::Queued | Self::Preparing | Self::Paused | Self::Failed | Self::Cancelled
            ),
            Self::Failed => matches!(next, Self::Queued | Self::Cancelled),
            Self::Cancelled => matches!(next, Self::Queued),
            Self::Completed => false,
        }
    }

    pub fn transition_to(self, next: Self) -> Result<Self, DomainError> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(DomainError::InvalidTransition {
                from: self.as_str().to_string(),
                to: next.as_str().to_string(),
            })
        }
    }
}

impl fmt::Display for DownloadStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Lifecycle state for an individual byte-range segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentStatus {
    Pending,
    Downloading,
    Paused,
    Completed,
    Failed,
}

impl SegmentStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "pending" => Ok(Self::Pending),
            "downloading" => Ok(Self::Downloading),
            "paused" => Ok(Self::Paused),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            other => Err(DomainError::InvalidState(format!(
                "unknown segment status: {other}"
            ))),
        }
    }
}

/// Strategy when destination file already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    Rename,
    Overwrite,
    Skip,
    Fail,
}

impl ConflictPolicy {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rename => "rename",
            Self::Overwrite => "overwrite",
            Self::Skip => "skip",
            Self::Fail => "fail",
        }
    }

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "rename" => Ok(Self::Rename),
            "overwrite" => Ok(Self::Overwrite),
            "skip" => Ok(Self::Skip),
            "fail" => Ok(Self::Fail),
            other => Err(DomainError::Validation(format!(
                "unknown conflict policy: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    Conservative,
    #[default]
    Balanced,
    Aggressive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: DownloadId,
    pub source_url: String,
    pub final_url: Option<String>,
    pub file_name: Option<String>,
    pub output_dir: String,
    pub output_path: Option<String>,
    pub temp_path: Option<String>,
    pub category_id: Option<String>,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bps: u64,
    #[serde(default)]
    pub average_speed_bps: u64,
    #[serde(default)]
    pub peak_speed_bps: u64,
    #[serde(default)]
    pub disk_write_bps: u64,
    #[serde(default)]
    pub probe_latency_ms: Option<u64>,
    pub eta_seconds: Option<u64>,
    pub status: DownloadStatus,
    pub mime_type: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub accept_ranges: bool,
    pub conflict_policy: ConflictPolicy,
    pub requested_segments: u32,
    pub active_segments: u32,
    #[serde(default)]
    pub mirror_urls: Vec<String>,
    pub custom_headers: Vec<(String, String)>,
    pub retry_count: u32,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSegment {
    pub id: Uuid,
    pub download_id: DownloadId,
    pub segment_index: u32,
    /// Inclusive start offset.
    pub start_byte: u64,
    /// Inclusive end offset, or `None` when total content length is unknown.
    pub end_byte: Option<u64>,
    pub downloaded_bytes: u64,
    pub status: SegmentStatus,
    pub updated_at: DateTime<Utc>,
}

impl DownloadSegment {
    #[must_use]
    pub fn expected_len(&self) -> Option<u64> {
        self.end_byte
            .map(|end| end.saturating_sub(self.start_byte) + 1)
    }

    #[must_use]
    pub fn next_byte(&self) -> u64 {
        self.start_byte.saturating_add(self.downloaded_bytes)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadChecksum {
    pub id: Uuid,
    pub download_id: DownloadId,
    pub algorithm: String,
    pub expected_value: Option<String>,
    pub actual_value: Option<String>,
    pub verified: bool,
    pub verified_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEventRecord {
    pub id: Uuid,
    pub download_id: Option<DownloadId>,
    pub event_type: String,
    pub message: String,
    pub details_json: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadDetail {
    pub download: Download,
    pub segments: Vec<DownloadSegment>,
    pub checksum: Option<DownloadChecksum>,
    pub events: Vec<DownloadEventRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub default_dir: String,
    pub extensions: Vec<String>,
    pub is_system: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub max_concurrent: u32,
    pub schedule_start: Option<String>,
    pub schedule_stop: Option<String>,
    pub ordering_policy: String,
    pub speed_limit_bps: u64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub id: String,
    pub queue_id: String,
    pub download_id: DownloadId,
    pub position: i64,
    pub added_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueDetail {
    pub queue: Queue,
    pub items: Vec<QueueItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateQueueRequest {
    pub name: String,
    pub max_concurrent: Option<u32>,
    pub schedule_start: Option<String>,
    pub schedule_stop: Option<String>,
    pub ordering_policy: Option<String>,
    pub speed_limit_bps: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateQueueRequest {
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub max_concurrent: Option<u32>,
    pub schedule_start: Option<Option<String>>,
    pub schedule_stop: Option<Option<String>>,
    pub ordering_policy: Option<String>,
    pub speed_limit_bps: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaProtocol {
    Direct,
    Hls,
    Dash,
}

impl MediaProtocol {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Hls => "hls",
            Self::Dash => "dash",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw {
            "direct" => Ok(Self::Direct),
            "hls" => Ok(Self::Hls),
            "dash" => Ok(Self::Dash),
            other => Err(DomainError::Validation(format!(
                "unknown media protocol: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormat {
    pub format_id: String,
    pub label: String,
    pub mime_type: Option<String>,
    pub codecs: Option<String>,
    pub resolution: Option<String>,
    pub bandwidth_bps: Option<u64>,
    pub stream_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaAsset {
    pub id: Uuid,
    pub source_page_url: String,
    pub media_url: String,
    pub title: Option<String>,
    pub protocol: MediaProtocol,
    pub mime_type: Option<String>,
    pub formats: Vec<MediaFormat>,
    pub is_drm_protected: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeMediaRequest {
    pub url: String,
    pub source_page_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadMediaRequest {
    pub asset_id: Uuid,
    pub format_id: Option<String>,
    pub file_name: Option<String>,
    pub output_dir: Option<String>,
    #[serde(default)]
    pub clip_start: Option<String>,
    #[serde(default)]
    pub clip_end: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrawlStatus {
    Running,
    Completed,
    Cancelled,
    Failed,
}

impl CrawlStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw {
            "running" => Ok(Self::Running),
            "completed" => Ok(Self::Completed),
            "cancelled" => Ok(Self::Cancelled),
            "failed" => Ok(Self::Failed),
            other => Err(DomainError::InvalidState(format!(
                "unknown crawl status: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrawlJob {
    pub id: Uuid,
    pub root_url: String,
    pub allowed_domains: Vec<String>,
    pub max_depth: u32,
    pub max_pages: u32,
    pub extensions: Vec<String>,
    pub url_pattern: Option<String>,
    pub crawl_delay_ms: u64,
    pub respect_robots: bool,
    pub status: CrawlStatus,
    pub pages_visited: u32,
    pub resources_found: u32,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrawlUrlRecord {
    pub id: Uuid,
    pub crawl_job_id: Uuid,
    pub normalized_url: String,
    pub raw_url: String,
    pub depth: u32,
    pub kind: String,
    pub mime_type: Option<String>,
    pub content_length: Option<u64>,
    pub status: String,
    pub error_message: Option<String>,
    pub queued_download_id: Option<DownloadId>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrawlDetail {
    pub job: CrawlJob,
    pub urls: Vec<CrawlUrlRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartCrawlRequest {
    pub root_url: String,
    pub allowed_domains: Option<Vec<String>>,
    pub max_depth: Option<u32>,
    pub max_pages: Option<u32>,
    pub extensions: Option<Vec<String>>,
    pub url_pattern: Option<String>,
    pub crawl_delay_ms: Option<u64>,
    pub respect_robots: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TorrentStatus {
    Queued,
    Downloading,
    Seeding,
    Paused,
    Completed,
    Failed,
}

impl TorrentStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Seeding => "seeding",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw {
            "queued" => Ok(Self::Queued),
            "downloading" => Ok(Self::Downloading),
            "seeding" => Ok(Self::Seeding),
            "paused" => Ok(Self::Paused),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            other => Err(DomainError::InvalidState(format!(
                "unknown torrent status: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFileEntry {
    pub path: String,
    pub length: u64,
    pub offset: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentJob {
    pub id: Uuid,
    pub info_hash: String,
    pub name: String,
    pub source_uri: String,
    pub output_dir: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub download_speed_bps: u64,
    pub upload_speed_bps: u64,
    pub download_limit_bps: u64,
    pub upload_limit_bps: u64,
    pub piece_count: u32,
    pub pieces_completed: u32,
    pub peers_connected: u32,
    pub trackers: Vec<String>,
    pub files: Vec<TorrentFileEntry>,
    pub sequential: bool,
    pub status: TorrentStatus,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddTorrentRequest {
    pub torrent_path_or_magnet: String,
    pub output_dir: Option<String>,
    pub sequential: Option<bool>,
    pub download_limit_bps: Option<u64>,
    pub upload_limit_bps: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTorrentLimitsRequest {
    pub download_limit_bps: Option<u64>,
    pub upload_limit_bps: Option<u64>,
    pub sequential: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiScope {
    ReadDownloads,
    ManageDownloads,
    ManageQueues,
    ReadEvents,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiTokenRecord {
    pub id: Uuid,
    pub name: String,
    pub token_prefix: String,
    pub scopes: Vec<ApiScope>,
    pub revoked: bool,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedApiToken {
    pub token: ApiTokenRecord,
    pub plaintext_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateApiTokenRequest {
    pub name: String,
    pub scopes: Vec<ApiScope>,
    pub expires_in_days: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityAuditRecord {
    pub id: Uuid,
    pub actor: String,
    pub action: String,
    pub resource: String,
    pub outcome: String,
    pub details: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginCapability {
    ReadDownloadMetadata,
    HandleLifecycleEvents,
    SuggestFilename,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    pub api_version: u32,
    pub description: String,
    pub capabilities: Vec<PluginCapability>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginRecord {
    pub id: Uuid,
    pub name: String,
    pub version: String,
    pub api_version: u32,
    pub description: String,
    pub wasm_path: String,
    pub sha256: String,
    pub capabilities: Vec<PluginCapability>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPluginRequest {
    pub manifest: PluginManifest,
    pub wasm_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginHookResult {
    pub plugin_id: Uuid,
    pub api_version: u32,
    pub hook: String,
    pub output_code: i32,
}

fn default_true() -> bool {
    true
}

fn default_max_global_connections() -> u32 {
    64
}

fn default_disk_buffer_bytes() -> u64 {
    512 * 1024
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub default_output_dir: String,
    pub max_concurrent_downloads: u32,
    pub default_segments: u32,
    pub min_segment_size_bytes: u64,
    pub max_speed_bps: u64,
    pub conflict_policy: ConflictPolicy,
    pub auto_resume_on_startup: bool,
    pub max_retries: u32,
    #[serde(default = "default_true")]
    pub auto_optimize_speed: bool,
    #[serde(default = "default_max_global_connections")]
    pub max_global_connections: u32,
    #[serde(default = "default_disk_buffer_bytes")]
    pub disk_buffer_bytes: u64,
    #[serde(default)]
    pub performance_profile: PerformanceProfile,
    #[serde(default = "default_true")]
    pub show_mini_window: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            default_output_dir: String::new(),
            max_concurrent_downloads: 4,
            default_segments: 16,
            min_segment_size_bytes: 512 * 1024,
            max_speed_bps: 0,
            conflict_policy: ConflictPolicy::Rename,
            auto_resume_on_startup: false,
            max_retries: 4,
            auto_optimize_speed: true,
            max_global_connections: 64,
            disk_buffer_bytes: 512 * 1024,
            performance_profile: PerformanceProfile::Balanced,
            show_mini_window: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDownloadRequest {
    pub url: String,
    pub file_name: Option<String>,
    pub output_dir: Option<String>,
    pub category_id: Option<String>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub requested_segments: Option<u32>,
    pub expected_sha256: Option<String>,
    pub custom_headers: Option<Vec<(String, String)>>,
    pub start_immediately: Option<bool>,
    #[serde(default)]
    pub mirror_urls: Option<Vec<String>>,
    #[serde(default)]
    pub priority: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateCategoryRequest {
    pub name: String,
    pub default_dir: Option<String>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettingsRequest {
    pub default_output_dir: Option<String>,
    pub max_concurrent_downloads: Option<u32>,
    pub default_segments: Option<u32>,
    pub min_segment_size_bytes: Option<u64>,
    pub max_speed_bps: Option<u64>,
    pub conflict_policy: Option<ConflictPolicy>,
    pub auto_resume_on_startup: Option<bool>,
    pub max_retries: Option<u32>,
    pub auto_optimize_speed: Option<bool>,
    pub max_global_connections: Option<u32>,
    pub disk_buffer_bytes: Option<u64>,
    pub performance_profile: Option<PerformanceProfile>,
    pub show_mini_window: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadFilter {
    pub status: Option<DownloadStatus>,
    pub category_id: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationStatus {
    pub total_downloads: u64,
    pub active_downloads: u64,
    pub queued_downloads: u64,
    pub paused_downloads: u64,
    pub completed_downloads: u64,
    pub failed_downloads: u64,
    pub total_speed_bps: u64,
    pub total_downloaded_bytes: u64,
    #[serde(default)]
    pub disk_write_bps: u64,
    #[serde(default)]
    pub active_connections: u32,
    #[serde(default)]
    pub process_cpu_percent: f32,
    #[serde(default)]
    pub process_memory_bytes: u64,
}

/// Typed live application events emitted to CLI subscribers and Tauri UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DownloadEvent {
    Created {
        download_id: DownloadId,
    },
    Queued {
        download_id: DownloadId,
    },
    Started {
        download_id: DownloadId,
        total_bytes: Option<u64>,
        accept_ranges: bool,
        segments: u32,
    },
    Progress {
        download_id: DownloadId,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        speed_bps: u64,
        eta_seconds: Option<u64>,
        active_segments: u32,
    },
    Paused {
        download_id: DownloadId,
    },
    Retrying {
        download_id: DownloadId,
        attempt: u32,
        reason: String,
    },
    Verifying {
        download_id: DownloadId,
    },
    Completed {
        download_id: DownloadId,
        output_path: String,
        total_bytes: u64,
        sha256: String,
    },
    Failed {
        download_id: DownloadId,
        error_code: String,
        error_message: String,
    },
    Cancelled {
        download_id: DownloadId,
    },
    Removed {
        download_id: DownloadId,
    },
    QueueUpdated {
        queue_id: String,
        enabled: bool,
    },
    CrawlerProgress {
        crawl_job_id: Uuid,
        pages_visited: u32,
        resources_found: u32,
        status: CrawlStatus,
    },
    TorrentProgress {
        torrent_id: Uuid,
        downloaded_bytes: u64,
        total_bytes: u64,
        download_speed_bps: u64,
        pieces_completed: u32,
        piece_count: u32,
        peers_connected: u32,
        status: TorrentStatus,
    },
    ApplicationWarning {
        message: String,
    },
}

/// Structured domain & operational errors across all Avatarana crates.
#[derive(Debug, Error)]
pub enum DomainError {
    #[error("validation error: {0}")]
    Validation(String),

    #[error("security violation: {0}")]
    Security(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("invalid download state: {0}")]
    InvalidState(String),

    #[error("invalid status transition from '{from}' to '{to}'")]
    InvalidTransition { from: String, to: String },

    #[error("file conflict at '{0}'")]
    FileConflict(String),

    #[error("remote resource changed before resume: {0}")]
    ValidatorMismatch(String),

    #[error("server does not support byte ranges")]
    RangeNotSupported,

    #[error("recoverable network error: {0}")]
    RecoverableNetwork(String),

    #[error("rate limited (retry after {retry_after_secs}s): {message}")]
    RateLimited {
        retry_after_secs: u64,
        message: String,
    },

    #[error("permanent network error ({status}): {message}")]
    PermanentHttp { status: u16, message: String },

    #[error("verification failed: {0}")]
    VerificationFailed(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("database error: {0}")]
    Database(String),

    #[error("internal error: {0}")]
    Internal(String),
}

impl DomainError {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Validation(_) => "VALIDATION_ERROR",
            Self::Security(_) => "SECURITY_VIOLATION",
            Self::NotFound(_) => "NOT_FOUND",
            Self::InvalidState(_) => "INVALID_STATE",
            Self::InvalidTransition { .. } => "INVALID_TRANSITION",
            Self::FileConflict(_) => "FILE_CONFLICT",
            Self::ValidatorMismatch(_) => "VALIDATOR_MISMATCH",
            Self::RangeNotSupported => "RANGE_NOT_SUPPORTED",
            Self::RecoverableNetwork(_) => "RECOVERABLE_NETWORK",
            Self::RateLimited { .. } => "RATE_LIMITED",
            Self::PermanentHttp { .. } => "PERMANENT_HTTP",
            Self::VerificationFailed(_) => "VERIFICATION_FAILED",
            Self::Storage(_) => "STORAGE_ERROR",
            Self::Database(_) => "DATABASE_ERROR",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }

    #[must_use]
    pub fn is_recoverable(&self) -> bool {
        matches!(self, Self::RecoverableNetwork(_) | Self::RateLimited { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_download_state_machine() {
        assert!(DownloadStatus::Created.can_transition_to(DownloadStatus::Queued));
        assert!(DownloadStatus::Queued.can_transition_to(DownloadStatus::Preparing));
        assert!(DownloadStatus::Preparing.can_transition_to(DownloadStatus::Downloading));
        assert!(DownloadStatus::Downloading.can_transition_to(DownloadStatus::Paused));
        assert!(DownloadStatus::Paused.can_transition_to(DownloadStatus::Preparing));
        assert!(DownloadStatus::Downloading.can_transition_to(DownloadStatus::Verifying));
        assert!(DownloadStatus::Verifying.can_transition_to(DownloadStatus::Completed));

        // Completed cannot silently transition back to downloading.
        assert!(!DownloadStatus::Completed.can_transition_to(DownloadStatus::Downloading));
        assert!(!DownloadStatus::Completed.can_transition_to(DownloadStatus::Queued));
        assert!(DownloadStatus::Completed
            .transition_to(DownloadStatus::Downloading)
            .is_err());

        // Failed / Cancelled can only re-queue or cancel.
        assert!(DownloadStatus::Failed.can_transition_to(DownloadStatus::Queued));
        assert!(!DownloadStatus::Failed.can_transition_to(DownloadStatus::Completed));
    }
}
