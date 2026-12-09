## Problem Description
Phase 5A review F9 (components/osd/src/rust_ui.rs:424-473): max_value_w = usable_w / 2 clips Media play-pause to PLAY-PAUS at both 240px and 260px despite unused gap, and clips 20-char Media labels' ellipsis suffix at 240px. Compute max_value_w from remaining width after title_w.min(usable_w / 2) + min_gap.

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
