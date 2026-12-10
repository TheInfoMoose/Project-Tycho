## Problem Description
In components/bar/src/ui.rs (lines 801-824), apply_snapshot_to_entry unconditionally takes the IconName branch when !item.icon_name.is_empty(), without checking gtk4::IconTheme::has_icon() to fall back to decoded item.icon_pixmap.

## Reproduction Steps
1. Inspect `crates/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/bar`
