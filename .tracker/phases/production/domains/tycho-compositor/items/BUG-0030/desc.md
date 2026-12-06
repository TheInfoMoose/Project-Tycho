## Problem Description
Phase 2 review Finding 1 (origin: coder). In state.rs:582,593-631,807-826 and shell.rs:93-111: clicking/touching an OnDemand layer surface calls focus_on_demand_layer_surface, but the layer surface's very next wl_surface.commit invokes arrange_layers_and_resnap -> refresh_keyboard_focus(), which only preserves Exclusive layers and immediately steals keyboard focus back to the active workspace xdg_toplevel. Track on_demand_layer_focus: Option<WlSurface> and preserve it until cleared by window click/focus, workspace switch, exclusive layer, or layer unmap/interactivity change.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
