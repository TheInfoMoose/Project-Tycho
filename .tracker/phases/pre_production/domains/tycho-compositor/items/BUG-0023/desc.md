## Problem Description
From phase-1-2 review (F4, state.rs:386-409,739-745). sync_active_workspace_space iterates unordered HashMap tile_to_window when remapping active-workspace windows into Space, scrambling z-order so floating or fullscreen windows can be buried under tiled windows after workspace switch. Sort remapped windows deterministically (tiled -> floating -> fullscreen, focused last) and call request_redraw() when handle_pointer_button raises a window.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
