## Problem Description
Phase 2C review (Card 4): map_managed_x11_window (xwayland_bridge.rs:184-186) and mapped_override_redirect_window (xwayland_bridge.rs:383-388) create a new Window::new_x11_window(x11) (which allocates a new monotonic window_id used by PartialEq) and overwrite tile_to_window / override_redirect_windows without calling self.space.unmap_elem(&old_window), leaking an orphaned live Window in Space. Unmap any replaced Window returned by .insert(...) and prune stale surface_to_tile entries for existing_tile_id before re-inserting.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
