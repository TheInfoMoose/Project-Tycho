## Problem Description
In components/tycho-compositor/src/capture.rs:566-573 (composite_surface_tree_software), the pre-order closure only adds view.offset when guard.view() is Some, dropping SubsurfaceCachedState::location for positioned bufferless container subsurfaces.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
