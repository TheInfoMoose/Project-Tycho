## Problem Description
Confirmed pre-release audit finding.

Neither `systemd/tycho-notifications.service` (`WantedBy=tycho-session.target`) nor `/usr/share/dbus-1/services/org.freedesktop.Notifications.service` D-Bus activation file exists in `components/notifications/` or `packaging/novos-manifest.toml`. Notifications daemon never auto-starts in a live session.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
