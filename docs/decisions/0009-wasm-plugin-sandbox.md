# ADR 0009: WASM Plugin Sandbox

## Status
Accepted

## Decision
Run third-party plugins inside `wasmi` with strict fuel budgets (CPU instruction limits) and `StoreLimits` (8 MiB memory cap), zero ambient filesystem or network host imports, SHA-256 binary integrity checks on every hook invocation, and explicit user enablement (disabled by default on install).
