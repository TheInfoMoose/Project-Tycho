## Problem Description
Research task for placeholder component TUI Panel Host (`panel-host`): architecture spike comparing existing layer-shell panel modes vs. a lightweight VT/cell-grid renderer to host TUI widgets (`bar`, `launcher`, `osd-notifications`) without premature VT-core tech debt.

Placeholder features:
- `panel_host_f1`: Architecture spike: evaluate existing layer-shell panel modes vs. minimal VT/cell-grid host
- `panel_host_f2`: Layer-shell anchoring, keyboard/mouse parity, and focus handling for hosted TUIs

Rocket Factory component: `.rocket/components/panel-host.toml` (placeholder, needs-spike)

## Reproduction Steps
1. Inspect `components/panel-host`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/panel-host`
