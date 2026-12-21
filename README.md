<div align="center">
  <img src="assets/logo.jpg" alt="Avatarana Logo" width="116" />
  <h1>Avatarana</h1>
  <p><strong>A fast, modern, open-source download manager built with Rust, Tauri 2, and React.</strong></p>
  <p>
    Adaptive Multi-Connection Engine · <strong>Hugging Face Model Downloader</strong> · Instant Mini Window<br />
    Browser Extensions · Media Grabber · Website Crawler · BitTorrent · CLI &amp; MCP Server
  </p>

  <p>
    <img src="https://img.shields.io/badge/Rust-Tokio%20%2B%20Reqwest-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/Desktop-Tauri%202%20%2B%20React-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
    <img src="https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-18181b?style=flat-square" alt="Platform" />
    <img src="https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-22c55e?style=flat-square" alt="License" />
  </p>

  <p>
    <a href="#screenshots">Screenshots</a> •
    <a href="#installation-guide">Install</a> •
    <a href="#avatarana-vs-idm">Avatarana vs IDM</a> •
    <a href="#performance-benchmarks">Benchmarks</a> •
    <a href="#browser-extensions">Extensions</a> •
    <a href="#build-from-source">Build</a>
  </p>
</div>

---

## Screenshots

| Main Desktop Workspace | Instant Mini Download Window |
| :---: | :---: |
| ![Avatarana Main Desktop UI](assets/desktop-ui.jpg) | ![Avatarana Mini Download Window](assets/mini-window.png) |

---

## Installation Guide

Pick your operating system below — no extra dependencies required on Windows or macOS.

### Windows (10 / 11, x64)
**Option A — One-Click Installer (Recommended):**
1. Download **`Avatarana_0.1.0_x64-setup.exe`** from [Releases](https://github.com/ADISOLARPROBE/avatarana/releases).
2. Double-click it — it automatically installs Avatarana, creates shortcuts, and registers the browser bridge for **Chrome, Brave, Edge, Opera GX, and Firefox**.
   > If SmartScreen warns about an unsigned app, click **More info → Run anyway**.

**Option B — Portable ZIP:**
1. Download and extract **`Avatarana-0.1.0-windows-x64-installer.zip`**.
2. Run `powershell -ExecutionPolicy Bypass -File .\packaging\windows\register-native-host.ps1` (or click **Repair** inside **Settings → Browser Integration**).
3. Launch **`avatarana-desktop.exe`**.

### macOS (12.0 Monterey or newer)
1. Download **`Avatarana_0.1.0_*.dmg`** (or **`Avatarana-0.1.0-macos-arm64.zip`**) from [Releases](https://github.com/ADISOLARPROBE/avatarana/releases).
2. Drag **`Avatarana.app`** into **Applications**.
3. First launch only (unsigned open-source build — fixes *"is damaged"* / Gatekeeper warning):
   ```bash
   xattr -cr /Applications/Avatarana.app
   ```
   *(Or right-click `Avatarana.app` → **Open → Open**.)*
4. Connect your browsers by running `./register-native-host.sh` from the extracted bundle (or **Settings → Browser Integration → Repair**).
   > If macOS shows `Operation not permitted` for a browser folder, enable **System Settings → Privacy & Security → Full Disk Access → Terminal**, restart Terminal, and re-run the script.
5. Launch **Avatarana** from Applications or Spotlight.

### Linux — Debian / Ubuntu / AppImage (x64)
- **AppImage (any distro):**
  ```bash
  chmod +x Avatarana_*.AppImage
  ./Avatarana_*.AppImage
  ```
- **Debian / Ubuntu (`.deb`):**
  ```bash
  sudo dpkg -i Avatarana_0.1.0_amd64.deb
  ```
- **Raw binaries:** Make them executable (`chmod +x avatarana-desktop avatarana-native-host avatarana`), ensure runtime libs are installed (`sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0 libayatana-appindicator3-1`), and run `./avatarana-desktop`.

### Arch Linux (Manjaro / EndeavourOS / CachyOS)
- **Option A — AppImage:** Download the `.AppImage`, run `chmod +x Avatarana_*.AppImage && ./Avatarana_*.AppImage`.
- **Option B — Native `pacman` package (`PKGBUILD`):**
  ```bash
  curl -LO https://raw.githubusercontent.com/ADISOLARPROBE/avatarana/master/packaging/arch/PKGBUILD
  makepkg -si
  ```
  Installs `avatarana-desktop`, `avatarana-native-host`, `avatarana`, `avatarana-remote-server`, desktop launcher, and `browser-extensions/` under `/usr/share/avatarana/`.

<details>
<summary><b>How to Uninstall</b></summary>

- **Windows:** Remove **Avatarana** from **Settings → Apps** (automatically unregisters browser bridge). For portable ZIP, run `.\packaging\windows\unregister-native-host.ps1` and delete the folder.
- **macOS:** Run `./unregister-native-host.sh`, then move `Avatarana.app` to Trash.
- **Linux (`.deb`):** `sudo apt remove avatarana`. **Arch (`PKGBUILD`):** `sudo pacman -R avatarana`. **AppImage:** Delete the file.

*(Your downloaded files are never deleted.)*
</details>

---

## Avatarana vs IDM

A clear side-by-side comparison grouped by category:

### General & Platform
| Feature | Avatarana | IDM (Internet Download Manager) |
| :--- | :---: | :---: |
| Price | **Free** | Paid license |
| Source Code | **Open Source** (MIT / Apache-2.0) | Closed source |
| Operating Systems | **Windows, macOS & Linux** | Windows only |
| Modern Dark UI & Mini Popup | **Yes** (Tauri 2 + React) | Classic Win32 UI |

### Speed & Download Engine
| Feature | Avatarana | IDM |
| :--- | :---: | :---: |
| Multi-Connection Downloads | ✅ Adaptive (1–32 streams) | ✅ Dynamic (1–32 connections) |
| Auto Speed Optimization | ✅ Rolling throughput + host cache | ✅ Dynamic segmentation |
| Slow-Connection Recovery | ✅ Proactive tail work-stealing | ✅ Dynamic reassignment |
| Multi-Source Mirrors | ✅ ETag/size-verified EMA routing | ✅ Supported |
| Disk Writing | ✅ Double-buffered async positional I/O | Proprietary temp-part merge |
| Pause, Resume & Crash Recovery | ✅ SQLite segments + ETag/Last-Modified | ✅ Supported |
| Small-File Fast Lane (≤ 5 MiB) | ✅ Built-in anti-starvation | Queue scheduler |

### Power Tools & Automation
| Feature | Avatarana | IDM |
| :--- | :---: | :---: |
| Browser Extensions | ✅ Chrome, Brave, Edge, Opera GX, Firefox | ✅ Chrome, Edge, Firefox, etc. |
| Media Grabber (HTTP / HLS / DASH) | ✅ + optional `yt-dlp` / `ffmpeg` | ✅ Video panel |
| **YouTube Clip / Timestamp Download** | ✅ Start/End range + live extension capture | ❌ |
| **Instagram Reels & Post Downloader** | ✅ Public Reels/videos, batch & desktop/extension | Limited |
| **File Handling & Default Apps** | ✅ Per-category custom app & post-download action | Basic |
| Website Crawler / Site Grabber | ✅ Depth/page limits + `robots.txt` | ✅ Site Grabber |
| Batch URL Patterns | ✅ `[001..020]`, `[a..f]` | ✅ Wildcards |
| **Hugging Face Model Downloader** | ✅ Repo browser, mirror & token support | ❌ |
| **Remote ZIP Preview** | ✅ Peek contents before downloading | ❌ |
| **BitTorrent / Magnet Support** | ✅ Built-in + drag-and-drop `.torrent` + sequential | ❌ |
| **CLI, HTTP API & MCP Server** | ✅ Built-in | ❌ |
| **WASM Plugin Sandbox** | ✅ Sandboxed hooks (`wasmi`) | ❌ |
| DRM / Paywall Bypass | ❌ Refused by design | ❌ |

---

## Performance Benchmarks

Measured in `--release` mode via [`performance_benchmark.rs`](crates/avatarana-app/tests/performance_benchmark.rs) against a controlled local `axum` chunked/throttled test server (before vs. after engine optimization):

| Test Scenario | Before | After | Gain |
| :--- | :---: | :---: | :---: |
| **32 MiB @ 4 KiB chunks (`1 conn`)** | 662.2 ms · 48.33 MiB/s | 150.5 ms · 212.56 MiB/s | **4.40× faster** |
| **32 MiB @ 4 KiB chunks (`4 conns`)** | 225.1 ms · 142.17 MiB/s | 122.1 ms · 262.01 MiB/s | **1.84× faster** |
| **32 MiB @ 4 KiB chunks (`8 conns`)** | 304.2 ms · 105.18 MiB/s | 129.3 ms · 247.52 MiB/s | **2.35× faster** |
| **32 MiB @ 4 KiB chunks (`16 conns`)** | 819.6 ms · 39.04 MiB/s | 157.3 ms · 203.45 MiB/s | **5.21× faster** |
| **16 MiB BDP-Limited WAN (auto)** | 1518.2 ms · 10.54 MiB/s | 717.1 ms · 22.31 MiB/s | **2.12× faster** |
| **12 MiB Straggler (`4 conns`)** | 1156.8 ms · 10.37 MiB/s | 1051.7 ms · 11.41 MiB/s | **1.10× faster** |
| **Concurrent (`4×8 MiB + 1×256 KiB`)** | 1962.4 ms · 16.43 MiB/s | 746.4 ms · 43.21 MiB/s | **2.63× throughput** |
| **Small-file latency under load** | 1005.3 ms | 60.5 ms | **16.6× lower latency** |

---

## Key Features

- **Adaptive Engine:** Size-aware starting streams (`1–16`), live throughput scaling, diminishing-returns cap, `HTTP 429 Retry-After` backoff, and cached optimal concurrency per host.
- **Zero-Merge Disk I/O:** Writes directly to final byte offsets using double-buffered `spawn_blocking` positional writes (`seek_write` on Windows / `write_all_at` on Unix) + 1 MiB buffered SHA-256 verification.
- **Crash-Safe Resume:** SQLite segment tracking with `If-Range`, `ETag`, and `Last-Modified` validation before resuming.
- **Instant Mini Window:** Native popup with live throughput graph, per-stream progress slices, speed limiter, and completion actions (toggle visibility in **Settings → General**).
- **YouTube Clip / Timestamp Download:** Select a start/end range (`MM:SS` or `HH:MM:SS`) in **Media Grabber** or directly inside the **browser extension floating panel** with one-click **Set Start (Now)** / **Set End (Now)** buttons and automatic `?t=` timestamp detection.
- **Instagram Downloader:** Inspect and queue publicly accessible Instagram Reels and videos in single or batch mode, with thumbnail previews, carousel selection, and native destination folder selection (also detected automatically in the browser extension). *Private, login-gated, and DRM-protected posts are never bypassed.*
- **Expanded Settings (14 Categories):** Obsidian/white toggle-switch UI covering General (including **Language**), Connection & Speed (Snail Mode, timeouts, User-Agent), Files & Folders, **File Handling** (per-category default apps & after-download actions), Browser Interception Rules, Proxy & Network, Media Capture, Instagram Downloader, Automation, Scheduler & Night Mode, Torrents, Notifications, and Advanced & Maintenance (SQLite integrity check, VACUUM, history cleanup, settings export/import, open logs folder).
- **Native Browse & Folder Validation:** OS-native folder picker across all drives (C:, D:, E:, external drives), writability validation, and **Reset to Default** on the default folder, category folders (including **Images**), Instagram folder, and the **New Download** dialog.
- **Responsive Category Folders:** Single-row sculpted matte folder cards (**Archives, Documents, Images, Music, Other, Programs, Videos**) that scale smoothly with zero wrapping.
- **Built-In Power Tools:** Hugging Face model browser, Media Grabber (no history saved), Website Crawler, Batch URL generator, Remote ZIP peek, BitTorrent (drag-and-drop `.torrent` + sequential mode), Queues & Scheduler, CLI, MCP Server, and optional Remote HTTP API.
- **Separate Release Workflows:** Dedicated GitHub Actions pipelines for [Windows](.github/workflows/windows.yml), [Linux](.github/workflows/linux.yml), and [macOS](.github/workflows/macos.yml).

---

## Browser Extensions

Unpacked Manifest V3 extensions live in [`browser-extensions/`](browser-extensions/):

| Browser | Address Bar | Folder to Load |
| :--- | :--- | :--- |
| **Google Chrome** | `chrome://extensions` | `browser-extensions/chromium` |
| **Microsoft Edge** | `edge://extensions` | `browser-extensions/chromium` |
| **Brave** | `brave://extensions` | `browser-extensions/brave` |
| **Opera GX** | `opera://extensions` | `browser-extensions/opera-gx` |
| **Mozilla Firefox** | `about:debugging#/runtime/this-firefox` | `browser-extensions/firefox` *(manifest.json)* |

> Enable **Developer mode** in Chromium browsers, then click **Load unpacked** and pick the folder above.

---

## Architecture

<details>
<summary><b>Click to expand project layout</b></summary>

```text
avatarana/
├── apps/
│   ├── desktop/            # Tauri 2 + React + TypeScript + Tailwind UI
│   ├── native-host/        # Browser Native Messaging stdio bridge
│   ├── cli/                # CLI tool + MCP server
│   └── remote-server/      # Optional Bearer-token HTTP API server
├── browser-extensions/     # Manifest V3 extensions (chromium, brave, opera-gx, firefox)
├── crates/
│   ├── avatarana-domain/   # Core models, errors, settings, lifecycle state machine
│   ├── avatarana-http/     # Connection pooling, probing, HTTP 429 & mirror validation
│   ├── avatarana-segments/ # Adaptive concurrency, work stealing, buffered positional I/O
│   ├── avatarana-storage/  # Temp part files, conflict policies, SHA-256 verification
│   ├── avatarana-engine/   # Download scheduler, fast lane, host cache, recovery
│   ├── avatarana-database/ # SQLite persistence & migrations
│   ├── avatarana-media/    # Media classification & external tool adapters
│   ├── avatarana-streaming/# HLS / DASH manifest parsing & DRM detection
│   ├── avatarana-crawler/  # Depth-limited website file grabber
│   ├── avatarana-torrent/  # BitTorrent tracker & peer-wire engine
│   ├── avatarana-plugin/   # Sandboxed WASM plugin runtime (wasmi)
│   ├── avatarana-remote/   # Scoped Bearer auth & rate-limited remote API
│   ├── avatarana-security/ # URL/SSRF validation & path sanitization
│   ├── avatarana-browser/  # Framed Native Messaging codec
│   └── avatarana-app/      # Orchestration facade, batch, ZIP peek, Hugging Face
├── migrations/             # SQLite schema migrations
├── packaging/
│   ├── windows/            # PowerShell packager, NSIS hooks, Native Host scripts
│   ├── macos/              # .app packager, ad-hoc signing, icon & Native Host scripts
│   └── arch/               # Arch Linux PKGBUILD
└── .github/workflows/      # CI + Windows (setup.exe) / macOS (.dmg) / Linux (.deb/.AppImage)
```
</details>

---

## Build from Source

**Prerequisites:** Rust (stable, see `rust-toolchain.toml`), Node.js 20+, and `pnpm` 10+.
- **Windows:** Visual Studio Build Tools (C++ workload) + WebView2
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)
- **Linux (Ubuntu/Debian):** `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`

```bash
# 1. Build frontend
pnpm --dir apps/desktop install
pnpm --dir apps/desktop run build

# 2. Verify formatting, lints, and tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release

# 3. Build release binaries
cargo build --release -p avatarana-desktop -p avatarana-native-host -p avatarana-cli -p avatarana-remote-server
```

---

## Security & Compliance

- **No DRM / Paywall Bypass:** Encrypted or protected streams are detected and refused.
- **SSRF & Path Safety:** Strict URL scheme/host checks and filename sanitization against path traversal.
- **Validated Native Messaging:** Framed, size-capped, schema-validated browser ↔ desktop messages.
- **Privacy First:** Zero telemetry, no credential/cookie harvesting, and no saved Media Grabber history.

See [SECURITY.md](SECURITY.md) for responsible disclosure.

---

## Contributing & License

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).

Dual-licensed under either **[MIT License](LICENSE-MIT)** or **[Apache License, Version 2.0](LICENSE-APACHE)** at your option. See [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for dependency notices.
