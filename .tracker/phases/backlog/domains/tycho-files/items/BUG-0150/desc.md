## Problem Description
Phase 5A review F8 (components/tycho-files/src/tui.rs:509-515,833,850): handle_rename_key splits on commas even when targets.len() == 1 (breaking filenames containing ','), and truncate_ellipsis cuts off the active typing tail in the footer.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
