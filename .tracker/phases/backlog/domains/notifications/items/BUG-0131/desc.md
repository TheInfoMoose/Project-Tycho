## Problem Description
Phase 4C review F12: components/notifications/src/ui.rs:190-201, components/osd/src/ui.rs:257-268, components/launcher/src/ui.rs:264-268. When XDG_RUNTIME_DIR is unset, notifications and osd read non-exported env::var(UID) and fall back to process PID (breaking CLI-to-daemon discovery; sibling of BUG-0069), while launcher falls back to shared /tmp/tycho-launcher.sock without per-UID isolation.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
