## Problem Description
Imported from roadmap step `STEP 3A`: Unset active pointer ClickGrab before clearing pointer focus on ext-session-lock-v1 lock/unlock/dead-locker cleanup and add held-BTN_LEFT protocol test (BUG-0048, FEAT-0024)
- Step ID: `STEP 3A`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/tycho-compositor/src/{state`
  - `session}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
