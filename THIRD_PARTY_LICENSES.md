# Avatarana — Third-Party Licences & Binary Audit

Avatarana is free and open-source software dual-licensed under **MIT OR Apache-2.0** (see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE)).

---

## 1. Rust Workspace Dependencies

All compiled Rust dependencies are enforced via [deny.toml](deny.toml) to permit only open-source licences compatible with `MIT OR Apache-2.0`:

- `MIT`
- `Apache-2.0`
- `BSD-2-Clause` / `BSD-3-Clause`
- `ISC`
- `Unicode-3.0`
- `Zlib`
- `CDLA-Permissive-2.0`
- `MPL-2.0`
- `BSL-1.0`

Key runtime crates:
- `tokio`, `tokio-util`, `tokio-stream` — MIT
- `reqwest`, `axum`, `tower-http` — MIT / Apache-2.0
- `rustls`, `webpki-roots` — Apache-2.0 / ISC / MIT
- `sqlx` (SQLite) — MIT OR Apache-2.0
- `serde`, `serde_json`, `clap`, `thiserror`, `tracing` — MIT OR Apache-2.0
- `tauri` (v2) — MIT OR Apache-2.0
- `wasmi` — MIT OR Apache-2.0
- `sha2`, `sha1`, `subtle`, `hex`, `rand` — MIT OR Apache-2.0

No GPL or AGPL libraries are linked into any Avatarana binary (`avatarana-desktop`, `avatarana-native-host`, `avatarana`, `avatarana-remote-server`).

---

## 2. Frontend & Browser Extension Dependencies

Runtime UI dependencies (`apps/desktop` and `apps/extension-overlay`):
- `react`, `react-dom` — MIT
- `lucide-react` — ISC
- `@tauri-apps/api` — MIT OR Apache-2.0

---

## 3. Optional External Media Tools (Not Bundled)

Avatarana **does not bundle or link** `yt-dlp` or `ffmpeg` inside its binaries or installer packages.

When a user explicitly clicks **Install yt-dlp + ffmpeg** in **Settings → Media Capture** (or runs `avatarana media install-tools`), Avatarana downloads official upstream binaries into the user's local profile (`%LOCALAPPDATA%\avatarana\Avatarana\data\tools`) and invokes them strictly out-of-process with `--no-cookies`:

- **`yt-dlp`** — [The Unlicense](https://github.com/yt-dlp/yt-dlp/blob/master/LICENSE) (Public Domain dedication; SHA-256 verified against upstream `SHA2-256SUMS`).
- **`ffmpeg`** — [GPLv2+ / LGPLv2.1+](https://ffmpeg.org/legal.html) (separate standalone executable; never linked into Avatarana).
