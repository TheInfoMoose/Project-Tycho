## Problem Description
Phase 5A.1 review F4 (new defect, plan): FilesApp::new (components/tycho-files/src/tui.rs:126-130) skips resolve_start_dir when current_dir.is_absolute(), leaving direct library callers with unnormalized absolute paths like /tmp/work/.. where Path::parent() navigates incorrectly. Call resolve_start_dir unconditionally.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
