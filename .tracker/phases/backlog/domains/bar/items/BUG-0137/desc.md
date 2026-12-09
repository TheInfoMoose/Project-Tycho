## Problem Description
F3 (Phase 4C.1 review): components/bar/src/sni.rs:255-290 overwrites entry.title with new_id whenever title is empty/None even if entry.title was previously populated with a real title; register_status_notifier_item (lines 352-380) spawns a new blocking metadata fetch thread on duplicate registrations without dedup and does not trigger an immediate bar refresh when metadata arrives.

## Reproduction Steps
1. Inspect `crates/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/bar`
