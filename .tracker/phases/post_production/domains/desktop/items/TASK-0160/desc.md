## Problem Description
Imported from roadmap step `STEP 5P`: Fix BUG-0160: add "fuse.portal", "fuse.gvfsd-fuse", and "nfsd" to is_virtual_filesystem in components/tycho-files/src/ops.rs so live Wayland portal/GVFS/nfsd pseudo-mounts do not leak into prioritize_mounts_for_ui, with unit tests
- Step ID: `STEP 5P`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/tycho-files/src/ops.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
