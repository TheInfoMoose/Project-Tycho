## Problem Description
Imported from roadmap step `STEP 2A`: Suppress orphan KeyState::Released leaks on intercepted hotkeys/Meta-first chord releases, enforce deterministic Tiled -> Floating -> Fullscreen z-order + redraw on raise, and gate/isolate Meta + BTN_LEFT floating drags (BUG-0020, BUG-0023, BUG-0024)
- Step ID: `STEP 2A`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/tycho-compositor/src/{input`
  - `state}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
