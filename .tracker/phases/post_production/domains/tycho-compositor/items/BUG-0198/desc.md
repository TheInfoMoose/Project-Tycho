## Problem Description
XdgShellHandler::grab (components/tycho-compositor/src/shell.rs:225-262) does not check self.is_session_locked(), allowing a background client to steal keyboard focus and install PopupKeyboardGrab/PopupPointerGrab while locked, and mutates keyboard focus/grab before verifying pointer grab eligibility. Additionally, clear_session_lock_interrupted_state (components/tycho-compositor/src/state.rs:766-791) unsets pointer grabs on lock but never unsets keyboard grabs or dismisses active popups. Fix: reject grab when locked, validate keyboard and pointer grab eligibility before mutating either, and unset keyboard grab + dismiss popups on lock with a session-lock regression test.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
