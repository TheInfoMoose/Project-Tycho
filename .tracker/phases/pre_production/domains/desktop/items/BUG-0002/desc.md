## Problem Description
Phase 0 review F2 (origin: coder). scripts/measure-baseline.sh:148-153,166-168 populates Top Compositor/Shell RSS with line 1 of all user processes by RSS (top_one), so steamwebhelper or any heavy app overwrites compositor/shell RSS during TASK-0022 captures. Fix: filter known compositor/shell process names with N/A fallback, or relabel column.

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
