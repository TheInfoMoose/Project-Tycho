## Problem Description
STEP 2R spec gap: `xwayland_managed_floating_override_redirect_and_disconnect_lifecycle` requires `XWaylandShellHandler::surface_associated` to populate `X11Surface::wl_surface()`, `surface_to_tile`, keyboard focus, `window_for_wl_surface(&or_wl_surface)`, and `space.element_under((220.0, 220.0).into())`, but the execution environment runs Debian 12 (bookworm) with `/usr/bin/Xwayland` 22.1.9 (12201009). Smithay 0.7.0 only sets `X11Surface.state.wl_surface` and invokes `surface_associated` via `xwayland_shell_v1` (`WL_SURFACE_SERIAL`, introduced in Xwayland 23.1); on Xwayland 22.1.9 it only receives legacy `WL_SURFACE_ID` and never sets `wl_surface` (and `X11Surface::is_in_input_region` returns `false` when `wl_surface` is `None`). Location: `components/tycho-compositor/src/xwayland_bridge.rs:753`.
Lapse: L4 other
Kind: scope-lapse
Found during: STEP 2R (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
