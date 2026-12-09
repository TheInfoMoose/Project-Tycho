## Problem Description
Confirmed pre-release audit finding.

- `components/tycho-control/src/tui.rs:186-378,461,758` runs blocking IPC and CLI subprocesses synchronously on the TUI event thread, freezing the UI during refreshes/mutations.
- `components/tycho-control/src/bridge.rs:500-554` runs 6 sequential queries (1 IPC + 5 subprocesses) inside `snapshot()`.

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
