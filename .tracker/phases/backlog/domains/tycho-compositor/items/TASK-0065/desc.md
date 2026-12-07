## Problem Description
In components/tycho-compositor/src/virtual_input.rs:564-636, virtual_keyboard_keymap_modifiers_no_keymap_and_pointer_axis_timestamp compiles a two-layout us,de keymap but only sends group=0 and mods_latched=0. Add assertions exercising group=1 and non-zero mods_latched.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
