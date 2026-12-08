## Problem Description
Phase 4B review Card 10 (components/tycho-control/src/main.rs:173-175,243-289): slots set browser --dry-run consumes --dry-run as <CMD> and writes it to disk; global -h/--help scan intercepts --arg -h.

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
