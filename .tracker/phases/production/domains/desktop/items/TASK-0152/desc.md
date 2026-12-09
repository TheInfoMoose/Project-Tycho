## Problem Description
Imported from roadmap step `STEP 5G`: Harden components/tycho-files TUI & CLI: resolve relative starting paths in main.rs/run_tui/FilesApp::new (BUG-0142), snapshot ConfirmDelete { targets } + block modal mouse events (BUG-0143), filter stale IndexWorker generations (BUG-0144), eliminate sync directory preview fallback (BUG-0145), sync Kitty Graphics preview dims after layout/resize (BUG-0146), filter/prioritize mounts & refuse fixed-mount eject (BUG-0147), and add full regression tests (TASK-0150)
- Step ID: `STEP 5G`
- Command: `/boost`
- Roadmap order: 2
- Target files:
  - `components/tycho-files/src/{tui`
  - `main}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
