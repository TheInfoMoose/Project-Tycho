## Problem Description
Implement OSD & Notifications (`osd-notifications`) component: desktop notification daemon (D-Bus `org.freedesktop.Notifications`) and transient OSD popups (volume, brightness) rendered as thin ratatui surfaces.

Features:
- `osd_notifications_f1`: D-Bus notification listener and transient layer-shell OSD overlays

Rocket Factory component: `.rocket/components/osd-notifications.toml` (phase-3)

## Reproduction Steps
1. Inspect `components/osd-notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd-notifications`
