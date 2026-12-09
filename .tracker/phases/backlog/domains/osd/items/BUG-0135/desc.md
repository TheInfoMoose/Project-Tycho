## Problem Description
F1 (Phase 4C.1 review): components/osd/src/ui.rs:78-115 (with components/osd/src/lib.rs:288-333) sets a 250ms read timeout and retries read_bounded_line on WouldBlock/TimedOut/Interrupted, discarding any partial line prefix already consumed into read_bounded_line's local Vec<u8>. Same pre-existing sibling in components/bar/src/ui.rs:346-371 where let mut line = String::new() is recreated inside the loop. Fix: persist line buffer across timeout/EINTR retries in both crates.

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
