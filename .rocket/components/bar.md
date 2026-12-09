# Status Bar (`bar`)

## Scope
GTK 4 `wlr-layer-shell` panel and status bar (`tycho-bar` in `components/bar`, D2, D4, D9, D11) displaying workspaces via `tycho-compositor` IPC, clock, built-in D-Bus `StatusNotifierItem` (SNI) / `StatusNotifierWatcher` tray (folded directly into `bar` per D4), and quick-access controls for Network/`bluetui`, Audio, Power Profiles, and `btop`. Slot-swappable via `tycho-control`, zero animations, and eligible for Phase 5 pure-Rust UI evaluation.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`layer-shell-ipc`)
- **Configured by:** `tycho-control` (`slot-contract`)
- **Invokes:** `tui-suite`, `network` (`quick-network`)
