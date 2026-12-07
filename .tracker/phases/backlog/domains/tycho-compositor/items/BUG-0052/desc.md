## Problem Description
Phase 2C review (Card 5): When XWaylandShellHandler::surface_associated arrives before XwmHandler::map_window_request, map_managed_x11_window (xwayland_bridge.rs:184-186,235-242) creates Window::new_x11_window(x11) with bbox Rectangle::zero() and omits window.on_commit() (unlike mapped_override_redirect_window:384), leaving bbox at 0x0 until the next Wayland commit and causing initial space.element_under() hit-tests to miss. Call window.on_commit() right after Window::new_x11_window(x11) in both branches.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
