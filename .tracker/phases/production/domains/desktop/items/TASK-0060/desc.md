## Problem Description
Imported from roadmap step `STEP 2G`: Decouple immediate copy() from request_redraw(), pass actual render_damage in winit, and gate drm-kms screencopy on active VT session + committed flip damage to eliminate VBlank/VT-pause spin-loops (BUG-0029)
- Step ID: `STEP 2G`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/tycho-compositor/src/{capture`
  - `main`
  - `drm_backend}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
