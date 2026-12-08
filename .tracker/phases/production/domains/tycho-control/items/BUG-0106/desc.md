## Problem Description
Phase 4B review Card 6 (components/tycho-control/src/gui.rs:559-573,596-610): returning glib::Propagation::Stop from Switch::connect_state_set on error leaves switch.active != switch.state without reverting active under a re-entrancy guard.

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
