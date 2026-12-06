## Problem Description
Imported from roadmap step `STEP 2I`: Parse and install zwp_virtual_keyboard_v1 XKB keymap fd, propagate depressed/latched/locked/group modifiers into seat XKB + focused client + InputRouter, preserve zwlr_virtual_pointer_v1 axis timestamp after AxisSource, and close remaining Phase 2 test blind spots (BUG-0031, BUG-0036, TASK-0058)
- Step ID: `STEP 2I`
- Command: `/boost`
- Roadmap order: 4
- Target files:
  - `components/tycho-compositor/src/{virtual_input`
  - `state}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
