## Problem Description
Phase 4C review F8: components/launcher/src/ui.rs:754-839,1117-1205. Neither run_app_menu nor run_spotlight connects list_box.connect_row_selected, so single-clicking row N then pressing Return launches the stale selected_index/selected_idx (e.g. row 0). Up/Down selects rows without scrolling ScrolledWindow to keep the active row visible.

## Reproduction Steps
1. Inspect `components/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/launcher`
