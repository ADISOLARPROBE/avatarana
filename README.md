<div align="center">
  <img src="assets/logo.jpg" alt="Avatarana Logo" width="120" style="border-radius: 24px;" />
  <h1>Avatarana</h1>
  <p><strong>A fast, modern, open-source download manager built with Rust, Tauri, and React.</strong></p>
  <p>Adaptive multi-connection downloads · <strong>Hugging Face model downloader</strong> · Instant mini progress window · Browser extensions · Media grabber · Website crawler · BitTorrent · CLI &amp; MCP server</p>

  <p>
    <img src="https://img.shields.io/badge/Rust-Tokio%20%2B%20Reqwest-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/Desktop-Tauri%202%20%2B%20React-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
    <img src="https://img.shields.io/badge/Platform-Windows%20%7C%20macOS-18181b?style=flat-square" alt="Platform" />
    <img src="https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-22c55e?style=flat-square" alt="License" />
  </p>

  <p>
    <a href="#features">Features</a> •
    <a href="#avatarana-vs-idm">Avatarana vs IDM</a> •
    <a href="#performance-benchmarks">Benchmarks</a> •
    <a href="#browser-extensions">Browser Extensions</a> •
    <a href="#build-from-source">Build from Source</a> •
    <a href="#security--compliance">Security</a>
  </p>
</div>

---

## Screenshots

### Main Desktop Workspace
![Avatarana Main Desktop UI](assets/desktop-ui.jpg)

### Instant Mini Download Window (Multi-Stream Progress)
![Avatarana Mini Download Window](assets/mini-window.png)

---

## Installation Guide

### Windows (10 / 11, x64)
1. Download **`Avatarana-0.1.0-windows-x64-installer.zip`** from the [Releases](https://github.com/ADISOLARPROBE/avatarana/releases) page.
2. Right-click the ZIP → **Extract All…** to a permanent folder (for example, `C:\Apps\Avatarana`).
3. Connect your browsers (Chrome, Brave, Edge, Opera GX, Firefox) by running in PowerShell inside that folder:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\packaging\windows\register-native-host.ps1
   ```
   *(You can also run this anytime inside Avatarana under **Settings → Browser Integration**.)*
4. Double-click **`avatarana-desktop.exe`** to launch Avatarana.
   - If Windows SmartScreen warns about an unsigned app, click **More info → Run anyway**.

### macOS (12.0 Monterey or newer)
1. Download **`Avatarana-0.1.0-macos-arm64.zip`** (or `x86_64`) from the [Releases](https://github.com/ADISOLARPROBE/avatarana/releases) page.
2. Double-click the ZIP to extract it, then drag **`Avatarana.app`** into your **Applications** folder.
3. Because the open-source build is not yet Apple-notarized, allow it once on first launch:
   - **Right-click (or Control-click) `Avatarana.app` → Open → Open**
   - *Or run in Terminal:*
     ```bash
     xattr -cr /Applications/Avatarana.app
     ```
4. Register the browser Native Messaging Host from the extracted folder:
   ```bash
   chmod +x ./register-native-host.sh
   ./register-native-host.sh
   ```
5. Launch **Avatarana** from Applications or Spotlight.

### Linux (x64)
1. Download **`avatarana-ubuntu-latest`** from the [Releases](https://github.com/ADISOLARPROBE/avatarana/releases) page and extract it.
2. Make the binaries executable:
   ```bash
   chmod +x avatarana-desktop avatarana-native-host avatarana
   ```
3. Ensure WebKitGTK runtime libraries are installed (Ubuntu / Debian):
   ```bash
   sudo apt-get update
   sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0 libayatana-appindicator3-1
   ```
4. Run the desktop app:
   ```bash
   ./avatarana-desktop
   ```

### Uninstalling
- **Windows:** Run `.\packaging\windows\unregister-native-host.ps1`, then delete the extracted folder.
- **macOS:** Run `./unregister-native-host.sh`, then move `Avatarana.app` to Trash.
- **Linux:** Delete the extracted binaries. *(Your downloaded files are never deleted.)*

---

## Why Avatarana?

Traditional download managers like IDM are closed-source, Windows-only, and dated in design. **Avatarana** combines the speed and power features users expect from a desktop download manager with a **clean dark obsidian + white UI**, a **memory-safe Rust engine**, **cross-platform packaging (Windows & macOS)**, and **full open-source transparency**.

---

## Avatarana vs IDM

| Feature | Avatarana | Internet Download Manager (IDM) |
|---|:---:|:---:|
| **Price & License** | **Free & Open Source** (MIT / Apache-2.0) | Paid proprietary license |
| **Platform Support** | **Windows & macOS** (source + CI) | Windows only |
| **Multi-Connection Segmented Downloads** | ✅ Adaptive (1–32 streams, size & throughput aware) | ✅ Dynamic segmentation |
| **Automatic Speed Optimization** | ✅ Rolling throughput controller + host cache | ✅ Dynamic file segmentation |
| **Work Stealing / Straggler Rescue** | ✅ Proactive tail-stealing on slow sockets | ✅ Dynamic reassignment |
| **Multi-Source Mirror Downloads** | ✅ Verified ETag/size mirror pooling + EMA routing | ✅ Mirrors support |
| **Double-Buffered Positional Disk I/O** | ✅ Async `spawn_blocking` positional writes | ✅ Proprietary |
| **Pause, Resume & Crash Recovery** | ✅ SQLite-backed segments + ETag/Last-Modified checks | ✅ Resume & recovery |
| **Instant Mini Progress Window** | ✅ Native Tauri popup with live stream slices | ✅ Classic Win32 dialog |
| **Browser Integration** | ✅ Chrome, Brave, Edge, Opera GX, Firefox (MV3) | ✅ Chrome, Edge, Firefox, etc. |
| **Media Grabber (HTTP / HLS / DASH)** | ✅ + optional `yt-dlp` / `ffmpeg` integration | ✅ Video capture panel |
| **Website Crawler / File Grabber** | ✅ Depth-limited crawler with robots.txt & filters | ✅ Site Grabber |
| **Batch URL Patterns** | ✅ `[001..020]`, `[a..f]` expansion | ✅ Wildcard batch download |
| **Remote ZIP Contents Preview** | ✅ HTTP Range central directory peek | ❌ |
| **BitTorrent / Magnet Support** | ✅ Built-in (with sequential mode) | ❌ |
| **Hugging Face Model Downloader** | ✅ Repo file browser + token & mirror support | ❌ |
| **CLI, Remote HTTP API & MCP Server** | ✅ Built-in (`avatarana` CLI + Bearer token API) | ❌ |
| **WASM Plugin Sandbox** | ✅ Sandboxed lifecycle hooks (`wasmi`) | ❌ |
| **DRM / Paywall Bypass** | ❌ Strictly refused by design | ❌ |

---

## Features

- **Adaptive High-Speed Engine (`avatarana-segments`, `avatarana-engine`)**
  - HTTP Range byte-range segmentation with size-aware starting profiles (`< 5 MB`, `5–50 MB`, `50–500 MB`, `500 MB–2 GB`, `> 2 GB`) and selectable profiles (`conservative`, `balanced`, `aggressive`).
  - Dynamic throughput controller scales up when bandwidth improves, caps on diminishing returns, backs off on `HTTP 429 Retry-After`, and caches optimal concurrency per host.
  - Double-buffered positional disk writer (`seek_write` on Windows / `write_all_at` on Unix) prevents small network chunks from choking async runtime threads.
  - Dedicated fast lane prevents small files (≤ 5 MiB) from starving behind large queued downloads.
- **Reliable Resume & Integrity**
  - Persistent SQLite segment metadata (`migrations/`) with crash recovery on restart.
  - `If-Range` / `ETag` / `Last-Modified` validation before resuming to prevent corrupted assemblies.
  - 1 MiB buffered SHA-256 checksum verification.
- **Modern Desktop UI (`apps/desktop`)**
  - Fixed outer obsidian frame with centered vertical icon rail, inset rounded workspace canvas, live speed pill, collapsible category folders, and consistent cards/controls across every view.
  - **Mini Download Window:** Opens instantly on browser/manual download triggers with live throughput graph, per-connection progress bars, speed limiter, and completion actions.
  - **Compact Mode:** Minimal floating active-transfer strip.
- **All-in-One Power Tools**
  - **Media Grabber:** Direct HTTP, HLS (`.m3u8`), and DASH (`.mpd`) inspection with automatic DRM detection & refusal; optional user-initiated `yt-dlp` / `ffmpeg` integration. No media history saved.
  - **Website Crawler:** Discover documents, media, archives, and installers across a site with depth/page limits and optional `robots.txt` compliance.
  - **Batch & Archive Tools:** Numeric/alpha sequence generator, remote ZIP central directory preview, and Hugging Face model downloader.
  - **BitTorrent:** Magnet link and local `.torrent` downloads with optional sequential mode.
  - **Queues & Scheduler:** Per-queue concurrency limits and timed start/stop windows.
  - **Automation:** `avatarana` CLI, Bearer-token Remote API (`avatarana-remote-server`), and MCP server mode.

---

## Performance Benchmarks

Measured locally in `--release` mode via [`performance_benchmark.rs`](crates/avatarana-app/tests/performance_benchmark.rs) against a controlled `axum` chunked/throttled test server (before vs. after the engine optimization upgrade):

| Scenario | Before | After | Improvement |
|---|---:|---:|---:|
| **32 MiB @ 4 KiB chunks (`conns=1`)** | 662.2 ms (48.33 MiB/s) | 150.5 ms (212.56 MiB/s) | **4.40x faster** |
| **32 MiB @ 4 KiB chunks (`conns=4`)** | 225.1 ms (142.17 MiB/s) | 122.1 ms (262.01 MiB/s) | **1.84x faster** |
| **32 MiB @ 4 KiB chunks (`conns=8`)** | 304.2 ms (105.18 MiB/s) | 129.3 ms (247.52 MiB/s) | **2.35x faster** |
| **32 MiB @ 4 KiB chunks (`conns=16`)** | 819.6 ms (39.04 MiB/s) | 157.3 ms (203.45 MiB/s) | **5.21x faster** |
| **16 MiB BDP-Limited WAN (auto)** | 1518.2 ms (10.54 MiB/s) | 717.1 ms (22.31 MiB/s) | **2.12x faster** |
| **12 MiB Straggler (`conns=4`)** | 1156.8 ms (10.37 MiB/s) | 1051.7 ms (11.41 MiB/s) | **1.10x faster** |
| **Concurrent (`4×8 MiB + 1×256 KiB`)** | 1962.4 ms (16.43 MiB/s) | 746.4 ms (43.21 MiB/s) | **2.63x agg. throughput** |
| **Small-file latency under load** | 1005.3 ms | 60.5 ms | **16.6x lower latency** |

---

## Architecture

```text
avatarana/
├── apps/
│   ├── desktop/           # Tauri 2 + React + TypeScript + Tailwind UI
│   ├── native-host/       # Browser Native Messaging stdio bridge
│   ├── cli/               # CLI tool + MCP server
│   └── remote-server/     # Optional Bearer-token HTTP API server
├── browser-extensions/    # Manifest V3 extensions (chromium, brave, opera-gx, firefox)
├── crates/
│   ├── avatarana-domain/  # Core models, errors, settings, lifecycle state machine
│   ├── avatarana-http/    # Connection pooling, probing, HTTP 429 & mirror validation
│   ├── avatarana-segments/# Adaptive concurrency, work stealing, buffered positional I/O
│   ├── avatarana-storage/ # Temp part files, conflict policies, SHA-256 verification
│   ├── avatarana-engine/  # Download scheduler, fast lane, host cache, recovery
│   ├── avatarana-database/# SQLite persistence & migrations
│   ├── avatarana-media/   # Media classification & external tool adapters
│   ├── avatarana-streaming/# HLS / DASH manifest parsing & DRM detection
│   ├── avatarana-crawler/ # Same-origin/depth-limited website file grabber
│   ├── avatarana-torrent/ # BitTorrent tracker & peer-wire engine
│   ├── avatarana-plugin/  # Sandboxed WASM plugin runtime (wasmi)
│   ├── avatarana-remote/  # Scoped Bearer auth & rate-limited remote API
│   ├── avatarana-security/# URL/SSRF validation & path sanitization
│   ├── avatarana-browser/ # Framed Native Messaging codec
│   └── avatarana-app/     # Orchestration facade, batch, ZIP peek, Hugging Face
├── migrations/            # SQLite schema migrations
├── packaging/
│   ├── windows/           # PowerShell packager, NSIS hooks, Native Host registration
│   └── macos/             # .app packager, Native Host shell scripts
└── .github/workflows/     # Automated CI / macOS build workflow
```

---

## Browser Extensions

Unpacked extensions are included in [`browser-extensions/`](browser-extensions/):

| Browser | Folder | Load Instructions |
|---|---|---|
| **Google Chrome** | `browser-extensions/chromium` | `chrome://extensions` → Developer mode → **Load unpacked** |
| **Brave** | `browser-extensions/brave` | `brave://extensions` → Developer mode → **Load unpacked** |
| **Microsoft Edge** | `browser-extensions/chromium` | `edge://extensions` → Developer mode → **Load unpacked** |
| **Opera GX** | `browser-extensions/opera-gx` | `opera://extensions` → Developer mode → **Load unpacked** |
| **Mozilla Firefox** | `browser-extensions/firefox` | `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** |

The extension provides a minimal floating download button on accessible HTML5 video/audio elements and routes clicked downloads directly to Avatarana's native desktop mini window (no automatic unwanted downloads).

---

## Build from Source

### Prerequisites
- **Rust** (stable toolchain — see `rust-toolchain.toml`)
- **Node.js 20+** and **npm**
- **Windows:** Visual Studio Build Tools (C++ workload) + WebView2
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)

### Commands
```bash
# 1. Build the React frontend
npm --prefix apps/desktop ci
npm --prefix apps/desktop run build

# 2. Run checks and tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release

# 3. Build release binaries
cargo build --release -p avatarana-desktop -p avatarana-native-host -p avatarana-cli -p avatarana-remote-server
```

---

## Security & Compliance

Avatarana is designed with strict safety boundaries:
- **No DRM / Paywall / Auth Bypass:** Encrypted or DRM-protected streams (Widevine, FairPlay, PlayReady, `SAMPLE-AES`) are detected and refused.
- **SSRF & Path Safety:** Strict URL scheme/host validation (`avatarana-security`) blocks loopback/private-IP abuse in crawler and remote requests; filenames are sanitized against path traversal and Windows reserved names.
- **Validated Native Messaging:** All browser ↔ desktop messages are length-framed, size-capped, and validated before execution.
- **Privacy First:** No telemetry, no remote scripts, no credential/cookie harvesting, and no saved Media Grabber history.

Please see [SECURITY.md](SECURITY.md) for responsible disclosure.

---

## Contributing

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## License

Dual-licensed under either:
- [MIT License](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)

at your option. See [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for dependency notices.
