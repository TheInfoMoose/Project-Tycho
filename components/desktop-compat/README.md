# `desktop-compat` — XWayland, Theming & MIME Defaults

Graphical and gaming compatibility layer for Project-Tycho (`FEAT-0004`, `FEAT-0005`, `TASK-0018`).
Provides unified Wayland-native toolkit environment configuration, optional XWayland + GLAMOR HiDPI settings for Steam/Proton and legacy X11 clients, dark-mode and zero-animation portal settings, fontconfig fallback stacks, and `XDG_CURRENT_DESKTOP=Tycho` MIME defaults.

## Capabilities

- **Optional XWayland + GLAMOR (`tycho-compositor --xwayland`):** Exposes `TYCHO_XWAYLAND_ENABLE` (`1` by default) and `TYCHO_XWAYLAND_DPI` (`96` at 1x scale, `192` at 2x HiDPI scale) for compositor XWayland bridge and `Xft/DPI` resource alignment across Steam, Proton, and legacy X11 apps.
- **Wayland Toolkit Environment Variables:** Exports consistent session defaults for native Wayland backends:
  - `XCURSOR_THEME`, `XCURSOR_SIZE`
  - `QT_QPA_PLATFORM=wayland;xcb` and `QT_QPA_PLATFORMTHEME` (default `gtk3`)
  - `SDL_VIDEODRIVER=wayland`
  - `MOZ_ENABLE_WAYLAND=1`
  - `ELECTRON_OZONE_PLATFORM_HINT=auto`
  - `GTK_THEME` (default `Adwaita-dark`)
- **Dark-Mode & Zero-Animation Portal Settings:** Applies `org.gnome.desktop.interface` keys via `gsettings` (`color-scheme=prefer-dark`, `cursor-theme`, `cursor-size`, `gtk-theme`, and `enable-animations=false` to match Tycho's instant-snap policy) for `xdg-desktop-portal-gtk` and GTK/libadwaita clients.
- **Fontconfig Fallback Stack (`60-tycho-fonts.conf`):** Configures `sans-serif` (`Noto Sans`, `DejaVu Sans`), `serif` (`Noto Serif`, `DejaVu Serif`), and `monospace` (`JetBrains Mono`, `DejaVu Sans Mono`) preference lists with RGB subpixel antialiasing and slight hinting (`hintslight`).
- **Desktop-Scoped MIME Defaults (`tycho-mimeapps.list`):** Provides `/etc/xdg/tycho-mimeapps.list`, matched automatically by `xdg-mime`, GLib, and Qt when `XDG_CURRENT_DESKTOP=Tycho`. Web links (`text/html`, `x-scheme-handler/http`, `x-scheme-handler/https`) default to `chromium.desktop` primary (aligned with `tui-suite` / D10) with `firefox.desktop` retained as fallback. Per-user overrides in `${XDG_CONFIG_HOME:-~/.config}/mimeapps.list` take precedence.

## Configuration Precedence

`tycho-desktop-compat-init` loads settings from lowest to highest precedence:

1. Built-in defaults matching `config/desktop-compat.conf`
2. `/etc/tycho/desktop-compat.conf`
3. `${XDG_CONFIG_HOME:-~/.config}/tycho/desktop-compat.conf` (or solely `$TYCHO_DESKTOP_COMPAT_CONFIG` when set)
4. Explicit process environment variables

## Install Paths

| Repository Path | Target Install Path |
|---|---|
| `config/desktop-compat.conf` | `/etc/tycho/desktop-compat.conf` |
| `config/tycho-mimeapps.list` | `/etc/xdg/tycho-mimeapps.list` |
| `config/60-tycho-fonts.conf` | `/etc/fonts/conf.d/60-tycho-fonts.conf` |
| `systemd/tycho-desktop-compat.service` | `/usr/lib/systemd/user/tycho-desktop-compat.service` |
| `bin/tycho-desktop-compat-init` | `/usr/bin/tycho-desktop-compat-init` |

## Verification

Run the offline self-test suite:

```bash
components/desktop-compat/bin/tycho-desktop-compat-verify.sh --self-test
```
