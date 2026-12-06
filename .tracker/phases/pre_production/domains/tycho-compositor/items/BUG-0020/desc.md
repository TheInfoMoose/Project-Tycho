## Problem Description
From phase-1-2 review (F1, state.rs:579-630, input.rs:126-182). Intercepted compositor bindings leak unmatched KeyState::Released events to focused clients because InputRouter::handle_key returns consumed=false on !pressed and Smithay KeyboardHandle::input_forward forwards unconditionally; releasing Meta before W/A/S/D also clears held_edges and leaks W/A/S/D release. Track intercepted Keycodes in a HashSet on TychoCompositorState and extend seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags to release XKB_UP and release Super_L before W.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
