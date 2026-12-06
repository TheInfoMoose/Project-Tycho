## Problem Description
Phase 1 Review Finding F7 (`components/tycho-compositor/src/state.rs:211-219,259-273,314-337`, `components/tycho-compositor/src/shell.rs:206-224`).

`apply_window_rect` only updates `state.size` and never sets or clears `xdg_toplevel::State::Fullscreen`, so clients never receive fullscreen confirmation. Likewise, `map_toplevel` sets `xdg_toplevel::State::Activated` on every new window, and neither `map_toplevel` nor `refresh_keyboard_focus` clears `Activated` on unfocused windows or sets it on newly focused windows.

Fix sketch: Synchronize `xdg_toplevel::State::Fullscreen` in `apply_window_rect` from `workspaces.window_mode(tile_id)`, and update `xdg_toplevel::State::Activated` on old/new focused windows inside `refresh_keyboard_focus`. Blast radius: `state.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
