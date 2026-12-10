## Problem Description
Imported from roadmap step `STEP 5AH`: Carry per-connector Transform through WlrOutputReconfigure and DRM multi-output planning (plan_drm_outputs_for_connectors_with_transforms) (BUG-0204), and fix 90°/270° rotated screencopy geometry, GlowRenderer capture tracker, and rotated secondary-output capture_output_region coverage (BUG-0205)
- Step ID: `STEP 5AH`
- Command: `/boost`
- Roadmap order: 2
- Target files:
  - `components/tycho-compositor/src/wlr_output_management.rs`
  - `components/tycho-compositor/src/drm_backend.rs`
  - `components/tycho-compositor/src/capture.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
