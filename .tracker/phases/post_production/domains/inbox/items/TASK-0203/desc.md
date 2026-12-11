## Problem Description
Imported from roadmap step `STEP 5AQ`: Fix multi-monitor bar close race so closing one output does not exit remaining bars (BUG-0214) and unify launcher Spotlight [Desktop Action] frecency read/write keys (BUG-0215)
- Step ID: `STEP 5AQ`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/bar/src/ui.rs`
  - `components/launcher/src/{spotlight.rs`
  - `ui.rs}`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
