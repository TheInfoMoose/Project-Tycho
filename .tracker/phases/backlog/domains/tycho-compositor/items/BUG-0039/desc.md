## Problem Description
In components/tycho-compositor/src/state.rs (apply_action:671-735, poll_ipc:1466-1476), windows promoted to WindowMode::Floating via ToggleFloating or focused via apply_action are not appended to floating_z_order, so once focus moves to a tiled window their float_rank (None) sorts below older floating windows (Some(i)).

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
