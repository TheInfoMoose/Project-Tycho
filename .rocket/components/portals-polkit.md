# XDG Portal & Polkit Agent (`portals-polkit`)

## Scope
XDG desktop portal stack (`xdg-desktop-portal`, `xdg-desktop-portal-gtk` on GTK 4, and screencast capture backend for `tycho-compositor`) paired with the session Polkit authentication agent (`components/portals-polkit`, D4). Ships `bin/tycho-polkit-agent`, `bin/tycho-portals-verify.sh`, `config/tycho-portals.conf`, `config/xdg-desktop-portal-wlr.conf`, and `systemd/tycho-polkit-agent.service` over D-Bus (`org.freedesktop.portal.*` and Polkit).

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`screencast-capture`), `audio-media` (`pipewire-portal`)
- **Used by:** `session-entry`, `desktop-compat`, `screenshot-capture`, `removable-media`, `network` (`polkit-helper`), `sharing` (`polkit-helper`)
