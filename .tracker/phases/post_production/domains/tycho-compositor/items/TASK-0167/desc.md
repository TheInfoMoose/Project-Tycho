## Problem Description
Confirmed pre-release audit finding (with nuance).

- `IpcServer` is not registered as a `calloop` FD source, causing all 3 backends (`main.rs:185,466`, `drm_backend.rs:683,1552-1563`) to wake at 16 ms (62.5 Hz) while idle and allocate `before_windows` `Vec` on every poll (`state.rs:2007-2018`).
- `apply_window_rect` invokes `reapply_active_workspace_z_order()` inside loops (`state.rs:934-955,1000,1047-1049,1075-1077,1235-1237,1860-1862,2075-2084`), causing `O(n^2 log n)` / `O(n^3)` recomputation.
- `capture.rs:932,957,1004` allocates `OutputDamageTracker`/`GlesRenderbuffer` per screencopy frame (nuance: early-returns at `:924-926` when no screencopy is pending, so normal display frames are unaffected).

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
