## Problem Description
Phase 4C review F7: components/bar/src/lib.rs:334-360 & ui.rs:665-705. run_json_command calls Command::output() with no timeout; a hung subsystem CLI (audio/network/power) holds refresh_in_flight=true indefinitely and stalls all subsequent bar updates.

## Reproduction Steps
1. Inspect `crates/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/bar`
