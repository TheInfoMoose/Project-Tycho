## Problem Description
Phase 4C review F6: components/bar/src/lib.rs:493-503. SystemBarBackend::launch_quick_action calls Command::spawn() and drops Child without waiting/reaping, accumulating defunct zombie processes in the long-lived tycho-bar daemon (sibling of BUG-0056).

## Reproduction Steps
1. Inspect `crates/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/bar`
