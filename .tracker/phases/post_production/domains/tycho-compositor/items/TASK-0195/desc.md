## Problem Description
Imported from roadmap step `STEP 5AJ`: Clear DrmScanoutTracker::last_render_failed on DPMS-Off Applied and Off -> On restore and ignore last_render_failed while DPMS-Off in next_dispatch_timeout_for_power() (BUG-0211)
- Step ID: `STEP 5AJ`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/tycho-compositor/src/drm_backend.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
