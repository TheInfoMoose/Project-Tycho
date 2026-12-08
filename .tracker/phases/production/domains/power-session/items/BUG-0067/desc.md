## Problem Description
components/power-session/src/ui.rs:408-414: gtk4-layer-shell responds to zwlr_layer_surface_v1.closed by calling gtk_window_destroy(), emitting destroy without close-request. Wiring main_loop.quit() only to connect_close_request leaves tycho-power-session --menu lingering and holding the toggle socket on output disconnect or compositor teardown. Fix: also wire window.connect_destroy to clear_active_window() and main_loop.quit() idempotently.

## Reproduction Steps
1. Inspect `components/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/power-session`
