## Problem Description
Imported from roadmap step `STEP 1K`: Defer xdg_toplevel mapping until initial wl_surface.commit, sync resize_output dimensions, isolate active-workspace Space, sync Fullscreen/Activated states, and add Wayland protocol round-trip tests (BUG-0009, BUG-0010, BUG-0011, BUG-0014, TASK-0044)
- Step ID: `STEP 1K`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `components/tycho-compositor/Cargo.toml`
  - `components/tycho-compositor/src/{state`
  - `shell}.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
