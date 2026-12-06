## Problem Description
Phase 2 review Finding 4 (origin: coder). In capture.rs:471-515,526-676: composite_surface_tree_software runs inside the 4th (post-order) closure of with_surface_tree_downward, causing parent surfaces to overwrite child subsurfaces; pre-order traversal omits SubsurfaceCachedState::location (placing positioned subsurfaces at (0,0)); and collect_software_surfaces omits mapped xdg_popup surfaces from state.popups.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
