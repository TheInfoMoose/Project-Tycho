## Problem Description
Phase 1 Review Finding F2 (`components/tycho-compositor/src/state.rs:189-229`, `components/tycho-compositor/src/shell.rs:177-179`).

`XdgShellHandler::new_toplevel` calls `map_toplevel` immediately on `xdg_surface.get_toplevel` before the Wayland client has sent `set_app_id`, `set_title`, or its initial empty `wl_surface.commit`. As a result, `app_id` is always read as `""` and `title` as `None` for real Wayland clients (breaking `StartupRule` matching and `GetState`/`FocusChanged` `app_id` reporting), no later `set_app_id` update is synced to `WorkspaceSet`, and `send_configure()` fires prior to the client's initial commit.

Fix sketch: Track newly created toplevels as pending until their initial `CompositorHandler::commit`, then read `app_id`/`title`, invoke `workspaces.map_window`, apply configure + `Space` placement, and sync subsequent `set_app_id` updates. Blast radius: `state.rs`, `shell.rs`, `layout_bridge.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
