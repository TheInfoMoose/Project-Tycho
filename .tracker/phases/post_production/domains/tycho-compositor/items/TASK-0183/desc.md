## Problem Description
Imported from roadmap step `STEP 5Y`: Implement real DRM async pageflip path (PAGE_FLIP_ASYNC / PageFlipFlags::ASYNC with FramePacer bypass & sync fallback) for wp-tearing-control-v1 (BUG-0174)
- Step ID: `STEP 5Y`
- Command: `/boost`
- Roadmap order: 5
- Target files:
  - `components/tycho-compositor/src/{output_config`
  - `drm_backend}.rs`
  - `components/tycho-compositor/README.md`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
