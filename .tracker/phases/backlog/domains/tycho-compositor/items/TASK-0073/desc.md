## Problem Description
xwayland_bridge.rs:59-113,442-458 and shell.rs:189-191: log DISPLAY=:{n} on XWaylandEvent::Ready, guard duplicate spawn_xwayland calls, and implement X11<->Wayland clipboard/primary selection bridging for Phase 3 desktop-compat.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
