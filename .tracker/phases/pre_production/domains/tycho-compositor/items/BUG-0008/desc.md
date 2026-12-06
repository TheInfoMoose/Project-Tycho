## Problem Description
Phase 1 Review Finding F1b (`components/tycho-compositor/src/drm_backend.rs:200,233,237,263-282`).

Beyond the compile errors and missing `poll_ipc()` tracked in `BUG-0007`, `run_drm_compositor` currently stubs out hardware TTY execution:
- `udev_backend` (line 233) and `libinput_backend` (line 237) callbacks are empty no-ops, dropping all keyboard/pointer input.
- `_renderer` (line 200) is created and unused; no connectors/CRTCs are scanned, `select_best_drm_mode` is never called, and no frames/page-flips are submitted.
- `runtime.pacer.mark_commit_scheduled()` (line 280) latches `pending_vblank = true` permanently because no real DRM flip triggers `DrmEvent::VBlank`.

Fix sketch: Route `libinput` events through `InputRouter`/`TychoCompositorState`, scan connected DRM connectors via `select_best_drm_mode`, create DRM/GBM surfaces and render `Space` + layer surfaces via `GlowRenderer`, and schedule `FramePacer` only on actual page-flip submission. Blast radius: `drm_backend.rs`, `main.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
