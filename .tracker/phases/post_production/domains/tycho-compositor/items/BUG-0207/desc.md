## Problem Description
In components/tycho-compositor/src/drm_backend.rs:2082-2108,2294-2308, when DrmSurface::clear() fails with a non-DeviceInactive error (such as EBUSY during an in-flight page flip), sync_output_power() latches applied_power_mode = Off anyway and prematurely calls frame_submitted() + tracker.on_vblank(), preventing retries and leaving the panel lit on a frozen frame. Also UnchangedScanoutAction::ResetAfterVtSwitch in reconfigure_scanout() omits resetting applied_power_mode = On, so sync_output_power() skips re-clearing DPMS-Off panels after VT resume.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
