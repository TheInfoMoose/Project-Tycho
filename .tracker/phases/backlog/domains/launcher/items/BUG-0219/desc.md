## Problem Description
In components/launcher/src/spotlight.rs (lines 483-516), DesktopEntry.actions converted into SpotlightAction omit parent DesktopEntry.terminal and working_dir when building launch plans.

## Reproduction Steps
1. Inspect `crates/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/launcher`
