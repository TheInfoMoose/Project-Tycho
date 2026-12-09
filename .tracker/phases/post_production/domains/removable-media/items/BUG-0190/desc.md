## Problem Description
Confirmed pre-release audit finding.

`components/removable-media/config/removable-media.conf:30`, `bin/tycho-removable-media-ctl:128`, and `components/tycho-files/src/lib.rs:81` expect `/run/media`, whereas Debian `udisks2` defaults to `/media/$USER` without a `UDISKS_FILESYSTEM_SHARED=1` udev rule. (Note: usage regex doc is already tracked in BUG-0083.)

## Reproduction Steps
1. Inspect `components/removable-media`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/removable-media`
