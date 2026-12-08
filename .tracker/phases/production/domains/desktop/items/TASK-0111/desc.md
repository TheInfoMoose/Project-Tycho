## Problem Description
Imported from roadmap step `STEP 3AE`: Wire DRM/KMS per-output Adaptive Sync detection (vrr_supported/use_vrr), resolve_target_vrr_enabled, async-flip driver capability probing (AtomicASyncPageFlip/ASyncPageFlip), --outputs-config <PATH> CLI loading across backends, and live IPC VRR/tearing state sync in tycho-compositor (D9, Carbon escalation candidate)
- Step ID: `STEP 3AE`
- Command: `/boost`
- Roadmap order: 5
- Target files:
  - `components/tycho-compositor/src/{state`
  - `drm_backend`
  - `main}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
