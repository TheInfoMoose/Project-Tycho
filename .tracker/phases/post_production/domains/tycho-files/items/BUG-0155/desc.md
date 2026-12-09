## Problem Description
Phase 5A.1 review F2 (regression, plan): prioritize_mounts_for_ui in components/tycho-files/src/ops.rs:973-991 requires device.starts_with('/dev/') || mount_point == '/' alongside !is_virtual_filesystem, silently dropping cifs/smb3, nfs/nfs4, fuse.sshfs, 9p, zfs, and virtiofs mounts outside mount_root as well as overlay-backed '/' root filesystems. Retain removable || mount_point=='/' || !is_virtual_filesystem(&mount.fs_type) and add regression test coverage.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
