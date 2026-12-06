## Problem Description
Phase 2 review Finding 7 (origin: coder). In state.rs:406-412,516-537,1333-1346: sync_active_workspace_space calls space.map_element(window, loc, false) without calling reapply_active_workspace_z_order(), so mapping a new Tiled window onto a workspace with an existing Fullscreen or Floating window stacks the Tiled window on top. Also poll_ipc focus-only changes between overlapping floating windows do not update floating_z_order or re-apply z-order.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
