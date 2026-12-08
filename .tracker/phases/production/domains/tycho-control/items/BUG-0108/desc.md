## Problem Description
Phase 4B review Card 8 (components/tycho-control/src/tui.rs:603-623,967-987): 7 tabs require 63 columns so Slots clips at 60x18 (and earlier tabs below 56/46/36 cols); test matches full buffer (hitting body title) instead of header row y=1.

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
