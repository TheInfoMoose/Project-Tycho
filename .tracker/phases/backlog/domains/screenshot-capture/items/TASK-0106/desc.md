## Problem Description
Extend components/screenshot-capture/bin/tycho-capture-verify.sh to cover live --clipboard stdout piping to wl-copy, live --save verifying wl-copy is skipped, and immediate recorder exit failure in record start.

## Reproduction Steps
1. Inspect `crates/screenshot-capture`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/screenshot-capture`
