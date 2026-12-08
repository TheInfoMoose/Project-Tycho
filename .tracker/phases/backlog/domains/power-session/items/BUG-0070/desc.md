## Problem Description
components/power-session/src/ui.rs:15,303,332: MIN_MENU_WIDTH_PX (230) is applied via width_request, but MAX_MENU_WIDTH_PX (360) is only printed in format_menu_dry_run_summary and never enforced on the GTK container/window (max_width_chars=28 scales with font metrics). Fix: enforce 360px upper width clamp in GTK 4 container.

## Reproduction Steps
1. Inspect `crates/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/power-session`
