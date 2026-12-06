## Problem Description
In `scripts/measure-baseline.sh:141`, `select_top_compositor_shell` lists `cosmic-workspaces` (17 chars) without its 15-char Linux `TASK_COMM_LEN` truncation `cosmic-workspac`, unlike the other >15-char entries (`tycho-composito`, `tycho-notificat`, `cosmic-notifica`). On Linux, `ps -o comm=` truncates `cosmic-workspaces` to `cosmic-workspac`, causing it to be silently skipped. Fix by auto-registering `substr(names[i], 1, 15)` for any entry >15 chars in the `BEGIN` loop (or adding `cosmic-workspac`) and adding a `--self-test` case.

## Reproduction Steps
1. Inspect `crates/desktop`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/desktop`
