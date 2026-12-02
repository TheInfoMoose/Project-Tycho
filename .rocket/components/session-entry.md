# Session Entry & Terminal (`session-entry`)

## Scope
Provides the side-by-side Wayland session entry (`.desktop` / display-manager target), environment initialization, unpinned `terminal` slot daemon managed via `tycho-control`, and startup profile launcher.

## Connections
- **Depends on:** `river-adapter` (provisional) or optional compositor adapter, `tycho-control`, `portals-polkit`, `lock-idle`, `clipboard`, `display-wallpaper`, `keyring-secrets`
- **Launches:** `tui-suite`, `bar`, `launcher`, `osd-notifications`
