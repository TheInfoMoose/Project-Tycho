## Problem Description
Phase 2C review (Card 3): ActiveTouchCancelGrab::cancel (state.rs:154-176) emits N wl_touch.cancel events when 2+ touch slots are held on the same surface/client, and emits 2..2*N wl_touch.cancel events when cancelling before handle_touch_frame() (since Smithay TouchInternal::cancel fires inside handle.cancel when current < pending before the per-slot loop runs). Clear slot focuses via handle.down(data, None, ...) before handle.cancel(data, seq) and deduplicate TouchTarget::cancel by Wayland client ID.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
