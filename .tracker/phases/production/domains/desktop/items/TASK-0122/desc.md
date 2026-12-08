## Problem Description
Imported from roadmap step `STEP 4I`: Harden sharing SMB share validation against Debian merged-usr symlinks (/bin, /sbin, /lib, /lib64), /run, Samba \ line-continuation in path/comment, and trailing-space share names / deduplication collisions (BUG-0091)
- Step ID: `STEP 4I`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `components/sharing/src/config.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
