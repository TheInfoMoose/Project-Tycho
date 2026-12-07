## Problem Description
drm_backend.rs:1156-1164,1240-1253 calls confirm_pending_session_lock() immediately upon queue_buffer() instead of waiting for the queued blackout frame's DrmEvent::VBlank.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
