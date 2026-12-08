## Problem Description
Imported from roadmap step `STEP 3AA`: Route power-session sysfs profile reads/writes through ActionRunner so --key power-profile-cycle --dry-run never mutates files (BUG-0072), and drain GMainContext + call gdk::Display::sync() before deferred GTK 4 menu actions (BUG-0075)
- Step ID: `STEP 3AA`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/power-session/src/{actions`
  - `main`
  - `ui}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
