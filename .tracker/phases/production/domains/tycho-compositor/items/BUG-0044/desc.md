## Problem Description
shell.rs:86-94, state.rs:617-621, xwayland_bridge.rs:242-295: override-redirect X11 windows are skipped by window_for_wl_surface (leaving 0x0 bbox in Space) and buried behind managed windows by reapply_active_workspace_z_order().

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
