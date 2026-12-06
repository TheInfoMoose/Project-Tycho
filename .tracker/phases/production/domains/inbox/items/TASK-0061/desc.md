## Problem Description
Imported from roadmap step `STEP 2H`: Persist KeyboardInteractivity::OnDemand layer focus across commits, re-apply z-order in sync_active_workspace_space + IPC floating raise, and track suppressed_pointer_buttons per button across chords and cancelled drags (BUG-0030, BUG-0033, BUG-0034)
- Step ID: `STEP 2H`
- Command: `/goal`
- Roadmap order: 3
- Target files:
  - `components/tycho-compositor/src/{state`
  - `shell}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
