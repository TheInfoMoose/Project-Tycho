## Problem Description
Phase 5A review F6 (components/tycho-files/src/tui.rs:553-560,1085-1125, ops.rs:902-939): pressing e in Mounts queues EjectMount without checking mount.removable, and all /proc/mounts pseudo-filesystems bury /run/media drives. Refuse eject when !mount.removable and prioritize removable/real block mounts in the drawer.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
