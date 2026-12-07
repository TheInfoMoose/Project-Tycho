## Problem Description
xwayland_bridge.rs:471-623 only tests xft_dpi_for_scale and global hiding; add regression tests for managed X11 map_window_request/surface_associated lifecycle, floating configure_request WorkspaceSet sync, override-redirect on_commit/z-order, and disconnected cleanup.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
