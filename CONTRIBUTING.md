# Contributing to Avatarana

## Code Standards

- Run `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` before submitting changes.
- Keep the Rust core (`crates/*`) completely independent of Tauri.
- Add unit or local HTTP integration tests for every download engine, security, or storage change.
- Never simulate download progress or completion; all state transitions must reflect verified work on disk.
