## Problem Description
F7 (Phase 4C.1 review): components/bar/src/ui.rs:343-379 resets backoff = 250ms unconditionally after connect + subscribe write before reading any valid JSON event line. Immediate EOF causes indefinite 250ms reconnects instead of backing off to 5s.

## Reproduction Steps
1. Inspect `crates/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/bar`
