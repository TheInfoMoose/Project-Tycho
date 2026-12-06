## Problem Description
Phase 1 Review Finding F3 (`components/tycho-compositor/src/state.rs:471-491`, `components/tycho-compositor/src/layout_bridge.rs:308-338`).

`TychoCompositorState::resize_output` updates `self.output` and calls `arrange_layers_and_resnap` (`sync_usable_area`), which updates `usable_width`/`usable_height` in `WorkspaceSet` but never updates `output_width` or `output_height`. After any output resize (e.g., resizing the `winit` host window), `full_output_rect()` (fullscreen sizing), `GetState`/`GetOutputs` IPC responses, `arrange_layers_and_resnap` fallback dimensions (`state.rs:303`), and `winit` `PointerMotionAbsolute` coordinate scaling (`main.rs:321-323`) remain permanently stale at the initial boot dimensions.

Fix sketch: Add `WorkspaceSet::set_output_dimensions(width, height)` (updating `output_width`, `output_height`, and recalculating fullscreen/usable rects) and invoke it in `TychoCompositorState::resize_output` before `arrange_layers_and_resnap`. Blast radius: `layout_bridge.rs`, `state.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
