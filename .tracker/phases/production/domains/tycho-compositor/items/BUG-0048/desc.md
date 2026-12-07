## Problem Description
Phase 2C review (Card 1): clear_session_lock_interrupted_state() in components/tycho-compositor/src/state.rs:449-472 calls pointer.motion(self, None, ...) without pointer.unset_grab(self, serial, 0). When a normal (non-Meta) pointer button is held on an unlocked app at lock time, Smithay ClickGrab ignores focus=None, suppresses wl_pointer.leave, and leaks pointer motion/buttons/axis to the unlocked client behind the lock screen. Call pointer.unset_grab before pointer.motion(None) and extend session.rs test coverage for a held unsuppressed BTN_LEFT.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
