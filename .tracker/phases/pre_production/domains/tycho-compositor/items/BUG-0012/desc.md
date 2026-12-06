## Problem Description
Phase 1 Review Finding F5 (`components/tycho-compositor/src/main.rs:284-318`, `components/tycho-compositor/src/input.rs:125-138`).

In `run_winit`, when `Meta` is held and `W`/`A`/`S`/`D` is pressed to arm an edge-resize chord, `InputRouter::handle_key` records the held edge key and returns `InputOutcome { action: None, .. }`, which `main.rs:308-311` converts to `FilterResult::Forward`. Every `Meta + W/A/S/D + Arrow` resize leaks the `W`/`A`/`S`/`D` keypress to the focused Wayland client (e.g. closing tabs/windows on `Super+W`).

Fix sketch: Add `consumed: bool` to `InputOutcome` (true when `Meta` is held and an edge key is pressed/released or a compositor action triggers) and return `FilterResult::Intercept(outcome.action)` whenever `outcome.consumed` is true. Blast radius: `input.rs`, `main.rs`, `state.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
