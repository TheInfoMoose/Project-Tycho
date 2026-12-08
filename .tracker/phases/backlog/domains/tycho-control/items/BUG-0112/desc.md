## Problem Description
Phase 4B review Card 12 (components/tycho-control/src/bridge.rs:435-445): validate_path_arg allows leading '-' paths that tycho-network-ctl and tycho-sharing-ctl parse as --dry-run/-h flags.

## Reproduction Steps
1. Inspect `crates/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-control`
