## Problem Description
Phase 1 Review Finding F13 (`components/tycho-compositor/src/shell.rs:420-559`, `components/tycho-compositor/src/state.rs:673-907`).

`layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles` never creates a `zwlr_layer_surface_v1` client or tests `WlrLayerShellHandler` (calling `sync_usable_area` directly on a zero-layer state), and `live_keybind_and_ipc_resize_commit_instant_snap` bypasses `map_toplevel`, `Space`, `tile_to_window`, and the `seat` keyboard filter path — allowing F2, F4, F5, and F7 to pass undetected.

Fix sketch: Add real `wayland-client` protocol round-trip tests creating an `xdg_toplevel` (`set_app_id`/`set_title`/initial commit) and `zwlr_layer_surface_v1` (anchor + `exclusive_zone`), plus tests for keyboard chord interception (`consumed == true`) and active-workspace `Space` isolation. Blast radius: `shell.rs`, `state.rs`, `input.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
