## Problem Description
Regression from Phase 5D.1 (STEP 5AG): try_apply_dpms_off_clear removed tracker.on_vblank() without clearing DrmScanoutTracker::last_render_failed, and next_dispatch_timeout_for_power delegates unconditionally to next_dispatch_timeout_opt. If a render/flip fails before DPMS-Off, the DRM event loop wakes every 16ms indefinitely while DPMS-Off and delays the first DPMS-On wake frame. Fix: add DrmScanoutTracker::clear_render_failure() on DpmsOffOutcome::Applied and Off->On restore, and ignore last_render_failed in next_dispatch_timeout_for_power while DPMS-Off (components/tycho-compositor/src/drm_backend.rs:894-916, 1034-1057, 2269-2312).

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
