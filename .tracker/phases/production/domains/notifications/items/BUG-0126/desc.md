## Problem Description
Phase 4C review F13: components/notifications/src/ui.rs:419-447. actions_row is a single non-wrapping horizontal gtk4::Box with non-ellipsized button labels; 3-4 actions widen the notification card past card_width_px (320px/340px), violating STEP 4X narrow-width containment. Use a wrapping FlowBox with ellipsized labels.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
