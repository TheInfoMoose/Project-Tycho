## Problem Description
xwayland_bridge.rs:242-284 waits for window.wl_surface() before calling set_mapped(true), deadlocking Smithay X11Wm because XWayland does not create/associate wl_surface until frame_win is mapped via set_mapped(true).

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
