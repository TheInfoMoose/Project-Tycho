# Status Bar (`bar`)

## Scope
Status bar slot managed via `tycho-control`: starts as an unpinned Phase 1–2 off-the-shelf bar slot, then swaps cleanly to a thin `ratatui` bar rendered via `panel-host` (gated on Spike S4) in Phase 3 with keyboard and mouse parity for workspace switching and launching TUI popovers (`tui-suite`).

## Connections
- **Configured by:** `tycho-control`
- **Depends on:** `panel-host` (Phase 3, gated on Spike S4)
- **Triggers:** `tui-suite`
