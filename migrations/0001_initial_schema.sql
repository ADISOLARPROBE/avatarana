PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS categories (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    default_dir TEXT NOT NULL,
    extensions_json TEXT NOT NULL DEFAULT '[]',
    is_system INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS downloads (
    id TEXT PRIMARY KEY NOT NULL,
    source_url TEXT NOT NULL,
    final_url TEXT,
    file_name TEXT,
    output_dir TEXT NOT NULL,
    output_path TEXT,
    temp_path TEXT,
    category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
    total_bytes INTEGER,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL,
    mime_type TEXT,
    etag TEXT,
    last_modified TEXT,
    accept_ranges INTEGER NOT NULL DEFAULT 0,
    conflict_policy TEXT NOT NULL DEFAULT 'rename',
    requested_segments INTEGER NOT NULL DEFAULT 4,
    custom_headers_json TEXT NOT NULL DEFAULT '[]',
    retry_count INTEGER NOT NULL DEFAULT 0,
    error_code TEXT,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    completed_at TEXT
);

CREATE TABLE IF NOT EXISTS download_segments (
    id TEXT PRIMARY KEY NOT NULL,
    download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
    segment_index INTEGER NOT NULL,
    start_byte INTEGER NOT NULL,
    end_byte INTEGER NOT NULL,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(download_id, segment_index)
);

CREATE TABLE IF NOT EXISTS download_checksums (
    id TEXT PRIMARY KEY NOT NULL,
    download_id TEXT NOT NULL UNIQUE REFERENCES downloads(id) ON DELETE CASCADE,
    algorithm TEXT NOT NULL,
    expected_value TEXT,
    actual_value TEXT,
    verified INTEGER NOT NULL DEFAULT 0,
    verified_at TEXT
);

CREATE TABLE IF NOT EXISTS queues (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    enabled INTEGER NOT NULL DEFAULT 1,
    max_concurrent INTEGER NOT NULL DEFAULT 3,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS queue_items (
    id TEXT PRIMARY KEY NOT NULL,
    queue_id TEXT NOT NULL REFERENCES queues(id) ON DELETE CASCADE,
    download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    added_at TEXT NOT NULL,
    UNIQUE(queue_id, download_id)
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS download_events (
    id TEXT PRIMARY KEY NOT NULL,
    download_id TEXT REFERENCES downloads(id) ON DELETE CASCADE,
    event_type TEXT NOT NULL,
    message TEXT NOT NULL,
    details_json TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_downloads_status ON downloads(status);
CREATE INDEX IF NOT EXISTS idx_downloads_created_at ON downloads(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_downloads_category_id ON downloads(category_id);
CREATE INDEX IF NOT EXISTS idx_segments_download_id ON download_segments(download_id);
CREATE INDEX IF NOT EXISTS idx_events_download_id ON download_events(download_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_queue_items_queue_id ON queue_items(queue_id, position);
