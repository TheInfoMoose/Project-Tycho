## Problem Description
F6 (Phase 4C.1 review): components/osd/src/ui.rs:29-38 defines next_reconnect_backoff_ms which is tested in osd_compositor_ipc_eof_backoff_avoids_spin_loop (lines 822-883) but never called by run_compositor_ipc_session_loop_with_backoff (lines 125-131); the live socket test only covers immediate-EOF and never exercises valid-frame backoff reset.

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
