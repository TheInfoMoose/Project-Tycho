## Problem Description
Phase 5A review F10 (components/osd/src/main.rs:158-168,201-219, rust_ui.rs:721-726,910; sibling of BUG-0141): parse_args does not reject --benchmark-frames combined with --dry-run or --backend gtk4, and run_rust_ui_osd_daemon passes static config effective_width instead of compositor-configured wayland_state.width to present_osd_event.

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
