## Problem Description
Imported from roadmap step `STEP 5AT`: Ship osd systemd/tycho-osd.service & config/osd.toml auto-load, add OsdEvent::NumLock + ModifierLockTracker (TASK-0170), and fix GTK 4 main_loop.quit() + event-driven zero-idle wakeups (BUG-0178)
- Step ID: `STEP 5AT`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `components/osd/{src/lib.rs`
  - `src/ui.rs`
  - `src/main.rs`
  - `systemd/tycho-osd.service`
  - `config/osd.toml}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
