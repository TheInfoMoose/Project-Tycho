## Problem Description
components/removable-media/bin/tycho-removable-media-ctl:28 and components/removable-media/README.md:31 still document ^/dev/[A-Za-z0-9._/-]+$ instead of the active ^/dev/[A-Za-z0-9._:/+-]+$ regex.

## Reproduction Steps
1. Inspect `crates/removable-media`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/removable-media`
