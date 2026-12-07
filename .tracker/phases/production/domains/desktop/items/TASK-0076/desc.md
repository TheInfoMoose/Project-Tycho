## Problem Description
Imported from roadmap step `STEP 2Q`: Fix XWayland map_window_request deadlock (set_mapped(true) before surface_associated), override-redirect Window::on_commit() & top z-order, floating configure_request WorkspaceSet sync (>= 1 clamp), and disconnected state cleanup (BUG-0041, BUG-0044, BUG-0045, FEAT-0024)
- Step ID: `STEP 2Q`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `components/tycho-compositor/src/{layout_bridge`
  - `state`
  - `xwayland_bridge}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
