## Problem Description
Imported from roadmap step `STEP 5J`: Fix Phase 5A.1 tycho-files regressions: propagate preview_error on MillerSnapshot to stop unreadable-directory infinite IndexWorker reindex loops & restore PreviewContent::Error (BUG-0154), and retain network (cifs/nfs/fuse.sshfs), zfs/virtiofs, and overlay / mounts in prioritize_mounts_for_ui (BUG-0155)
- Step ID: `STEP 5J`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/tycho-files/src/{fs_core`
  - `tui`
  - `ops}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
