## Problem Description
Confirmed pre-release audit findings.

- `components/notifications/src/ui.rs:571-577` connects `close_request` only and omits `window.connect_destroy`.
- `components/notifications/src/lib.rs:322-328,362` unconditionally pushes to `history` even when `replaces_id` updates an active notification (duplicate history entries).
- `components/notifications/src/main.rs:123-134` `--notify-test` rejects summaries/bodies starting with `'-'`.
- `components/notifications/src/lib.rs:486-522` advertises `"icon-static"` (`:491`) yet ignores `image-data`/`image-path` hints.
- `ControlRequest::History` (`lib.rs:710`) has no `--history` CLI flag (`main.rs:14-146`) or GUI history drawer.
- `components/notifications/src/ui.rs:557-569` runs an unconditional 250ms (4 Hz) timer even when idle, and `:391-407,544-545` rebuilds all cards + calls `window.present()` on every change. (Note: UID->PID fallback socket is in BUG-0131.)

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
