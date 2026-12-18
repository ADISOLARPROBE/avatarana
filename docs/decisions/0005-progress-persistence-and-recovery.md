# ADR 0005: Progress Persistence & Crash Recovery

## Status
Accepted

## Decision
Persist byte-range segment progress to SQLite at throttled 250ms intervals while writing bytes to `.avatarana.part` temporary files. On startup, `recover_on_startup()` reconciles interrupted jobs into `Paused` (or queues them if `auto_resume_on_startup` is enabled) after verifying the partial file exists, and resume strictly validates `ETag`, `Last-Modified`, and `Content-Length` before reusing partial bytes.
