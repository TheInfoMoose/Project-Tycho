# App & Command Launcher (`launcher`)

## Scope
Provides fast keyboard- and mouse-driven app/command launching under a `tycho-control` slot contract: integrates an off-the-shelf launcher in Phase 1–2, then swaps cleanly to a thin `ratatui` app on `panel-host` in Phase 3 (gated on Spike S4).

## Connections
- **Configured by:** `tycho-control`
- **Depends on:** `panel-host` (Phase 3, gated on Spike S4)
- **Consumed by:** `session-entry`
