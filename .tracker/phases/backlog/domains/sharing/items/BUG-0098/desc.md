## Problem Description
components/sharing/src/config.rs:39-43 blocks /run and merged-usr aliases (/bin, /sbin, /lib, /lib64) lexically via normalize_absolute_path, but omits /var/run (a symlink to /run on Debian) and /var/lock, allowing SMB shares targeting /var/run or /var/run/dbus to bypass the /run restriction. Add /var/run and /var/lock to SENSITIVE_SYSTEM_DIRS with tests.

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
