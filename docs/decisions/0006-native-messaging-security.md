# ADR 0006: Browser Native Messaging Security

## Status
Accepted

## Decision
Use Chromium/Firefox 4-byte native-endian length-prefixed JSON framing (`avatarana-browser` + `avatarana-native-host`) capped at 1 MiB per frame. Every URL is validated for `http`/`https`, filenames are sanitized against traversal and Windows reserved names, and host manifests restrict `allowed_origins` to the registered extension ID.
