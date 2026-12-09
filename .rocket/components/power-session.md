# Power Menu & Hardware Keys (`power-session`)

## Scope
GTK 4 port of `sway-power-menu` (`tycho-power-session` in `components/power-session`, D4, D6, D9) rendered on `gtk4-layer-shell` with zero animations, wired to `systemd-logind`, `tycho-compositor` IPC session exit, and Performance / Balanced / Power-Saver profile switching. Handles hardware volume, brightness, media key, and lid-switch bindings feeding `osd` and `audio-media`.

## Connections
- **Contained by:** `desktop`
- **Data flow to:** `tycho-compositor` (`session-ipc`), `osd` (`osd-trigger`), `audio-media` (`media-keys`)
- **Invokes:** `lock-idle`
