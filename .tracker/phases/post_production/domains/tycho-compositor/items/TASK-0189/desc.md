## Problem Description
Imported from roadmap step `STEP 5AD`: Implement zwlr_output_power_management_v1 (OutputPowerManagerState, exclusive per-output controller semantics, and DRM/KMS CRTC DrmSurface::clear DPMS off/restore) (TASK-0166)
- Step ID: `STEP 5AD`
- Command: `/boost`
- Roadmap order: 4
- Target files:
  - `components/tycho-compositor/src/output_power.rs`
  - `components/tycho-compositor/src/lib.rs`
  - `components/tycho-compositor/src/state.rs`
  - `components/tycho-compositor/src/drm_backend.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
