## Problem Description
Phase 5A review F11 (components/tycho-files/src/ops.rs:370-380,408-419): resolve_canonical_for_containment follows symlinks so Overwrite skips moving src when target is a symlink to src, and remove_entry_no_follow deletes existing target before move_single_path succeeds with no rollback on error.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
