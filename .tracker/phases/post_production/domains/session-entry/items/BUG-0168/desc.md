## Problem Description
Confirmed pre-release audit finding.

- `components/session-entry/systemd/tycho-session.target:4` only `Wants=graphical-session-pre.target tycho-audio.target`. Shell services (`bar`, `notifications`, `osd`) lack systemd units entirely, and the 8 plumbing units lack enablement symlinks / `Wants=` wiring.
- `components/session-entry/wayland-sessions/tycho.desktop:4` runs `tycho-session start --backend drm` without `--xwayland` (`src/main.rs:154,343-345` defaults `xwayland = false`).
- `components/session-entry/src/main.rs:38-47,337-345` never passes `--outputs-config /etc/tycho/outputs.toml` to `tycho-compositor`.
- No default `/etc/tycho/startup.toml` exists (`src/main.rs:82-91` checks user XDG/HOME only).

## Reproduction Steps
1. Inspect `components/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/session-entry`
