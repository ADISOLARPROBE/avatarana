# Security Policy

## Core Security Guarantees

- Only `http` and `https` schemes are accepted by the HTTP download engine.
- TLS certificate verification is always enabled.
- Filenames are sanitized against traversal (`..`), invalid characters, and Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`).
- Output paths are validated to remain inside approved destination directories.
- Sensitive URL query parameters and userinfo credentials are redacted before logging or storing diagnostic events.
- Downloaded files are never executed automatically.
- Resume operations verify resource identity (`ETag`, `Last-Modified`, and `Content-Length`) before appending or writing bytes.

## Reporting a Vulnerability

Please report security issues privately by opening a security advisory or contacting the maintainers directly before public disclosure.
