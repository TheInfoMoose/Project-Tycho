## Problem Description
Imported from roadmap step `STEP 4R`: Fix tycho-control TUI narrow tab bar (60x18 header row assertion) & row-scoped dispatch/degraded Power/tab-switch firewall reset (BUG-0108, BUG-0109), and fix GTK 4 tearing/Audio/Power labels, Switch error sync, non-blocking worker dispatch & exit-code propagation (BUG-0105, BUG-0106, BUG-0107, closes FEAT-0026, TASK-0025)
- Step ID: `STEP 4R`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `components/tycho-control/src/{tui`
  - `gui}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
