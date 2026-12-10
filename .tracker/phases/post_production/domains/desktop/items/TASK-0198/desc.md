## Problem Description
Imported from roadmap step `STEP 5AM`: Harden bar SNI (IconPixmap, NewIcon/NewStatus/NewTitle signals, SecondaryActivate/ContextMenu, hide Passive), add multi-monitor gdk::Monitor layer-shell windows with hotplug sync, and replace 100 ms polling with coalesced event-driven wakeups (BUG-0165)
- Step ID: `STEP 5AM`
- Command: `/boost`
- Roadmap order: 4
- Target files:
  - `components/bar/src/{sni.rs`
  - `ui.rs`
  - `lib.rs}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
