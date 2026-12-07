## Problem Description
STEP 2H spec gap: Tests section requires issuing an `IpcServer` `FocusWindow` command to focus the lower overlapping floating window and asserting `poll_ipc()` promotes it to the top of `space.elements()`, vs `IpcCommand` in `components/tycho-compositor/src/ipc.rs` has no `FocusWindow` variant (and no existing `IpcCommand` calls `workspaces.focus_window(...)`), and `components/tycho-compositor/src/ipc.rs` is outside `ALLOWED_FILES`. Location: `components/tycho-compositor/src/ipc.rs:36-50`.
Lapse: L3 missing anchor
Kind: scope-lapse
Found during: STEP 2H (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
