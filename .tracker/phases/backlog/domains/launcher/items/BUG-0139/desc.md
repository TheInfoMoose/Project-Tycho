## Problem Description
F5 (Phase 4C.1 review): components/launcher/src/ui.rs:721-785 (populate_list) and 1185-1246 (populate_results) reset selection to index 0 on category switch or query change without calling scrolled.vadjustment().set_value(0.0), leaving row 0 selected off-screen above the viewport when repopulating a long list.

## Reproduction Steps
1. Inspect `crates/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/launcher`
