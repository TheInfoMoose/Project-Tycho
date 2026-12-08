## Problem Description
Imported from roadmap step `STEP 4A`: Latch DRM VRR use_vrr() attempts on ActiveScanout to eliminate failing ioctl/warn spam (BUG-0079) and broadcast IpcEvent::OutputsChanged in poll_ipc() whenever tearing_active transitions (BUG-0080)
- Step ID: `STEP 4A`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/tycho-compositor/src/{drm_backend`
  - `state}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
