## Problem Description
In components/session-entry/src/lib.rs (lines 306-322, 346-364), query_workspace_window_count returns 0 on GetWorkspaces IPC error, so a transient pre-spawn error on a non-empty workspace can prematurely satisfy wait_for_map. Return Option<usize> instead.

## Reproduction Steps
1. Inspect `crates/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/session-entry`
