## Problem Description
xwayland_bridge.rs:333-366,459-462: floating X11 configure_request updates Space without syncing WorkspaceSet or clamping w/h >= 1, and XwmHandler::disconnected leaves orphaned X11 entries in x11_window_to_tile, override_redirect_windows, tile_to_window, surface_to_tile, workspaces, and space.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
