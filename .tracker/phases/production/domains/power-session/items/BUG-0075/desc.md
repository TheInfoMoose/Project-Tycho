## Problem Description
In components/power-session/src/ui.rs:416-455, run_power_menu exits main_loop synchronously inside connect_close_request and calls run_deferred_menu_action without calling gdk::Display::flush() or sync(), allowing zwlr_layer_surface_v1.destroy to sit unflushed while systemctl suspend blocks or swaylock starts. Call display.sync() or flush() after drop(window) before running the deferred action.

## Reproduction Steps
1. Inspect `components/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/power-session`
