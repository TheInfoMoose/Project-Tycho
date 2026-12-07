## Problem Description
Phase 3B review F3 (components/session-entry/src/main.rs:356-387, ipc.rs:160-207,343-410): run_start connects to an already-listening --socket before spawned child exits with SocketInUse, attaches to the wrong compositor, then runs stop_session_target() when child.wait() fails. Reject already-listening socket before spawn and/or verify SO_PEERCRED PID == child.id(), and add a delayed-exit child test.

## Reproduction Steps
1. Inspect `components/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/session-entry`
