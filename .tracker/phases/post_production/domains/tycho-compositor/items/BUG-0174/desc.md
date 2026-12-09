## Problem Description
Confirmed pre-release audit finding.

- `components/tycho-compositor/src/drm_backend.rs:1285` always calls synchronous `scanout.gbm_surface.queue_buffer(None, render_damage, ())` gated by VBlank `FramePacer` (`:510-515`).
- `should_tear_next_frame` (`state.rs:506-519`) updates `output_display.tearing_active` telemetry only (`state.rs:556,594,2021,2047`); zero physical DRM async pageflip is issued.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
