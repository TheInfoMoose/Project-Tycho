## Problem Description
components/screenshot-capture/bin/tycho-capture:701 uses raw kill -0 instead of pid_is_alive for immediate post-launch liveness check, which could treat an unreaped zombie as alive. Replace with pid_is_alive.

## Reproduction Steps
1. Inspect `crates/screenshot-capture`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/screenshot-capture`
