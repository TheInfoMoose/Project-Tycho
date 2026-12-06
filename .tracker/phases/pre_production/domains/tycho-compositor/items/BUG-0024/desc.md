## Problem Description
From phase-1-2 review (F5, state.rs:497-553,668-777,867-915). handle_pointer_button initiates floating_drag on any button when Meta is held, forwards pointer.button and pointer.motion into the dragged client during active floating_drag, and neither apply_action nor poll_ipc clears floating_drag on workspace switch. Gate drag start on BTN_LEFT (0x110), suppress client pointer button/motion delivery while dragging, and clear floating_drag on workspace switch.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
