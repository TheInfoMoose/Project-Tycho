## Problem Description
In components/removable-media/bin/tycho-removable-media-ctl:110, validate_block_dev regex ^/dev/[A-Za-z0-9._/-]+$ rejects colons (:), causing valid udev/UDisks2 stable paths such as /dev/disk/by-id/usb-...-0:0-part1 and /dev/disk/by-path/pci-0000:00:14.0-... to exit 2. Allow colons in validate_block_dev while still rejecting .. and metacharacters, and add a by-id test to tycho-removable-media-verify.sh.

## Reproduction Steps
1. Inspect `components/removable-media`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/removable-media`
