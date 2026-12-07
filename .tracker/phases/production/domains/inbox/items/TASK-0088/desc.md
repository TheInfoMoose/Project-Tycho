## Problem Description
Imported from roadmap step `STEP 3I`: Poll child.try_wait() during tycho-session start readiness discovery (wait_for_compositor_ready_while) and post-ready liveness check to fail fast on crashes and prevent wrong-compositor attach on SocketInUse (BUG-0055, FEAT-0020, TASK-0007)
- Step ID: `STEP 3I`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/session-entry/src/{ipc`
  - `main}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
