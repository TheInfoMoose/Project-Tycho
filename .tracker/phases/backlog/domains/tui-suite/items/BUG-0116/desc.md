## Problem Description
components/tui-suite/bin/tycho-slot-launch:552-559: command -v runs in the parent environment before exec env applies [slots.<id>.env], so slots configuring a custom PATH containing command exit 127. Fix: resolve command -v with PATH=MERGED_ENV[PATH] when PATH is set in MERGED_ENV.

## Reproduction Steps
1. Inspect `crates/tui-suite`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tui-suite`
