## Problem Description
In components/tycho-compositor/src/virtual_input.rs:230-282, IME virtual-keyboard pass-through does not record consumed presses in state.intercepted_keycodes or check intercepted_keycodes.remove(&keycode) on release, leaking orphan key releases when modifiers are released before bound keys. In components/tycho-compositor/src/ime.rs:90-96,154-164, TychoImeState tracks only ClientId rather than active resource ObjectId, so destroying a duplicate unavailable ZwpInputMethodV2 from the active IME client clears active_ime_client_id and breaks virtual-keyboard grab-loop prevention.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
