## Problem Description
F4 (Phase 4C.1 review): components/launcher/src/ui.rs:203-214 (resolve_icon_source) and components/notifications/src/ui.rs:102-113 (resolve_notification_icon) fall through to ThemeName(abs_path) when an absolute icon path does not exist on disk, causing GTK Image::from_icon_name to show image-missing instead of the fallback app icon (launcher) or omitting the icon (notifications).

## Reproduction Steps
1. Inspect `crates/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/launcher`
