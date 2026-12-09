## Problem Description
Confirmed pre-release audit finding (Forensic Integrity Violation).

- `components/tui-suite/config/slots.toml:1-66` (installed to `/etc/tycho/slots.toml`) defines only 8 of the 17 default slots in `components/tycho-control/src/slots.rs:44-168`, omitting `[slots.launcher]`, `bar`, `notifications`, `osd`, `display_wallpaper`, `greeter`, `power_menu`, `lock`, and `network_tui`.
- Clicking the `"Apps"` button in `tycho-bar` (`components/bar/src/lib.rs:111,484`) runs `tycho-slot-launch launcher`, which fails out-of-the-box with exit `2` (`unknown or unconfigured slot 'launcher'`).
- `components/tui-suite/bin/tycho-slot-launch:493` hardcodes `-e` for `--in-terminal` regardless of configured `terminal` slot. (Note: `command -v` before `[slots.<id>.env]` PATH merge is already tracked in BUG-0116.)

## Reproduction Steps
1. Inspect `components/tui-suite`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tui-suite`
