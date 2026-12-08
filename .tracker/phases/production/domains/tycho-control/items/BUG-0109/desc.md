## Problem Description
Phase 4B review Card 9 (components/tycho-control/src/tui.rs:115-118,215-270,365-377,485-496): Enter on Network rows 1-3 toggles Bluetooth power (Audio/Input row 1 also fire row 0), degraded Power reports item_count=3 for 1 row, and tab switch leaves stale firewall confirm status.

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
