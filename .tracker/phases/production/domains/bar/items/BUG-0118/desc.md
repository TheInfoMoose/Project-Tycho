## Problem Description
Phase 4C review F2: components/bar/src/sni.rs:105-112,171-190,288,315-331 & ui.rs:594-618. register_item leaves icon_name empty and stores raw D-Bus service name as title/id; update_metadata is test-only and nothing queries org.kde.StatusNotifierItem properties (Id, Title, IconName, Status) over D-Bus. Tray buttons connect no click handler (Activate). NameOwnerChanged removes vanished items without emitting StatusNotifierItemUnregistered, and proxy init failure drops the watcher connection silently.

## Reproduction Steps
1. Inspect `components/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/bar`
