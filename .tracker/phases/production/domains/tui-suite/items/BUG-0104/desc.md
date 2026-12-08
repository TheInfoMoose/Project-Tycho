## Problem Description
Phase 4B review Card 4 (components/tui-suite/bin/tycho-slot-launch:105-125,171-187): resolve_slots_file picks a single file instead of layering user.d/*.toml -> user slots.toml -> /etc/tycho/slots.toml -> fallback, breaking partial overrides and --in-terminal.

## Reproduction Steps
1. Inspect `components/tui-suite`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tui-suite`
