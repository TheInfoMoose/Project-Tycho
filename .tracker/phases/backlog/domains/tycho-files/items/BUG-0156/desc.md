## Problem Description
Phase 5A.1 review F3 (old bug, pre-existing): Sibling of BUG-0145 FIFO guard in preview.rs. ops::inspect_archive (components/tycho-files/src/ops.rs:855-876) calls File::open without checking metadata().is_file(), so tycho-files --inspect on a FIFO with an archive extension blocks indefinitely.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
