# Avatarana Architecture Overview

## Layered Structure

```text
  Desktop App (Tauri 2 + React)         CLI (Clap)
               \                            /
                +------------+-------------+
                             |
                       avatarana-app
                             |
                     avatarana-engine
          /          |           |          \
avatarana-http  avatarana-segments  avatarana-database  avatarana-storage
          \          |           |          /
                     avatarana-security
                             |
                      avatarana-domain
```

## Key Invariants

1. **Tauri-independent core**: None of `crates/*` depend on Tauri. All business logic, download orchestration, persistence, and crash recovery live in `avatarana-app` and its underlying crates.
2. **Explicit state machine**: `DownloadStatus` transitions are validated in `avatarana-domain`.
3. **Real progress & verification**: Progress reflects actual bytes written to `.avatarana.part`. Completion only happens after size verification, SHA-256 hashing, and atomic rename.
4. **Safe resume**: Before resuming, the engine checks `ETag`, `Last-Modified`, and `Content-Length` to confirm the remote resource has not changed.
