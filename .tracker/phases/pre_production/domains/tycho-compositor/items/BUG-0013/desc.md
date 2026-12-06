## Problem Description
Phase 1 Review Finding F6 (`components/tycho-compositor/src/main.rs:173-175,223-272,320-332`).

`run_winit` has four runtime defects affecting nested `[USER] 1G` execution:
1. `WinitEvent::Redraw` unconditionally calls `backend.window().request_redraw()` (line 271), causing an unthrottled idle redraw loop.
2. `render_output` (line 238) only renders `[&state.space]`, omitting `zwlr_layer_shell_v1` surfaces from `layer_map_for_output`.
3. `PointerMotionAbsolute` and `PointerButton` only update `InputRouter` fields and never forward events to `state.seat.get_pointer()`, focus clicked windows, or invoke `drag_floating_window`.
4. CLI `--width` and `--height` flags are ignored unless `window_size()` is negative.

Fix sketch: Pass requested inner size to `winit::init_from_attributes`, forward pointer events to `seat.get_pointer()` (with click-to-focus and floating drag), compose layer-shell elements in `render_output`, and request redraw only on damage/commit/input. Blast radius: `main.rs`, `state.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
