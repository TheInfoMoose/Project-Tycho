## Problem Description
Phase 2 review Finding 3 (origin: plan). In drm_backend.rs:1326-1336, main.rs:149-152,292, and capture.rs:442-444: (1) needs_redraw remains true across DRM VBlank intervals and VT pause, causing continuous copy_with_damage clients (wf-recorder/xdg-desktop-portal-wlr) to spin at 100% CPU/GPU rendering offscreen frames and running GlowRenderer while VT-paused; (2) immediate copy() calls request_redraw(), triggering spurious KMS flips and prematurely fulfilling unrelated copy_with_damage frames; (3) winit hardcodes damaged=true on Redraw. Separate scene damage from immediate screencopy wakeup, gate DRM screencopy on session_active and consumed damage, and pass real non-empty render_damage in winit.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
