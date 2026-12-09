## Problem Description
Phase 4C review F17: components/bar/src/ui.rs:538-619. apply_snapshot removes and rebuilds all workspace pills and tray buttons on every 2s poll even when state is unchanged, interrupting hover/press interactions. Diff before rebuilding.

## Reproduction Steps
1. Inspect `crates/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/bar`
