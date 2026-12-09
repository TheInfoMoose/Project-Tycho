# Removable Media Automount (`removable-media`)

## Scope
Headless `udisks2` + Polkit automatic mounting and safe ejection of USB and external drives (`components/removable-media`, D4) over D-Bus (`org.freedesktop.UDisks2`), exposing mount state for `tycho-files` and the `file_manager` slot. Ships `bin/tycho-removable-media-daemon`, `bin/tycho-removable-media-ctl`, `bin/tycho-removable-media-verify.sh`, `config/removable-media.conf`, and `systemd/tycho-removable-media.service`.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `portals-polkit`
- **Used by:** `tycho-files` (`udisks2-mounts`)
