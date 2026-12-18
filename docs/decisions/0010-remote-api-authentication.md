# ADR 0010: Remote API Authentication & Network Binding

## Status
Accepted

## Decision
Keep the optional Axum `/api/v1/*` remote control server (`avatarana-remote-server`) disabled by default in desktop mode and bound strictly to `127.0.0.1:8787` unless `--allow-remote-bind` is explicitly passed. Authenticate every request with SHA-256 hashed Bearer tokens compared via constant-time `subtle::ConstantTimeEq`, enforce per-endpoint `ApiScope`, apply per-token rate limiting, and record decisions in `security_audit_logs`.
