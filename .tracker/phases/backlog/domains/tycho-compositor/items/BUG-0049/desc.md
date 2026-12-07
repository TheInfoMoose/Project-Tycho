## Problem Description
Phase 2C review (Card 2): cleanup_xwayland_state (xwayland_bridge.rs:325-328), unmap_x11_window (xwayland_bridge.rs:285), and unmap_toplevel (state.rs:755) discard the layout commits returned by self.workspaces.unmap_window(tile_id). sync_active_workspace_space() only updates Space element origins without calling apply_window_rect() / send_configure(), leaving surviving co-tiled Wayland/X11 windows stuck at stale dimensions. Collect Ok(commits), deduplicate via deduplicate_commits, and call apply_window_rect(id, rect) for each moved tile.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
