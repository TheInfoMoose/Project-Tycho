## Problem Description
Imported from roadmap step `STEP 1J`: Harden IpcServer read cap, exact 65536-byte framing, non-blocking write queues & mutation events, and add WorkspaceSet output-dimension, app_id, and focus helpers (BUG-0016, BUG-0009, BUG-0010, BUG-0011)
- Step ID: `STEP 1J`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/tycho-compositor/src/{ipc`
  - `layout_bridge}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
