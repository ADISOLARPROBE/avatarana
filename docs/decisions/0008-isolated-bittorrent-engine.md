# ADR 0008: Isolated BitTorrent Engine

## Status
Accepted

## Decision
Implement BitTorrent (`avatarana-torrent`) completely isolated from the HTTP download engine and stored in its own `torrent_jobs` table. Validate every file path inside `.torrent` metainfo against directory traversal, verify every downloaded piece against its 20-byte SHA-1 hash before committing to disk, and expose sequential mode only as an explicit user opt-in.
