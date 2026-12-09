## Problem Description
Confirmed pre-release audit findings (compositor correctness & protocol gaps).

- `state.rs:1209-1230` & `:2089-2091`: `floating_drag` is cleared only on workspace switch, not on `ToggleFloating`/`ToggleFullscreen`/`ApplyZonePreset` (remains stale until next pointer motion, suppressing clicks at `:1578-1580`).
- `state.rs:1796-1811` & `layout_bridge.rs:770-810`: `resize_floating_window_seam` / `bond_floating_windows` (`EdgeBond` resize) have zero non-test callers.
- `shell.rs:222`: `XdgShellHandler::grab` is an empty `{}` stub.
- `main.rs:196-206`: `run_headless` only sends frame callbacks to `active_lock_surface()` and never to normal/layer surfaces.
- `capture.rs:164-176`: `DmabufHandler::dmabuf_imported` skips `renderer.import_dmabuf(...)` validation.
- `xwayland_bridge.rs:835-838`: live `XWayland::spawn` test panics in restricted sandbox `/tmp/.X11-unix` without a skip guard. (Note: XWayland clipboard stubs are tracked in TASK-0073, DRM hotplug/disconnect caps in BUG-0082, 16:9 apply_zone_preset in BUG-0018.)

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
