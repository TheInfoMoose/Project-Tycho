## Problem Description
Imported from roadmap step `STEP 5AI`: Track non-zero primary output logical origin (output_x/output_y, set_output_rect) in WorkspaceSet & TychoCompositorState so fullscreen/floating windows and resizes stay on-screen (BUG-0206), and fix secondary-output LockSurface rotated logical rect and post-insert fractional scale sync (BUG-0208)
- Step ID: `STEP 5AI`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `components/tycho-compositor/src/layout_bridge.rs`
  - `components/tycho-compositor/src/state.rs`
  - `components/tycho-compositor/src/session.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
