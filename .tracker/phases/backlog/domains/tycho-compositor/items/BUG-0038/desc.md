## Problem Description
In components/tycho-compositor/src/virtual_input.rs:203-207, keyboard.set_keymap_from_string resets seat XKB state to zero without calling state.input_router.update_modifiers(ModifierState::default()) or broadcasting resulting IpcEvent, leaving stale logo/caps_lock/num_lock flags until the next key or modifier event.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
