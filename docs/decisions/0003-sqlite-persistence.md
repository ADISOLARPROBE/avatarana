# ADR 0003: SQLite Persistence with SQLx

## Status
Accepted

## Context
Download state, segments, checksums, categories, queues, settings, and event logs must survive restarts and crashes locally without external database services.

## Decision
Use SQLite via `sqlx` (runtime queries + embedded migrations) in WAL mode with foreign keys enabled.

## Consequences
- Single-file local database on user storage (never placed on a network share for WAL safety).
- No compile-time `DATABASE_URL` requirement during builds.
