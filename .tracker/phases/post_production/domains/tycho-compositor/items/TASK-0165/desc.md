## Problem Description
Confirmed pre-release audit finding.

- `components/tycho-compositor/src/input.rs:13-22,138-246` hardcodes only 7 keybind actions (`ResizeEdge`, `MoveTile`, `EdgeJump`, `SwitchWorkspace`, `ToggleFloating`, `ToggleFullscreen`, `ExitSession`; `ApplyZonePreset` is unbound).
- Missing core tiling-WM keyboard actions: focus cycling / directional focus (`Meta+Tab`, `Meta+h/j/k/l`), window close (`send_close` is absent everywhere including `ipc.rs:60-99`), move-to-workspace (`Meta+Shift+1..9`), and app/terminal/launcher/lock/screenshot/media hotkeys.
- No user keybind configuration file or parser exists.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
