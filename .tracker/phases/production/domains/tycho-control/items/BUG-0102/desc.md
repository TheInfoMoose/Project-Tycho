## Problem Description
Phase 4B review Card 2 (components/tycho-control/src/bridge.rs:585-589): SystemControlBackend::apply_input_config invokes tycho-input-apply with TYCHO_INPUT_CONFIG without clearing inherited TYCHO_KB_REPEAT_*, TYCHO_POINTER_*, and TYCHO_TOUCHPAD_* session env vars, causing tycho-input-apply to revert all 6 settings to stale session values.

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
