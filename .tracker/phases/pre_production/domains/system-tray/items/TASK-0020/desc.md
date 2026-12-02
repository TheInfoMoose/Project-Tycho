## Problem Description
Research task for placeholder component System Tray (SNI) (`system-tray`): evaluate incorporating `org.kde.StatusNotifierWatcher` / AppIndicator support (for Steam, Discord, OBS, VPN clients) into `bar` or a popover versus explicitly excluding system tray support under the feature budget.

Placeholder features:
- `system_tray_f1`: Evaluate StatusNotifierItem (SNI) tray in bar/popover vs. explicit feature-budget exclusion

Rocket Factory component: `.rocket/components/system-tray.toml` (placeholder, needs-decision)

## Reproduction Steps
1. Inspect `components/system-tray`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/system-tray`
