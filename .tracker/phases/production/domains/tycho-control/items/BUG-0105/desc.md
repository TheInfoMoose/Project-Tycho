## Problem Description
Phase 4B review Card 5 (components/tycho-control/src/gui.rs:391-410,439,460,479,512): tear_btn.connect_clicked never refreshes the output info label, and Audio/Power summary updates drop sink name and available profile list.

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
