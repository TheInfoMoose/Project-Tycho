# Notifications (`notifications`)

## Scope
Custom Rust + GTK 4 notification daemon (`tycho-notifications` in `components/notifications`, D2, D4) implementing `org.freedesktop.Notifications` over D-Bus (`zbus`) and rendering transient/persistent notification surfaces via `wlr-layer-shell` (`gtk4-layer-shell`) with zero animations. Slot-swappable via `tycho-control` and eligible for Phase 5 pure-Rust UI evaluation.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`layer-shell`)
- **Configured by:** `tycho-control` (`slot-contract`)
