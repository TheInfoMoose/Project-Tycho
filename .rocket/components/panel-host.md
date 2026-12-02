# TUI Panel Host (`panel-host`)

## Status
Placeholder — gated on **Spike S4**, which evaluates `wlr-layer-shell` + `ratatui` rendering vs. existing panel modes before committing to Phase 3 `bar`, `launcher`, and `osd-notifications` migration (`tycho-control` swaps slots when Spike S4 completes).

## Scope
Hosts TUI apps (`bar`, `launcher`, popovers, OSD, notifications) inside Wayland `wlr-layer-shell` surfaces with keyboard and mouse parity.

## Connections
- **Consumed by:** `bar`, `launcher`, `osd-notifications` (Phase 3 swaps coordinated by `tycho-control`)
