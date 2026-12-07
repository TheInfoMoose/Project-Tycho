# `portals-polkit`

XDG Desktop Portal routing (`xdg-desktop-portal` + `gtk` + `wlr`) and `systemd --user`-supervised Polkit authentication agent integration for Project-Tycho.

- **Target Phase:** Phase 3 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/portals-polkit/` (zero root Cargo workspace, zero cross-component path dependencies).

## Portal Routing (`tycho-portals.conf`)

When `session-entry` exports `XDG_CURRENT_DESKTOP=Tycho`, `xdg-desktop-portal` automatically loads `tycho-portals.conf` and routes portal interfaces as follows:

- `default=gtk` — file chooser, app chooser, and general GTK 4 dialogs via `xdg-desktop-portal-gtk`.
- `org.freedesktop.impl.portal.Settings=gtk` — color-scheme / appearance settings via `xdg-desktop-portal-gtk`.
- `org.freedesktop.impl.portal.ScreenCast=wlr` — Wayland screen sharing via `xdg-desktop-portal-wlr`.
- `org.freedesktop.impl.portal.Screenshot=wlr` — Wayland screenshot portal via `xdg-desktop-portal-wlr`.

## Screencast Flow (`xdg-desktop-portal-wlr.conf`)

`xdg-desktop-portal-wlr` bridges `tycho-compositor`'s `zwlr_screencopy_manager_v1` frame capture to PipeWire streams consumed by browsers and capture clients:

- `max_fps=60` — caps screencast capture cadence at 60 FPS.
- `chooser_type=simple` and `chooser_cmd=slurp -f %o -or` — selects the target output using `slurp` without pulling in heavy toolkit dependencies.

## Polkit Authentication Agent (`tycho-polkit-agent` & `tycho-polkit-agent.service`)

`tycho-polkit-agent.service` is a `systemd --user` unit bound to `tycho-session.target` (`PartOf=tycho-session.target`, `After=tycho-session.target`, `WantedBy=tycho-session.target`) that executes `/usr/bin/tycho-polkit-agent` with `Type=simple` and `Restart=on-failure`.

`tycho-polkit-agent` resolves the Polkit authentication agent binary in deterministic order and replaces itself via `exec` so `systemd --user` tracks the agent PID directly:

1. **Explicit slot override:** If `TYCHO_POLKIT_AGENT` is set and non-empty, `tycho-polkit-agent` verifies that it points to an executable file (or command on `PATH`) and fails with exit code `1` if missing or non-executable (no silent fallback).
2. **Standard distro discovery:** Searches `polkit-gnome-authentication-agent-1`, `lxqt-policykit-agent`, `polkit-mate-authentication-agent-1`, and `polkit-kde-authentication-agent-1` across `/usr/libexec`, `/usr/lib/policykit-1-gnome`, `/usr/lib/x86_64-linux-gnu/polkit-mate`, `/usr/lib/aarch64-linux-gnu/polkit-mate`, `/usr/lib/polkit-gnome`, and `PATH`.

Use `tycho-polkit-agent --dry-run` to inspect the resolved `agent_cmd=<path>` without launching the agent.

## Install Paths

| Repo File | System Install Target | User-Local Override |
|---|---|---|
| `config/tycho-portals.conf` | `/usr/share/xdg-desktop-portal/tycho-portals.conf` | `~/.config/xdg-desktop-portal/tycho-portals.conf` |
| `config/xdg-desktop-portal-wlr.conf` | `/etc/xdg/xdg-desktop-portal-wlr/config` | `~/.config/xdg-desktop-portal-wlr/config` |
| `systemd/tycho-polkit-agent.service` | `/usr/lib/systemd/user/tycho-polkit-agent.service` | `~/.config/systemd/user/tycho-polkit-agent.service` |
| `bin/tycho-polkit-agent` | `/usr/bin/tycho-polkit-agent` | `~/.local/bin/tycho-polkit-agent` |

## Verification

Run the offline self-test suite (zero Python dependencies):

```bash
components/portals-polkit/bin/tycho-portals-verify.sh --self-test
```
