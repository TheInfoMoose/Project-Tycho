## Problem Description
Phase 4B review Card 3 (components/tui-suite/bin/tycho-slot-launch:134-191): parse_slot_command only extracts command = "..." and drops args = [...] (and env), breaking tycho-control default power_menu (--menu) and any slots set --arg overrides.

## Reproduction Steps
1. Inspect `components/tui-suite`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tui-suite`
