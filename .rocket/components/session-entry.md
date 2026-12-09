# Session Entry & Terminal (`session-entry`)

## Scope
Wayland session manager and startup orchestrator (`tycho-session` in `components/session-entry`, D4) shipping `wayland-sessions/tycho.desktop` and `systemd/tycho-session.target`. Receives PAM handoff from `greeter` (`greetd` + `ReGreet`), launches `tycho-compositor`, `audio-media`, and session plumbing services, propagates `systemd --user` and D-Bus environment variables, compiles `tycho-control` slot configuration, and runs startup profile launchers over `tycho-compositor` IPC.

## Connections
- **Contained by:** `desktop`
- **Invoked by:** `greeter` (`pam-wayland-handoff`)
- **Depends on:** `tycho-compositor` (`wayland-compositor`), `tycho-control` (`slot-config`), `audio-media`, `portals-polkit`, `lock-idle`, `clipboard`, `display-wallpaper`, `keyring-secrets`
- **Invokes:** `tui-suite` (`startup-slots`)
