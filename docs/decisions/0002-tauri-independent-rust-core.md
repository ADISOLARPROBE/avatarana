# ADR 0002: Keep Rust Core Independent of Tauri

## Status
Accepted

## Context
Avatarana must support a desktop app, CLI, browser Native Messaging host, and future remote API using one download engine.

## Decision
Keep all core crates (`avatarana-domain` through `avatarana-app`) free of any `tauri` dependency. `apps/desktop/src-tauri` is a thin adapter delegating directly to `AvataranaApp`.

## Consequences
- CLI, desktop UI, and integration tests exercise the exact same code paths.
- Core crates compile and test quickly without WebView or GUI dependencies.
