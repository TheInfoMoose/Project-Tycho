# OSD & Notifications (`osd-notifications`)

## Scope
Handles `org.freedesktop.Notifications` over D-Bus and renders transient OSDs (volume, brightness, overflow alerts): Phase 1–2 off-the-shelf `notifications` slot managed via `tycho-control`, swapped to thin `ratatui` surfaces via `panel-host` (gated on Spike S4) in Phase 3.

## Connections
- **Configured by:** `tycho-control`
- **Depends on:** `panel-host` (Phase 3, gated on Spike S4)
- **Consumed by:** `session-entry`
