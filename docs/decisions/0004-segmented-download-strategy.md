# ADR 0004: Segmented Download Strategy

## Status
Accepted

## Context
Segmented HTTP downloading can speed up large transfers when servers support byte ranges, but can fail or degrade performance on servers that ignore ranges or cap connections.

## Decision
Probe server capabilities (`HEAD` with `GET Range: bytes=0-0` fallback), require `206 Partial Content` for range requests, enforce a minimum segment size before splitting, and fall back safely to single-stream downloads when ranges are unsupported or length is unknown.

## Consequences
- Disjoint inclusive byte ranges are written concurrently into a preallocated `.avatarana.part` file.
- Resume strictly validates `ETag`, `Last-Modified`, and `Content-Length` before reusing partial bytes.
