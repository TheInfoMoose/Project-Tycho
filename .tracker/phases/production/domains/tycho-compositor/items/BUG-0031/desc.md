## Problem Description
Phase 2 review Finding 2 (origin: plan). In virtual_input.rs:163-171,192-211 and state.rs:740-752: Request::Keymap discards fd (ignoring client XKB keymaps used by tools like wtype), and Request::Modifiers drops mods_depressed/mods_latched/group without updating the seat KeyboardHandle XKB state or emitting wl_keyboard.modifiers (and caps_lock/num_lock written to input_router is overwritten on the next key event). Load/evaluate client XKB keymaps and propagate virtual modifiers into seat XKB and InputRouter.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
