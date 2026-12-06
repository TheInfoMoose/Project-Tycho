## Problem Description
Phase 2 review Finding 9 (origin: plan+coder). In capture.rs:1345-1635, virtual_input.rs:768-1067, state.rs:3057-3095, and shell.rs: replace uniform-color capture assertions with multi-quadrant/non-uniform SHM pixels verifying capture_output_region (x,y) offsets and Y orientation; add protocol tests for copy_with_damage, AlreadyUsed/InvalidBuffer, zwp_virtual_keyboard_v1 modifiers/keymap/NoKeymap, zwlr_virtual_pointer_v1 axis/timestamp, OnDemand layer focus persistence across commits, already-mapped sync_active_workspace_space z-order, and multi-button/cancelled drag suppression.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
