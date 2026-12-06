## Problem Description
From phase-1-2 review (F8, state.rs:321,343). map_toplevel and unmap_toplevel unconditionally call broadcast_focus_changed() even when a window maps onto or closes on an inactive workspace without changing active focus. Compare workspaces.focused_window() before and after map_window/unmap_window.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
