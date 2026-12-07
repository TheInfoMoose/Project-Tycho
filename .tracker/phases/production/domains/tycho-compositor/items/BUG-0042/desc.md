## Problem Description
session.rs:49-58 and state.rs:345-348,1219-1234 do not clear seat pointer focus, cancel active touch contacts, or clear suppressed_pointer_buttons/intercepted_keycodes on lock, allowing clicks/scrolls/in-flight touches to leak to unlocked clients behind the lock screen.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
