## Problem Description
From phase-1-2 review (F7, main.rs:240-255,280-288). WinitEvent::Redraw sends layer.send_frame callbacks to layer surfaces, but render_output passes [&state.space] and &[] custom elements so zwlr_layer_shell_v1 surfaces (display-wallpaper in Phase 3; bar/launcher/osd in Phase 4) never render in nested winit. Collect layer_map_for_output render elements around state.space in run_winit.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
