## Problem Description
Imported from roadmap step `STEP 2R`: Add end-to-end XWayland lifecycle tests covering managed window mapping, floating configure_request sync, override-redirect on_commit + z-order, and disconnected cleanup (TASK-0072, FEAT-0024)
- Step ID: `STEP 2R`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `components/tycho-compositor/{Cargo.toml`
  - `Cargo.lock}`
  - `components/tycho-compositor/src/xwayland_bridge.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
