## Problem Description
In components/tycho-compositor/src/state.rs (poll_ipc:1458-1486, apply_action:708-714), when an OnDemand layer holds keyboard focus while workspaces.focused_window() is already tile1, IpcCommand::FocusWindow { window_id: tile1.0 } returns Ok(Ack) without clearing on_demand_layer_focus or calling refresh_keyboard_focus(); same-window ToggleFullscreen/ToggleFloating in apply_action likewise leaves focus trapped on the layer. Report explicit FocusWindow execution from IpcServer::poll_once and clear on_demand_layer_focus + refresh_keyboard_focus() unconditionally.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
