## Problem Description
In components/tycho-compositor/src/drm_backend.rs:2604-2608, 2738-2740, 2846-2855, locked_frame_queued is only reset when !state.is_session_locked() at the top of render_and_queue_flips(). If unlock_and_destroy and a new ext_session_lock_v1.lock() execute in the same Wayland dispatch turn, stale locked_frame_queued == true can confirm the new lock early on outputs that skip queueing. Fix: track monotonic lock_generation: u64 on TychoCompositorState and compare against ActiveScanout.locked_frame_generation.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
