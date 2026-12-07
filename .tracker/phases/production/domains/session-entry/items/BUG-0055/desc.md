## Problem Description
components/session-entry/src/main.rs:355-374 & src/ipc.rs:156-192 — wait_for_compositor_ready polls --socket without checking child.try_wait(), causing immediate compositor crashes to stall for the full 10s timeout and allowing SocketInUse failures to attach to a pre-existing compositor on the same socket. Poll child.try_wait() during readiness waiting and verify the child is still alive after readiness succeeds.

## Reproduction Steps
1. Inspect `components/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/session-entry`
