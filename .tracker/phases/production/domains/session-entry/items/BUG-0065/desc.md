## Problem Description
components/session-entry/src/ipc.rs:138-157,711-721: is_process_alive only calls kill(pid, 0), which returns 0 for unreaped Linux zombies. Non-bash callers (sh/dash, Rust, C, systemd) running tycho-session wait-ready --pid hang for --timeout-ms instead of failing fast with CompositorExited. Fix: inspect /proc/{pid}/stat state char ('Z'/'X') after kill(pid, 0) == 0 and add an unreaped-child zombie test.

## Reproduction Steps
1. Inspect `components/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/session-entry`
