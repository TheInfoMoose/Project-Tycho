## Problem Description
Phase 5A review F12 (components/tycho-files/src/fs_core.rs:138-142): index_directory only skips NotFound on per-entry symlink_metadata and fails the entire directory on PermissionDenied (e.g. inaccessible FUSE mounts like /run/user/UID/gvfs), unlike preview.rs:176.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
