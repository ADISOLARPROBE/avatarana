PRAGMA foreign_keys = ON;

ALTER TABLE queues ADD COLUMN schedule_start TEXT;
ALTER TABLE queues ADD COLUMN schedule_stop TEXT;
ALTER TABLE queues ADD COLUMN ordering_policy TEXT NOT NULL DEFAULT 'fifo';
ALTER TABLE queues ADD COLUMN speed_limit_bps INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS media_assets (
    id TEXT PRIMARY KEY NOT NULL,
    source_page_url TEXT NOT NULL,
    media_url TEXT NOT NULL UNIQUE,
    title TEXT,
    protocol TEXT NOT NULL,
    mime_type TEXT,
    formats_json TEXT NOT NULL DEFAULT '[]',
    is_drm_protected INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS crawl_jobs (
    id TEXT PRIMARY KEY NOT NULL,
    root_url TEXT NOT NULL,
    allowed_domains_json TEXT NOT NULL DEFAULT '[]',
    max_depth INTEGER NOT NULL DEFAULT 2,
    max_pages INTEGER NOT NULL DEFAULT 50,
    extensions_json TEXT NOT NULL DEFAULT '[]',
    url_pattern TEXT,
    crawl_delay_ms INTEGER NOT NULL DEFAULT 250,
    respect_robots INTEGER NOT NULL DEFAULT 1,
    status TEXT NOT NULL,
    pages_visited INTEGER NOT NULL DEFAULT 0,
    resources_found INTEGER NOT NULL DEFAULT 0,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS crawl_urls (
    id TEXT PRIMARY KEY NOT NULL,
    crawl_job_id TEXT NOT NULL REFERENCES crawl_jobs(id) ON DELETE CASCADE,
    normalized_url TEXT NOT NULL,
    raw_url TEXT NOT NULL,
    depth INTEGER NOT NULL DEFAULT 0,
    kind TEXT NOT NULL,
    mime_type TEXT,
    content_length INTEGER,
    status TEXT NOT NULL,
    error_message TEXT,
    queued_download_id TEXT,
    created_at TEXT NOT NULL,
    UNIQUE(crawl_job_id, normalized_url)
);

CREATE TABLE IF NOT EXISTS torrent_jobs (
    id TEXT PRIMARY KEY NOT NULL,
    info_hash TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    source_uri TEXT NOT NULL,
    output_dir TEXT NOT NULL,
    total_bytes INTEGER NOT NULL DEFAULT 0,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    uploaded_bytes INTEGER NOT NULL DEFAULT 0,
    download_speed_bps INTEGER NOT NULL DEFAULT 0,
    upload_speed_bps INTEGER NOT NULL DEFAULT 0,
    download_limit_bps INTEGER NOT NULL DEFAULT 0,
    upload_limit_bps INTEGER NOT NULL DEFAULT 0,
    piece_count INTEGER NOT NULL DEFAULT 0,
    pieces_completed INTEGER NOT NULL DEFAULT 0,
    peers_connected INTEGER NOT NULL DEFAULT 0,
    trackers_json TEXT NOT NULL DEFAULT '[]',
    files_json TEXT NOT NULL DEFAULT '[]',
    sequential INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS plugins (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    version TEXT NOT NULL,
    api_version INTEGER NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    wasm_path TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    capabilities_json TEXT NOT NULL DEFAULT '[]',
    enabled INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS api_tokens (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    token_prefix TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    scopes_json TEXT NOT NULL DEFAULT '[]',
    revoked INTEGER NOT NULL DEFAULT 0,
    expires_at TEXT,
    last_used_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS security_audit_logs (
    id TEXT PRIMARY KEY NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    resource TEXT NOT NULL,
    outcome TEXT NOT NULL,
    details TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_crawl_urls_job ON crawl_urls(crawl_job_id, kind);
CREATE INDEX IF NOT EXISTS idx_torrent_jobs_status ON torrent_jobs(status);
CREATE INDEX IF NOT EXISTS idx_api_tokens_hash ON api_tokens(token_hash);
CREATE INDEX IF NOT EXISTS idx_audit_created_at ON security_audit_logs(created_at DESC);
