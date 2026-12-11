## Problem Description
Imported from roadmap step `STEP 5AR`: Ship notifications systemd/tycho-notifications.service & dbus/org.freedesktop.Notifications.service (TASK-0169), deduplicate replaces_id history, parse image-data/image-path hints, add next_expiry_ms & ToggleHistory/ClearHistory IPC, and wire --history/--history-drawer/--clear-history & leading-hyphen --notify-test (BUG-0177)
- Step ID: `STEP 5AR`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/notifications/{src/lib.rs`
  - `src/main.rs`
  - `src/ui.rs`
  - `systemd/tycho-notifications.service`
  - `dbus/org.freedesktop.Notifications.service}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
