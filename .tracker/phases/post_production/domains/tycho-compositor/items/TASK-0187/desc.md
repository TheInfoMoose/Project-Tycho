## Problem Description
Imported from roadmap step `STEP 5AB`: Add multi-output ManagedOutput registry on TychoCompositorState, per-output IpcServer GetOutputs/SetOutputVrr/SetOutputTearing, multi-output layer-shell routing, and per-output zwlr_screencopy_manager_v1 & GlowRenderer compositing (TASK-0166, BUG-0082)
- Step ID: `STEP 5AB`
- Command: `/boost`
- Roadmap order: 2
- Target files:
  - `components/tycho-compositor/src/ipc.rs`
  - `components/tycho-compositor/src/state.rs`
  - `components/tycho-compositor/src/shell.rs`
  - `components/tycho-compositor/src/capture.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
