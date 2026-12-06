## Problem Description
From phase-1-2 review (F3, state.rs:836-862, main.rs:182-184,229-234,305-310). resize_output passes raw physical (clamped_w, clamped_h) into workspaces.set_output_dimensions while arrange_layers_and_resnap sets logical usable_area from LayerMap, causing 2x oversized fullscreen configures and misaligned winit pointer hit-testing when scale_factor != 1.0, plus duplicate xdg_toplevel.configure events on every resize. Convert physical size to logical via scale_factor, emit a single configure pass via arrange_layers_and_resnap, and sync initial winit scale in main.rs.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
