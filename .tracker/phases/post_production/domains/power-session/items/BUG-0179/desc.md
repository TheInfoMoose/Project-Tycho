## Problem Description
Confirmed pre-release audit findings.

- `components/power-session/src/lib.rs:125` defaults `lock_command` to `["swaylock", "-f"]` instead of `["tycho-lock"]`, bypassing `flock` dedup and `lock-idle.conf`.
- `components/power-session/src/ui.rs:383-395,470` + `actions.rs:449-460` execute `systemctl suspend`/`reboot`/`poweroff` immediately on click with zero confirmation dialog.
- `components/power-session/src/main.rs:267-273` only prints `--key` OSD JSON to stdout without transmitting it to `tycho-osd.sock`.

## Reproduction Steps
1. Inspect `components/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/power-session`
