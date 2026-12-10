## Problem Description
Pre-existing in components/tycho-compositor/src/wlr_output_management.rs:914-923 and drm_backend.rs:2390-2407: changing only output position or scale leaves needs_drm_reconfigure == false, so DrmRuntime.output_profiles never receives the updated position/scale and reverts them on the next DRM reconfigure_scanout(). Fix: sync updated position/scale into DrmRuntime.output_profiles without triggering a full reconfigure_scanout.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
