## Problem Description
Confirmed pre-release audit finding.

- `components/session-entry/src/lib.rs:290-301` `execute_startup_profile` sends `SwitchWorkspace`/`ApplyZonePreset`, spawns detached apps asynchronously, and immediately advances to the next workspace before windows map.
- `components/session-entry/src/main.rs:447-455` blocks on `child.wait()` with zero `SIGTERM`/`SIGHUP`/`SIGINT` signal handler for clean session teardown.

## Reproduction Steps
1. Inspect `components/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/session-entry`
