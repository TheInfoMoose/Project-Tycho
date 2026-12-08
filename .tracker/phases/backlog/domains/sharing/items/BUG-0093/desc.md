## Problem Description
Phase 4A review F9 (components/sharing/src/lib.rs:159-173, src/main.rs:332): snapshot() and status --dry-run always query wayvnc.service even when remote_desktop.slot_command is customized, and missing resolvectl fails snapshot() with CommandSpawn instead of reporting mdns_active=false. Fix: degrade NotFound on resolvectl and support optional service_unit on RemoteDesktopSlot.

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
