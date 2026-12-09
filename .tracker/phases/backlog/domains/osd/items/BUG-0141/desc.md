## Problem Description
F8 (Phase 4C.1 review): components/osd/src/main.rs:53-105 does not short-circuit -h/--help before the --send/--once conflict check (unlike bar and notifications), and --send combined with --dry-run is not rejected so --send silently sends to the live OSD socket.

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
