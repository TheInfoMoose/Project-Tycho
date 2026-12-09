## Problem Description
Phase 4C review F4: components/bar/src/ui.rs:529-531,622-643 & lib.rs:628-648. apply_snapshot unconditionally passes WIDE_BAR_WIDTH_PX (1920) to format_bar_summary instead of live window/monitor width, bypassing <=800px narrow compacting; network_btn also renders trailing ' BT' adjacent to the dedicated bluetooth_btn.

## Reproduction Steps
1. Inspect `components/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/bar`
