## Problem Description
Imported from roadmap step `STEP 5AG`: Harden DRM DPMS-Off clear() deferral/retry & VT-resume applied_power_mode reset (BUG-0207) and confirm ext_session_lock_v1.locked across zero-output, all-DPMS-Off, and multi-output DRM scanouts (BUG-0203)
- Step ID: `STEP 5AG`
- Command: `/boost`
- Roadmap order: 1
- Target files:
  - `components/tycho-compositor/src/drm_backend.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
