## Problem Description
Phase 5B STEP 5J loosened prioritize_mounts_for_ui (components/tycho-files/src/ops.rs:973-981) without adding fuse.portal, fuse.gvfsd-fuse, or nfsd to is_virtual_filesystem (ops.rs:942-971). In live Wayland sessions running xdg-desktop-portal (portals-polkit), /run/user/<uid>/doc (fuse.portal) now leaks into the Mounts overlay as a [fixed] mount. Add fuse.portal, fuse.gvfsd-fuse, and nfsd to is_virtual_filesystem and assert exclusion in ops.rs tests.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
