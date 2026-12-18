# ADR 0001: Tauri 2 for the Desktop Shell

## Status
Accepted

## Context
Avatarana targets Windows initially and Linux later, needing a lightweight native shell with system integration and a modern responsive UI.

## Decision
Use Tauri 2 with a React + TypeScript + Tailwind CSS frontend.

## Consequences
- Small native binary size using OS WebView2 on Windows.
- Clean separation between the frontend UI and Rust application services via typed Tauri IPC commands and events.
