## Problem Description
Phase 4C review F14: components/notifications/src/lib.rs:488 & ui.rs:92-99,364-418. GetCapabilities advertises icon-static and NotificationRecord stores app_icon, but FormattedCard omits app_icon and the GTK 4 card renderer creates no icon widget. Carry app_icon in FormattedCard and render theme/file icons.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
