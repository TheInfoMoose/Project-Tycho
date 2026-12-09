## Problem Description
Confirmed pre-release audit finding.

- `components/launcher/src/main.rs:178` runs synchronous `.desktop` scanning before the toggle-socket check.
- `components/launcher/src/ui.rs:726-785,1193-1245` tears down and rebuilds all `ListBoxRow` widgets on every keystroke.
- `components/launcher/src/ui.rs:646,1136` uses `Layer::Top` rather than `Layer::Overlay`.

## Reproduction Steps
1. Inspect `components/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/launcher`
