# ADR 0007: Media Packaging & DRM Policy

## Status
Accepted

## Decision
Implement native HLS (`.m3u8`) and DASH (`.mpd`) parsing and non-DRM segment assembly in `avatarana-streaming`. Detect DRM markers (`SAMPLE-AES`, FairPlay/Widevine/PlayReady keys, DASH `<ContentProtection>`) and reject DRM-protected streams explicitly without circumvention. Optional external tools (e.g., FFmpeg/yt-dlp) sit behind the `ExternalMediaAdapter` trait and are never bundled without independent license verification.
