## Problem Description
Phase 5A review F2 (components/tycho-files/src/tui.rs:409-416,473-489,566-666): handle_mouse_event still changes selection during ConfirmDelete/Rename/Filter and ConfirmDelete re-computes active_targets() on y, risking permanent deletion of an unconfirmed file. Snapshot targets inside InputMode::ConfirmDelete { targets } and block pane mouse events during modal modes.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
