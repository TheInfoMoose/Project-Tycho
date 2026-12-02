## Problem Description
Research task for placeholder component Power Menu & Hardware Keys (`power-session`): investigate `systemd-logind` session lifecycle control (logout, lock, suspend, reboot, shutdown) and hardware volume/brightness/media key bindings (`wpctl`, `brightnessctl`, `playerctl`) plus lid-switch handling across `river` and `cosmic-comp`.

Placeholder features:
- `power_session_f1`: TUI/layer-shell power & session control menu wired to `systemd-logind`
- `power_session_f2`: Hardware volume, brightness, media key, and lid-switch bindings feeding `osd-notifications`

Rocket Factory component: `.rocket/components/power-session.toml` (placeholder)

## Reproduction Steps
1. Inspect `components/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/power-session`
