## Problem Description
Phase 5A review F4 (components/tycho-files/src/tui.rs:202-227, preview.rs:159-231,392-479, ops.rs:689-729): cursor moves onto dirs run duplicate synchronous read_dir with mismatched sort order; inspect_tar_reader scans entire tar/gzip streams past max_entries; build_preview lacks meta.is_file() guard for FIFOs/device nodes. Rely on IndexWorker for dir previews, bound tar iteration at max_entries+1, and classify non-regular files safely before opening.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
