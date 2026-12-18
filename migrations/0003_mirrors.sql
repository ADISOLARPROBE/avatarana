PRAGMA foreign_keys = ON;

ALTER TABLE downloads ADD COLUMN mirror_urls_json TEXT NOT NULL DEFAULT '[]';
