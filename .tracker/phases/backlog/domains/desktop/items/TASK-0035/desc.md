## Problem Description
Phase 0 review F7 (origin: coder). scripts/measure-baseline.sh:175-252 --self-test passes with F1/F2/F5/F6 present. Add self-test assertions for appending into an existing multi-section report, compositor/shell RSS extraction, malformed --meminfo non-zero exit, and N/A bullet output.

## Reproduction Steps
1. Inspect `crates/desktop`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/desktop`
