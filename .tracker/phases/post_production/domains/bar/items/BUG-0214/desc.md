## Problem Description
In components/bar/src/ui.rs (lines 658-683, 1245-1250), connect_close_request and connect_destroy quit main_loop whenever !closing_flag.get(). On multi-monitor hot-unplug, zwlr_layer_surface_v1.closed can fire before GDK monitors::items-changed sets closing=true, exiting tycho-bar on all remaining monitors. Remove the closed entry from entries and quit only when no live monitor bars remain.

## Reproduction Steps
1. Inspect `components/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/bar`
