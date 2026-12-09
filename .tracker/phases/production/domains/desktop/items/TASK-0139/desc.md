## Problem Description
Imported from roadmap step `STEP 4Z`: Harden components/bar: register local StatusNotifierHost on watcher start (BUG-0117), fetch SNI item D-Bus metadata, wire tray click Activate, emit StatusNotifierItemUnregistered & keep watcher alive (BUG-0118), pass live bar width to format_bar_summary & remove duplicate BT suffix (BUG-0120), and validate/safely format strftime clock_format (BUG-0121) (closes FEAT-0002, TASK-0001)
- Step ID: `STEP 4Z`
- Command: `/boost`
- Roadmap order: 1
- Target files:
  - `components/bar/src/{lib`
  - `sni`
  - `ui}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
