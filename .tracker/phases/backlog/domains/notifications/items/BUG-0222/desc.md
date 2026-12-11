## Problem Description
Phase 5F review Card 2: history_window.set_default_height(480) with set_resizable(false) pins the drawer height even when empty, defeating ScrolledWindow propagate_natural_height, and shares the same top-right Layer::Overlay anchor/margins as active popups.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
