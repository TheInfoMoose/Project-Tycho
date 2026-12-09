## Problem Description
Phase 5A review F3 (components/tycho-files/src/tui.rs:1242-1247,1272-1278): run_tui ignores the generation returned by worker.request(...) and _gen in worker.try_recv(), allowing an already-queued older snapshot to overwrite app.current_dir back to the prior directory. Track latest_request_gen and drop stale snapshots.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
