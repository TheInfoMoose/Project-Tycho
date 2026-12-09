# XWayland, Theming & MIME Defaults (`desktop-compat`)

## Scope
Graphical and gaming compatibility layer (`components/desktop-compat`, D4, D10): optional `XWayland` + GLAMOR bridge in `tycho-compositor` with multi-aspect HiDPI scaling for Steam/Proton and legacy X11 apps, unified cursor and GTK/Qt dark-mode portal theming, font stack (`config/60-tycho-fonts.conf`), and `xdg-mime` default handlers (`config/tycho-mimeapps.list` wired to `chromium`, `rio`, and `tycho-files`). Ships `bin/tycho-desktop-compat-init`, `bin/tycho-desktop-compat-verify.sh`, `config/desktop-compat.conf`, and `systemd/tycho-desktop-compat.service`.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`xwayland-bridge`), `portals-polkit`
