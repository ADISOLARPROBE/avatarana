# Avatarana Browser Extensions & Automatic Media Detection

Avatarana provides WebExtensions (Manifest V3) for **Google Chrome**, **Brave**, **Microsoft Edge**, **Mozilla Firefox**, and **Opera GX**, paired with a validated Native Messaging host (`avatarana-native-host`) and the Avatarana Desktop application (`avatarana-desktop`).

## Architecture Overview

1. **Content Script & Floating Download Pill (`apps/extension-overlay` -> `content-panel.js`)**
   - `mediaDetector.ts` observes HTML5 `<video>` and `<audio>` elements via event-driven listeners (`play`, `playing`, `pause`, `ended`, `loadedmetadata`, `durationchange`, `emptied`), `MutationObserver`, and SPA navigation events (`popstate`, `hashchange`, `yt-navigate-finish`) — with zero continuous polling.
   - Extracts title (`aria-label`, `title`, `document.title`), poster/OpenGraph thumbnail (validated `http://`/`https://` only), duration, source URL, and Encrypted Media Extensions (`mediaKeys`) DRM presence.
   - `FloatingPanel.tsx` renders inside an isolated Shadow DOM container (`#avatarana-floating-host`) anchored near the top-right (`top: 72px; right: 18px`) so it never covers video player transport controls. Supports multi-stream tabs, real format/quality selection, audio-only toggle, dismiss, per-site disable, and live download progress.

2. **Background Worker & Network Coordinator (`media-coordinator.js` + `background.js`)**
   - Passively observes accessible media requests (`video/*`, `audio/*`) and streaming manifests (HLS `.m3u8`, DASH `.mpd`) via `webRequest` without mutating traffic or reading cookies/credentials.
   - Filters segment chunks (`.ts`, `.m4s`, `seg-*`) and deduplicates repeated media events per tab.
   - Intercepts brand-new file downloads (`downloads.onCreated` / `onDeterminingFilename`) while blocking browser history replays, handing them directly to Avatarana's compact download window.

3. **Native Messaging Host & Loopback Desktop Bridge**
   - `avatarana-native-host` speaks 4-byte length-prefixed Native Messaging stdio with strict 1 MiB framing limits, protocol version checks, and URL/SSRF validation.
   - Forwards requests over an authenticated `127.0.0.1` loopback bridge (`desktop-bridge.json` + 256-bit constant-time `x-avatarana-bridge-token`), waking `avatarana-desktop --mini-only` on demand so only the compact download dialog appears without loading the full dashboard window.

## Browser Compatibility

| Browser | Extension Package | Native Host Registry Key (Windows) | Floating Button | Status |
| --- | --- | --- | --- | --- |
| Google Chrome (114+) | `browser-extensions/chromium` | `HKCU\Software\Google\Chrome\NativeMessagingHosts\org.avatarana.host` | Yes (Shadow DOM) | Supported |
| Brave | `browser-extensions/brave` | `HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\org.avatarana.host` | Yes (Shadow DOM) | Supported |
| Microsoft Edge | `browser-extensions/chromium` | `HKCU\Software\Microsoft\Edge\NativeMessagingHosts\org.avatarana.host` | Yes (Shadow DOM) | Supported |
| Mozilla Firefox (109+) | `browser-extensions/firefox` (`extension@avatarana.org`) | `HKCU\Software\Mozilla\NativeMessagingHosts\org.avatarana.host` | Yes (Shadow DOM) | Supported |
| Opera GX | `browser-extensions/opera-gx` | `HKCU\Software\Opera Software\NativeMessagingHosts\org.avatarana.host` | Yes + GX Sidebar | Supported |

## Setup, Repair & Clean Uninstall

- **Automatic Windows Setup / Repair**: Open **Avatarana → Settings → Browser Integration** and click **Configure / Repair Browsers** (or run `packaging\windows\register-native-host.ps1`). Avatarana detects installed browsers, writes both Chromium (`allowed_origins`) and Firefox (`allowed_extensions`) Native Messaging manifests, registers `HKCU` keys, and runs a live stdio `ping` check against `avatarana-native-host.exe`.
- **Browser Extension Approval**: Browser security policies require explicit user consent to enable extensions. Load or approve the extension in `chrome://extensions`, `edge://extensions`, `about:debugging#/runtime/this-firefox` (or signed `.xpi`), or `opera://extensions`.
- **Clean Uninstall**: Click **Remove Host Registrations** in **Settings → Browser Integration** or run `packaging\windows\unregister-native-host.ps1`. Only Avatarana-owned registry entries (`org.avatarana.host`, optional `Run\Avatarana`) and Native Messaging manifests are deleted; user downloads and browser profiles are never touched.

## Security & Known Limitations

- **No DRM or Encryption Circumvention**: Streams using Encrypted Media Extensions (`video.mediaKeys`), HLS `#EXT-X-KEY` encryption (`METHOD != NONE`), FairPlay/Widevine/PlayReady keys, or DASH `<ContentProtection>` / `cenc:pssh` are automatically flagged and blocked from downloading.
- **Paywalled / Authenticated Streams**: Avatarana does not collect cookies or login tokens (`--no-cookies`). Private streams requiring session cookies return an access/expiration error.
- **MediaSource (`blob:`) Players**: When a page uses MediaSource (`blob:`) playback without exposing a direct `.m3u8`/`.mpd` manifest, Avatarana probes public page URLs via optional user-installed `yt-dlp` (`Settings → Media Capture`).
- **SSRF & Scheme Guards**: All browser requests validate `http://`/`https://` schemes and reject loopback, `localhost`, `.local`, `.internal`, and private/link-local/metadata IPs (`127.0.0.1`, `169.254.169.254`, RFC1918).
