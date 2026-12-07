## Problem Description
virtual_input.rs:395-402 dispatches pointer.axis(...) in Request::Frame without calling state.notify_idle_activity(), so scroll-only virtual pointer input does not resume ext-idle-notify-v1.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
