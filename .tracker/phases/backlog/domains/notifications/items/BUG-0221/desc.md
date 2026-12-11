## Problem Description
Phase 5F review Card 1 (extends BUG-0138): resolve_notification_icon returns ThemeName for nonexistent absolute paths, preventing resolve_notification_icon_for_record from falling back to app_icon; parse_image_path_hint and resolve_notification_icon_for_record also leave leading localhost on file://localhost/ URIs.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
