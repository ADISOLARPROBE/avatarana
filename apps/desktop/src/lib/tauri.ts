import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AddDownloadRequest,
  ApiScope,
  ApiTokenRecord,
  AppSettings,
  ApplicationStatus,
  BrowserIntegrationReport,
  Category,
  CrawlDetail,
  CrawlJob,
  CreateCategoryRequest,
  CreateQueueRequest,
  CreatedApiToken,
  Download,
  DownloadDetail,
  DownloadEventRecord,
  ExternalToolsStatus,
  HfModelFile,
  HfModelInfo,
  IncomingDownloadPrompt,
  InstagramMediaItem,
  LiveDownloadEvent,
  MediaAsset,
  PluginCapability,
  PluginRecord,
  Queue,
  SecurityAuditRecord,
  StartCrawlRequest,
  TorrentJob,
  UpdateSettingsRequest,
  ZipPeekResult,
} from "../types";

export const api = {
  addDownload: (request: AddDownloadRequest) =>
    invoke<Download>("add_download", { request }),
  findDuplicates: (url: string) =>
    invoke<Download[]>("find_duplicates", { url }),
  pauseDownload: (downloadId: string) =>
    invoke<Download>("pause_download", { downloadId }),
  resumeDownload: (downloadId: string) =>
    invoke<Download>("resume_download", { downloadId }),
  cancelDownload: (downloadId: string) =>
    invoke<Download>("cancel_download", { downloadId }),
  retryDownload: (downloadId: string) =>
    invoke<Download>("retry_download", { downloadId }),
  removeDownload: (downloadId: string, deleteFile: boolean) =>
    invoke<void>("remove_download", { downloadId, deleteFile }),
  pauseAll: () => invoke<Download[]>("pause_all"),
  resumeAll: () => invoke<Download[]>("resume_all"),
  getDownload: (downloadId: string) =>
    invoke<DownloadDetail>("get_download", { downloadId }),
  listDownloads: () => invoke<Download[]>("list_downloads", { filter: null }),
  exportDownloadsJson: () => invoke<string>("export_downloads_json"),
  importUrls: (urls: string[]) => invoke<Download[]>("import_urls", { urls }),

  listCategories: () => invoke<Category[]>("list_categories"),
  createCategory: (request: CreateCategoryRequest) =>
    invoke<Category>("create_category", { request }),
  updateCategoryDir: (categoryId: string, defaultDir: string) =>
    invoke<Category>("update_category_dir", { categoryId, defaultDir }),
  pickFolder: (initialDir?: string) =>
    invoke<string | null>("pick_folder", { initialDir: initialDir ?? null }),
  saveTempTorrent: (fileName: string, bytes: number[]) =>
    invoke<string>("save_temp_torrent", { fileName, bytes }),
  checkDbIntegrity: () => invoke<string>("check_db_integrity"),
  vacuumDb: () => invoke<void>("vacuum_db"),
  cleanupOldHistory: (olderThanDays: number) =>
    invoke<number>("cleanup_old_history", { olderThanDays }),
  exportSettingsJson: () => invoke<string>("export_settings_json"),
  importSettingsJson: (rawJson: string) =>
    invoke<AppSettings>("import_settings_json", { rawJson }),
  openLogsFolder: () => invoke<void>("open_logs_folder"),
  defaultDownloadDir: () => invoke<string>("default_download_dir"),
  validateWritableDir: (path: string) =>
    invoke<string>("validate_writable_dir", { path }),
  pickExecutable: (initialPath?: string) =>
    invoke<string | null>("pick_executable", {
      initialPath: initialPath ?? null,
    }),
  openFileWith: (path: string, appPath?: string) =>
    invoke<void>("open_file_with", { path, appPath: appPath ?? null }),
  inspectInstagramUrl: (url: string) =>
    invoke<InstagramMediaItem[]>("inspect_instagram_url", { url }),
  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (request: UpdateSettingsRequest) =>
    invoke<AppSettings>("update_settings", { request }),
  getApplicationStatus: () =>
    invoke<ApplicationStatus>("get_application_status"),
  listRecentEvents: (limit = 100) =>
    invoke<DownloadEventRecord[]>("list_recent_events", { limit }),
  openContainingFolder: (downloadId: string) =>
    invoke<void>("open_containing_folder", { downloadId }),

  // Queues & Scheduler
  listQueues: () => invoke<Queue[]>("list_queues"),
  createQueue: (request: CreateQueueRequest) =>
    invoke<Queue>("create_queue", { request }),
  deleteQueue: (queueId: string) => invoke<void>("delete_queue", { queueId }),
  startQueue: (queueId: string) => invoke<void>("start_queue", { queueId }),
  stopQueue: (queueId: string) => invoke<void>("stop_queue", { queueId }),

  // Media Grabber
  probeMedia: (url: string, sourcePageUrl?: string) =>
    invoke<MediaAsset>("probe_media", { request: { url, sourcePageUrl } }),
  listMediaAssets: () => invoke<MediaAsset[]>("list_media_assets"),
  downloadMedia: (
    assetId: string,
    formatId?: string,
    fileName?: string,
    clipStart?: string,
    clipEnd?: string
  ) =>
    invoke<string>("download_media", {
      request: {
        assetId,
        formatId,
        fileName,
        clipStart: clipStart?.trim() || undefined,
        clipEnd: clipEnd?.trim() || undefined,
      },
    }),

  // Website Crawler
  startCrawl: (request: StartCrawlRequest) =>
    invoke<CrawlJob>("start_crawl", { request }),
  listCrawlJobs: () => invoke<CrawlJob[]>("list_crawl_jobs"),
  getCrawlDetail: (crawlJobId: string) =>
    invoke<CrawlDetail>("get_crawl_detail", { crawlJobId }),
  queueCrawlUrls: (crawlJobId: string, crawlUrlIds: string[]) =>
    invoke<Download[]>("queue_crawl_urls", { crawlJobId, crawlUrlIds }),
  deleteCrawlJob: (crawlJobId: string) =>
    invoke<void>("delete_crawl_job", { crawlJobId }),
  clearCrawlJobs: () => invoke<void>("clear_crawl_jobs"),

  // BitTorrent
  addTorrent: (torrentPathOrMagnet: string, sequential: boolean) =>
    invoke<TorrentJob>("add_torrent", {
      request: { torrentPathOrMagnet, sequential },
    }),
  listTorrents: () => invoke<TorrentJob[]>("list_torrents"),
  pauseTorrent: (torrentId: string) =>
    invoke<TorrentJob>("pause_torrent", { torrentId }),
  resumeTorrent: (torrentId: string) =>
    invoke<TorrentJob>("resume_torrent", { torrentId }),
  removeTorrent: (torrentId: string) =>
    invoke<void>("remove_torrent", { torrentId }),

  // Remote API Tokens & Security Audit
  createApiToken: (name: string, scopes: ApiScope[], expiresInDays?: number) =>
    invoke<CreatedApiToken>("create_api_token", {
      request: { name, scopes, expiresInDays },
    }),
  listApiTokens: () => invoke<ApiTokenRecord[]>("list_api_tokens"),
  revokeApiToken: (tokenId: string) =>
    invoke<void>("revoke_api_token", { tokenId }),
  listAuditLogs: (limit = 100) =>
    invoke<SecurityAuditRecord[]>("list_audit_logs", { limit }),

  // WASM Plugins
  installPlugin: (
    name: string,
    version: string,
    description: string,
    wasmPath: string,
    capabilities: PluginCapability[]
  ) =>
    invoke<PluginRecord>("install_plugin", {
      request: {
        manifest: {
          name,
          version,
          apiVersion: 1,
          description,
          capabilities,
        },
        wasmPath,
      },
    }),
  listPlugins: () => invoke<PluginRecord[]>("list_plugins"),
  setPluginEnabled: (pluginId: string, enabled: boolean) =>
    invoke<PluginRecord>("set_plugin_enabled", { pluginId, enabled }),
  removePlugin: (pluginId: string) =>
    invoke<void>("remove_plugin", { pluginId }),
  registerBrowserHost: (extensionId?: string) =>
    invoke<string>("register_browser_host", { extensionId }),
  expandBatchUrls: (pattern: string) =>
    invoke<string[]>("expand_batch_urls", { pattern }),
  queueBatchPattern: (pattern: string) =>
    invoke<Download[]>("queue_batch_pattern", { pattern }),
  peekRemoteZip: (url: string) =>
    invoke<ZipPeekResult>("peek_remote_zip", { url }),
  probeHuggingfaceModel: (
    repoOrUrl: string,
    mirrorBase?: string,
    token?: string
  ) =>
    invoke<HfModelInfo>("probe_huggingface_model", {
      repoOrUrl,
      mirrorBase,
      token,
    }),
  queueHuggingfaceFiles: (files: HfModelFile[]) =>
    invoke<Download[]>("queue_huggingface_files", { files }),
  externalToolsStatus: () =>
    invoke<ExternalToolsStatus>("external_tools_status"),
  installExternalMediaTools: () =>
    invoke<ExternalToolsStatus>("install_external_media_tools"),
  getBrowserIntegrationReport: () =>
    invoke<BrowserIntegrationReport>("get_browser_integration_report"),
  repairBrowserIntegration: (extensionId?: string) =>
    invoke<BrowserIntegrationReport>("repair_browser_integration", {
      extensionId,
    }),
  unregisterBrowserIntegration: () =>
    invoke<BrowserIntegrationReport>("unregister_browser_integration"),
  setLaunchAtLogin: (enabled: boolean) =>
    invoke<boolean>("set_launch_at_login", { enabled }),
  openBrowserExtensionFolder: (browserId: string) =>
    invoke<void>("open_browser_extension_folder", { browserId }),
  takePendingPrompts: () =>
    invoke<IncomingDownloadPrompt[]>("take_pending_prompts"),
  getPromptById: (promptId: string) =>
    invoke<IncomingDownloadPrompt | null>("get_prompt_by_id", { promptId }),
  dismissPrompt: (promptId: string) =>
    invoke<void>("dismiss_prompt", { promptId }),
  openMiniDownload: (downloadId: string) =>
    invoke<void>("open_mini_download", { downloadId }),
  showMainWindow: () => invoke<void>("show_main_window"),
  closeMiniWindow: () => invoke<void>("close_mini_window"),

  subscribeEvents: (handler: (ev: LiveDownloadEvent) => void): Promise<UnlistenFn> =>
    listen<LiveDownloadEvent>("avatarana:event", (msg) => handler(msg.payload)),
  subscribeDownloadPrompts: (
    handler: (prompt: IncomingDownloadPrompt) => void
  ): Promise<UnlistenFn> =>
    listen<IncomingDownloadPrompt>("avatarana:prompt-download", (msg) =>
      handler(msg.payload)
    ),
  subscribeDownloadPromptUpdates: (
    handler: (prompt: IncomingDownloadPrompt) => void
  ): Promise<UnlistenFn> =>
    listen<IncomingDownloadPrompt>("avatarana:prompt-download-updated", (msg) =>
      handler(msg.payload)
    ),
};
