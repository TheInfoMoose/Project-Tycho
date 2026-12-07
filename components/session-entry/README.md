# `session-entry` (`tycho-session`)

Standalone Wayland session orchestrator and startup profile IPC launcher for Project-Tycho.

`tycho-session` accepts the PAM session handoff from `greetd` + `ReGreet`, launches `tycho-compositor`, waits for Wayland readiness over `TYCHO_COMPOSITOR_SOCK` (JSON v1 IPC), propagates the session environment to `systemd --user` and D-Bus, activates `tycho-session.target`, and executes declarative TOML startup profiles coordinated with compositor workspace and zone-preset IPC commands.

## Usage

```bash
# Start a full Wayland session (used by wayland-sessions/tycho.desktop)
tycho-session start --backend drm

# Start a nested development session without systemd --user integration
tycho-session start --backend winit --no-systemd --profile ~/.config/tycho/startup.toml

# Dry-run session startup and profile validation
tycho-session start --backend headless --profile ~/.config/tycho/startup.toml --dry-run

# Wait for an already-launched compositor to report its WAYLAND_DISPLAY
tycho-session wait-ready --socket "$TYCHO_COMPOSITOR_SOCK" --timeout-ms 10000

# Apply a startup profile against a running compositor
tycho-session apply-profile --socket "$TYCHO_COMPOSITOR_SOCK" --profile ~/.config/tycho/startup.toml

# Request clean compositor shutdown
tycho-session exit --socket "$TYCHO_COMPOSITOR_SOCK"
```

## IPC Readiness Contract

`tycho-session` communicates exclusively over the `TYCHO_COMPOSITOR_SOCK` Unix domain socket using newline-delimited JSON v1 frames (`version = 1`, max `65536` bytes per line):

1. Polls `IpcCommand::GetState` until `IpcResponse::Ok { payload: IpcPayload::State(snapshot), .. }` contains a non-empty `wayland_display`.
2. Constructs the canonical session environment:
   - `WAYLAND_DISPLAY`
   - `TYCHO_COMPOSITOR_SOCK`
   - `XDG_CURRENT_DESKTOP=Tycho`
   - `XDG_SESSION_TYPE=wayland`
   - `XDG_SESSION_DESKTOP=tycho`
   - `SSH_AUTH_SOCK` (inherited when present and non-empty)
3. Propagates those variables via:
   - `systemctl --user import-environment <KEYS...>`
   - `dbus-update-activation-environment --systemd <KEY=VAL...>`

## Session Units

- `wayland-sessions/tycho.desktop`: Wayland session entry for `greetd` / display managers (`Exec=tycho-session start --backend drm`, `DesktopNames=Tycho`).
- `systemd/tycho-session.target`: User session target bound to `graphical-session.target` and pulling in `graphical-session-pre.target` and `tycho-audio.target`.

## Startup Profile TOML Reference

Default path when `--profile` is omitted: `$XDG_CONFIG_HOME/tycho/startup.toml` (falling back to `~/.config/tycho/startup.toml`).

```toml
[[entries]]
cmd = "foot"
args = ["--app-id", "tycho-term"]
workspace = 1
zone_preset = "Cockpit"

[entries.env]
TERM = "xterm-256color"

[[entries]]
cmd = "firefox"
workspace = 2
zone_preset = "Dual16x9"
```

- `cmd` (required): non-empty executable name or path.
- `args` (optional): list of command-line arguments.
- `workspace` (optional): 1-based workspace index (`>= 1`); triggers `SwitchWorkspace` before spawning.
- `zone_preset` (optional): `"Cockpit"`, `"TripleEqual"`, or `"Dual16x9"`; triggers `ApplyZonePreset` before spawning.
- `env` (optional): key/value map merged on top of the session environment for the spawned process.
