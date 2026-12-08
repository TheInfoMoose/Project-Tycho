## Problem Description
Phase 4B review Card 11 (components/tycho-control/src/compiler.rs:131-173,238-240): ControlConfig::validate does not reject empty xkb_layout (rejected by tycho-input-apply) or duplicate output connectors (rejected by tycho-compositor).

## Reproduction Steps
1. Inspect `crates/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-control`
