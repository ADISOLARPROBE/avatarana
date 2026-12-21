export type DownloadStatus =
  | "created"
  | "queued"
  | "preparing"
  | "downloading"
  | "paused"
  | "verifying"
  | "completed"
  | "retrying"
  | "failed"
  | "cancelled";

export type SegmentStatus =
  | "pending"
  | "downloading"
  | "paused"
  | "completed"
  | "failed";

export type ConflictPolicy = "rename" | "overwrite" | "skip" | "fail";
export type PerformanceProfile = "conservative" | "balanced" | "aggressive";

export interface Download {
  id: string;
  sourceUrl: string;
  finalUrl: string | null;
  fileName: string | null;
  outputDir: string;
  outputPath: string | null;
  tempPath: string | null;
  categoryId: string | null;
  totalBytes: number | null;
  downloadedBytes: number;
  speedBps: number;
  averageSpeedBps?: number;
  peakSpeedBps?: number;
  diskWriteBps?: number;
  probeLatencyMs?: number | null;
  etaSeconds: number | null;
  status: DownloadStatus;
  mimeType: string | null;
  etag: string | null;
  lastModified: string | null;
  acceptRanges: boolean;
  conflictPolicy: ConflictPolicy;
  requestedSegments: number;
  activeSegments: number;
  mirrorUrls?: string[];
  customHeaders: [string, string][];
  retryCount: number;
  errorCode: string | null;
  errorMessage: string | null;
  createdAt: string;
  updatedAt: string;
  completedAt: string | null;
}

export interface DownloadSegment {
  id: string;
  downloadId: string;
  segmentIndex: number;
  startByte: number;
  endByte: number | null;
  downloadedBytes: number;
  status: SegmentStatus;
  updatedAt: string;
}

export interface DownloadChecksum {
  id: string;
  downloadId: string;
  algorithm: string;
  expectedValue: string | null;
  actualValue: string | null;
  verified: boolean;
  verifiedAt: string | null;
}

export interface DownloadEventRecord {
  id: string;
  downloadId: string | null;
  eventType: string;
  message: string;
  detailsJson: string | null;
  createdAt: string;
}

export interface DownloadDetail {
  download: Download;
  segments: DownloadSegment[];
  checksum: DownloadChecksum | null;
  events: DownloadEventRecord[];
}

export interface Category {
  id: string;
  name: string;
  slug: string;
  defaultDir: string;
  extensions: string[];
  isSystem: boolean;
  createdAt: string;
}

export interface Queue {
  id: string;
  name: string;
  enabled: boolean;
  maxConcurrent: number;
  scheduleStart: string | null;
  scheduleStop: string | null;
  orderingPolicy: string;
  speedLimitBps: number;
  createdAt: string;
}

export interface CreateQueueRequest {
  name: string;
  maxConcurrent?: number;
  scheduleStart?: string;
  scheduleStop?: string;
  orderingPolicy?: string;
  speedLimitBps?: number;
}

export type MediaProtocol = "direct" | "hls" | "dash";

export interface MediaFormat {
  formatId: string;
  label: string;
  mimeType: string | null;
  codecs: string | null;
  resolution: string | null;
  bandwidthBps: number | null;
  streamUrl: string;
}

export interface MediaAsset {
  id: string;
  sourcePageUrl: string;
  mediaUrl: string;
  title: string | null;
  protocol: MediaProtocol;
  mimeType: string | null;
  formats: MediaFormat[];
  isDrmProtected: boolean;
  createdAt: string;
}

export interface CrawlJob {
  id: string;
  rootUrl: string;
  allowedDomains: string[];
  maxDepth: number;
  maxPages: number;
  extensions: string[];
  urlPattern: string | null;
  crawlDelayMs: number;
  respectRobots: boolean;
  status: "running" | "completed" | "cancelled" | "failed";
  pagesVisited: number;
  resourcesFound: number;
  errorMessage: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface CrawlUrlRecord {
  id: string;
  crawlJobId: string;
  normalizedUrl: string;
  rawUrl: string;
  depth: number;
  kind: string;
  mimeType: string | null;
  contentLength: number | null;
  status: string;
  errorMessage: string | null;
  queuedDownloadId: string | null;
  createdAt: string;
}

export interface CrawlDetail {
  job: CrawlJob;
  urls: CrawlUrlRecord[];
}

export interface StartCrawlRequest {
  rootUrl: string;
  allowedDomains?: string[];
  maxDepth?: number;
  maxPages?: number;
  extensions?: string[];
  urlPattern?: string;
  crawlDelayMs?: number;
  respectRobots?: boolean;
}

export type TorrentStatus =
  | "queued"
  | "downloading"
  | "seeding"
  | "paused"
  | "completed"
  | "failed";

export interface TorrentFileEntry {
  path: string;
  length: number;
  offset: number;
}

export interface TorrentJob {
  id: string;
  infoHash: string;
  name: string;
  sourceUri: string;
  outputDir: string;
  totalBytes: number;
  downloadedBytes: number;
  uploadedBytes: number;
  downloadSpeedBps: number;
  uploadSpeedBps: number;
  downloadLimitBps: number;
  uploadLimitBps: number;
  pieceCount: number;
  piecesCompleted: number;
  peersConnected: number;
  trackers: string[];
  files: TorrentFileEntry[];
  sequential: boolean;
  status: TorrentStatus;
  errorMessage: string | null;
  createdAt: string;
  updatedAt: string;
}

export type ApiScope =
  | "read_downloads"
  | "manage_downloads"
  | "manage_queues"
  | "read_events";

export interface ApiTokenRecord {
  id: string;
  name: string;
  tokenPrefix: string;
  scopes: ApiScope[];
  revoked: boolean;
  expiresAt: string | null;
  lastUsedAt: string | null;
  createdAt: string;
}

export interface CreatedApiToken {
  token: ApiTokenRecord;
  plaintextToken: string;
}

export interface SecurityAuditRecord {
  id: string;
  actor: string;
  action: string;
  resource: string;
  outcome: string;
  details: string | null;
  createdAt: string;
}

export type PluginCapability =
  | "read_download_metadata"
  | "handle_lifecycle_events"
  | "suggest_filename";

export interface PluginRecord {
  id: string;
  name: string;
  version: string;
  apiVersion: number;
  description: string;
  wasmPath: string;
  sha256: string;
  capabilities: PluginCapability[];
  enabled: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface AppSettings {
  defaultOutputDir: string;
  maxConcurrentDownloads: number;
  defaultSegments: number;
  minSegmentSizeBytes: number;
  maxSpeedBps: number;
  conflictPolicy: ConflictPolicy;
  autoResumeOnStartup: boolean;
  maxRetries: number;
  autoOptimizeSpeed: boolean;
  maxGlobalConnections: number;
  diskBufferBytes: number;
  performanceProfile: PerformanceProfile;
  showMiniWindow: boolean;

  // General
  startMinimized: boolean;
  closeToTray: boolean;
  themeAccent: string;
  portableMode: boolean;
  rememberWindowPosition: boolean;
  confirmExitWhenActive: boolean;

  // Connection & Speed
  snailModeEnabled: boolean;
  snailModeSpeedBps: number;
  retryIntervalSecs: number;
  connectTimeoutSecs: number;
  readTimeoutSecs: number;
  customUserAgent: string;
  perServerMaxConnections: number;
  preferIpv4: boolean;

  // Files & Folders
  tempDownloadDir: string;
  preallocateFiles: boolean;
  preserveServerTimestamps: boolean;
  autoCleanupIncomplete: boolean;
  customNamingTemplate: string;
  diskSpaceWarningMb: number;
  autoOrganizeByCategory: boolean;

  // Browser Integration
  browserBridgeEnabled: boolean;
  autoInterceptDownloads: boolean;
  interceptExtensions: string;
  interceptMinSizeKb: number;
  domainAllowlist: string;
  domainBlocklist: string;
  modifierKeyBypass: boolean;
  browserNativeFallback: boolean;

  // Proxy & Network
  proxyMode: string;
  proxyUrl: string;
  networkInterface: string;
  dnsServer: string;

  // Automation
  postQueueAction: string;
  autoExtractArchives: boolean;
  deleteArchiveAfterExtract: boolean;
  autoVerifyChecksum: boolean;
  postDownloadScript: string;
  antivirusCommand: string;

  // Scheduler & Night Mode
  nightModeEnabled: boolean;
  nightModeStart: string;
  nightModeStop: string;
  nightModeSpeedBps: number;
  nightModeDays: string[];
  autoResumeScheduledQueues: boolean;

  // Torrents
  torrentUploadLimitBps: number;
  torrentSeedRatioLimit: number;
  torrentSeedTimeMins: number;
  torrentMaxPeers: number;
  torrentSequentialDefault: boolean;

  // Notifications
  notifyOnStart: boolean;
  notifyOnComplete: boolean;
  notifyOnFailure: boolean;
  notifyOnQueueComplete: boolean;
  notifyOnUrlExpiry: boolean;
  notifyOnDiskLow: boolean;
  silentMode: boolean;

  // Advanced & Maintenance
  autoCleanupHistoryDays: number;
  logLevel: string;

  // General / File Handling / Instagram Downloader
  language: string;
  fileHandlers: FileHandlerRule[];
  instagramDefaultDir: string;
  instagramPreferredQuality: string;
  instagramAutoSubfolder: boolean;
}

export interface FileHandlerRule {
  category: string;
  label: string;
  extensions: string;
  appPath: string;
  afterAction: string;
}

export interface InstagramMediaItem {
  index: number;
  id: string;
  title: string;
  kind: "video" | "image" | string;
  url: string;
  thumbnail: string | null;
  durationSecs: number | null;
  width: number | null;
  height: number | null;
  ext: string | null;
}

export interface ApplicationStatus {
  totalDownloads: number;
  activeDownloads: number;
  queuedDownloads: number;
  pausedDownloads: number;
  completedDownloads: number;
  failedDownloads: number;
  totalSpeedBps: number;
  totalDownloadedBytes: number;
  diskWriteBps?: number;
  activeConnections?: number;
  processCpuPercent?: number;
  processMemoryBytes?: number;
}

export interface AddDownloadRequest {
  url: string;
  fileName?: string;
  outputDir?: string;
  categoryId?: string;
  conflictPolicy?: ConflictPolicy;
  requestedSegments?: number;
  expectedSha256?: string;
  customHeaders?: [string, string][];
  startImmediately?: boolean;
  mirrorUrls?: string[];
  priority?: number;
}

export interface CreateCategoryRequest {
  name: string;
  defaultDir?: string;
  extensions: string[];
}

export interface UpdateSettingsRequest {
  defaultOutputDir?: string;
  maxConcurrentDownloads?: number;
  defaultSegments?: number;
  minSegmentSizeBytes?: number;
  maxSpeedBps?: number;
  conflictPolicy?: ConflictPolicy;
  autoResumeOnStartup?: boolean;
  maxRetries?: number;
  autoOptimizeSpeed?: boolean;
  maxGlobalConnections?: number;
  diskBufferBytes?: number;
  performanceProfile?: PerformanceProfile;
  showMiniWindow?: boolean;

  startMinimized?: boolean;
  closeToTray?: boolean;
  themeAccent?: string;
  portableMode?: boolean;
  rememberWindowPosition?: boolean;
  confirmExitWhenActive?: boolean;

  snailModeEnabled?: boolean;
  snailModeSpeedBps?: number;
  retryIntervalSecs?: number;
  connectTimeoutSecs?: number;
  readTimeoutSecs?: number;
  customUserAgent?: string;
  perServerMaxConnections?: number;
  preferIpv4?: boolean;

  tempDownloadDir?: string;
  preallocateFiles?: boolean;
  preserveServerTimestamps?: boolean;
  autoCleanupIncomplete?: boolean;
  customNamingTemplate?: string;
  diskSpaceWarningMb?: number;
  autoOrganizeByCategory?: boolean;

  browserBridgeEnabled?: boolean;
  autoInterceptDownloads?: boolean;
  interceptExtensions?: string;
  interceptMinSizeKb?: number;
  domainAllowlist?: string;
  domainBlocklist?: string;
  modifierKeyBypass?: boolean;
  browserNativeFallback?: boolean;

  proxyMode?: string;
  proxyUrl?: string;
  networkInterface?: string;
  dnsServer?: string;

  postQueueAction?: string;
  autoExtractArchives?: boolean;
  deleteArchiveAfterExtract?: boolean;
  autoVerifyChecksum?: boolean;
  postDownloadScript?: string;
  antivirusCommand?: string;

  nightModeEnabled?: boolean;
  nightModeStart?: string;
  nightModeStop?: string;
  nightModeSpeedBps?: number;
  nightModeDays?: string[];
  autoResumeScheduledQueues?: boolean;

  torrentUploadLimitBps?: number;
  torrentSeedRatioLimit?: number;
  torrentSeedTimeMins?: number;
  torrentMaxPeers?: number;
  torrentSequentialDefault?: boolean;

  notifyOnStart?: boolean;
  notifyOnComplete?: boolean;
  notifyOnFailure?: boolean;
  notifyOnQueueComplete?: boolean;
  notifyOnUrlExpiry?: boolean;
  notifyOnDiskLow?: boolean;
  silentMode?: boolean;

  autoCleanupHistoryDays?: number;
  logLevel?: string;

  language?: string;
  fileHandlers?: FileHandlerRule[];
  instagramDefaultDir?: string;
  instagramPreferredQuality?: string;
  instagramAutoSubfolder?: boolean;
}

export interface ZipEntryInfo {
  name: string;
  compressedSize: number;
  uncompressedSize: number;
  isDir: boolean;
}

export interface ZipPeekResult {
  url: string;
  totalArchiveBytes: number;
  entries: ZipEntryInfo[];
}

export interface HfModelFile {
  path: string;
  size: number;
  sha256: string | null;
  downloadUrl: string;
  isGguf: boolean;
}

export interface HfModelInfo {
  repoId: string;
  revision: string;
  mirrorBase: string;
  files: HfModelFile[];
}

export interface ExternalToolsStatus {
  toolsDir?: string;
  ffmpegAvailable: boolean;
  ytdlpAvailable: boolean;
}

export type LiveDownloadEvent =
  | { type: "created"; download_id: string }
  | { type: "queued"; download_id: string }
  | {
      type: "started";
      download_id: string;
      total_bytes: number | null;
      accept_ranges: boolean;
      segments: number;
    }
  | {
      type: "progress";
      download_id: string;
      downloaded_bytes: number;
      total_bytes: number | null;
      speed_bps: number;
      eta_seconds: number | null;
      active_segments: number;
    }
  | { type: "paused"; download_id: string }
  | { type: "retrying"; download_id: string; attempt: number; reason: string }
  | { type: "verifying"; download_id: string }
  | {
      type: "completed";
      download_id: string;
      output_path: string;
      total_bytes: number;
      sha256: string;
    }
  | {
      type: "failed";
      download_id: string;
      error_code: string;
      error_message: string;
    }
  | { type: "cancelled"; download_id: string }
  | { type: "removed"; download_id: string }
  | { type: "queue_updated"; queue_id: string; enabled: boolean }
  | {
      type: "crawler_progress";
      crawl_job_id: string;
      pages_visited: number;
      resources_found: number;
      status: string;
    }
  | {
      type: "torrent_progress";
      torrent_id: string;
      downloaded_bytes: number;
      total_bytes: number;
      download_speed_bps: number;
      pieces_completed: number;
      piece_count: number;
      peers_connected: number;
      status: TorrentStatus;
    }
  | { type: "application_warning"; message: string };

export interface DetectedBrowser {
  id: string;
  name: string;
  installed: boolean;
  executablePath: string | null;
  nativeHostRegistered: boolean;
  extensionPackagePath: string;
  approvalNote: string;
}

export interface BrowserIntegrationReport {
  hostBinaryPath: string;
  hostBinaryExists: boolean;
  chromiumManifestPath: string;
  firefoxManifestPath: string;
  hostPingOk: boolean;
  competingExtensionDetected: boolean;
  launchAtLoginEnabled: boolean;
  browsers: DetectedBrowser[];
}

export interface IncomingDownloadPrompt {
  promptId: string;
  browserDownloadId: number | null;
  url: string;
  fileName: string | null;
  fileSize: number | null;
  mime: string | null;
  referrer: string | null;
}
