## Problem Description
Phase 1 Review Finding F4 (`components/tycho-compositor/src/state.rs:223-229,342-396,496-527`, `components/tycho-compositor/src/ipc.rs:430-510`).

Multi-workspace `Space` isolation and IPC command synchronization are broken:
- `map_toplevel` maps every window into the single global `self.space` regardless of workspace, and `SwitchWorkspace` never unmaps inactive-workspace windows or remaps active-workspace windows, so all workspaces' windows render stacked together.
- `poll_ipc` bypasses `apply_action` and only calls `refresh_keyboard_focus()` when a window's `PixelRect` changes; IPC `SwitchWorkspace` leaves keyboard focus stuck on the old workspace and never emits `IpcEvent::FocusChanged`.
- IPC layout mutations (`ResizeActive`, `MoveActive`, `EdgeJumpActive`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset`) never emit `IpcEvent::WorkspaceChanged` (unlike `state.rs:385-389`).

Fix sketch: Add `sync_active_workspace_space()` mapping only windows on `active_workspace` into `Space<Window>` on map/switch/IPC poll; route IPC mutations through `apply_action` (or diff workspace/focus in `poll_ipc`) so focus and `WorkspaceChanged`/`FocusChanged` stay consistent. Blast radius: `state.rs`, `ipc.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
