## Problem Description
components/tycho-compositor/src/drm_backend.rs:1084-1098,1543 — When gbm_surface.use_vrr(desired_vrr) returns Err, vrr_enabled stays unchanged while sync_vrr_and_tearing() runs every event-loop iteration, repeating failing DRM ioctls and tracing::warn! indefinitely. Latch last_attempted_vrr: Option<bool> on ActiveScanout (reset on scanout rebuild and VT-switch reset) and unit-test the retry latch.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
