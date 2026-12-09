## Problem Description
Imported from roadmap step `STEP 5F`: Harden components/tycho-files core & preview: add resolve_start_dir + normalize relative paths in index_miller_columns (BUG-0142), stop inspect_tar_reader after max_entries + 1 & guard build_preview against non-regular special files/FIFOs (BUG-0145), and add is_virtual_filesystem + prioritize_mounts_for_ui (BUG-0147) (TASK-0150)
- Step ID: `STEP 5F`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/tycho-files/src/{fs_core`
  - `ops`
  - `preview}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
