## Problem Description
Phase 4A review F8 (components/sharing/src/config.rs:13-15,248-386,427-459): Debian merged-usr /bin, /sbin, /lib, /lib64 symlink to /usr (bypassing SENSITIVE_SYSTEM_DIRS), /run exposes runtime sockets, trailing '\' in path triggers Samba line continuation eating 'read only = yes', and 'Public' vs 'Public ' collide in Samba after header trimming. Fix: block /bin, /sbin, /lib, /lib64, /run; reject '\' in path/comment; reject leading/trailing whitespace in share names.

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
