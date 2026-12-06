## Problem Description
Phase 0 review F3 (origin: plan). Root nebulous.component.toml:5,12-15 still describes retired swappable compositor adapters and omits docs/DE_ARCHITECTURE.md because STEP 0C omitted it from ALLOWED_FILES. Fix: sync description and files in root nebulous.component.toml to match .rocket/components/desktop.toml.

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
