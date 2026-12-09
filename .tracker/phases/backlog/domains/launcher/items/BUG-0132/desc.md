## Problem Description
Phase 4C review F16: components/launcher/src/spotlight.rs:146,186-194. builtin_actions always uses terminal_wrapped_action for file_manager, spawning an extraneous terminal if the user swaps file_manager to a GUI app.

## Reproduction Steps
1. Inspect `crates/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/launcher`
