## Problem Description
Phase 5A review F7 (components/tycho-files/src/tui.rs:652-661,861-868): render_parent_pane unconditionally runs adjust_scroll(&mut app.parent_scroll, cur_idx, inner_h) every frame, undoing mouse wheel scrolling in the Parent column. Only adjust parent_scroll when current_dir changes.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
