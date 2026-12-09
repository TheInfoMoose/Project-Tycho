# On-Screen Display (OSD) (`osd`)

## Scope
Transient GTK 4 on-screen display overlay (`tycho-osd` in `components/osd`, D2, D4, D9) rendering instant-snap volume, brightness, Caps Lock, and power-profile indicators on the `wlr-layer-shell` overlay layer with zero animations. Driven by PipeWire audio status, backlight state, `power-session` triggers, and `tycho-compositor` IPC.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`layer-shell-ipc`)
- **Configured by:** `tycho-control` (`slot-contract`)
- **Data flow to:** `audio-media` (`volume-status`)
- **Triggered by:** `power-session` (`osd-trigger`)
