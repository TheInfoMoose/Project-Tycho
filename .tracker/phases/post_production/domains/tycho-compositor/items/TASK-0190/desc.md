## Problem Description
Imported from roadmap step `STEP 5AE`: Implement zwp_text_input_v3 & zwp_input_method_v2 Wayland IME bridge (TychoImeState, PopupKind::InputMethod, session-lock isolation, and zwp_virtual_keyboard_v1 IME grab pass-through) (TASK-0166)
- Step ID: `STEP 5AE`
- Command: `/boost`
- Roadmap order: 5
- Target files:
  - `components/tycho-compositor/src/ime.rs`
  - `components/tycho-compositor/src/lib.rs`
  - `components/tycho-compositor/src/state.rs`
  - `components/tycho-compositor/src/virtual_input.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
