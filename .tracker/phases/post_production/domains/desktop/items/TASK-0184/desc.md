## Problem Description
Imported from roadmap step `STEP 5Z`: Fix compositor protocol/state gaps (stale floating_drag, live EdgeBond resize, XdgShellHandler::grab, headless frames, import_dmabuf, XWayland sandbox guard) and replace 62.5 Hz IPC polling with calloop FD source + hoisted z-order (BUG-0175, TASK-0167)
- Step ID: `STEP 5Z`
- Command: `/boost`
- Roadmap order: 6
- Target files:
  - `components/tycho-compositor/src/{ipc`
  - `state`
  - `shell`
  - `capture`
  - `xwayland_bridge`
  - `drm_backend`
  - `main}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
