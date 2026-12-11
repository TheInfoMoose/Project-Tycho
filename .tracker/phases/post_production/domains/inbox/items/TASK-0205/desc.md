## Problem Description
Imported from roadmap step `STEP 5AS`: Harden notifications GTK 4 UI: connect window.connect_destroy, render image-data/image-path icons, add zero-animation history drawer, replace 4 Hz idle timer with one-shot expiry scheduling, gate redundant card rebuilds/present(), and update README (BUG-0177)
- Step ID: `STEP 5AS`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `components/notifications/{src/ui.rs`
  - `README.md}`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
