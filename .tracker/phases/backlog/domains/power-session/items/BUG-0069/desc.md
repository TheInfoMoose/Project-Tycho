## Problem Description
components/power-session/src/ui.rs:105-116: UID is not exported by default on Linux, so with XDG_RUNTIME_DIR unset every --menu invocation generates a unique tycho-power-session-<pid>.sock path, breaking single-instance toggle dismissal. Fix: read Uid: from /proc/self/status (or USER env) before falling back to PID, and add a unit test.

## Reproduction Steps
1. Inspect `crates/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/power-session`
