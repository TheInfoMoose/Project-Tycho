## Problem Description
Confirmed pre-release audit findings.

- `components/osd/src/ui.rs:538-548,638-642` fail to call `main_loop.quit()` in `close_request`/`destroy`.
- `components/osd/src/ui.rs:591` (`timeout_add_local(25ms)`) and `components/osd/src/rust_ui.rs:896` (`rx.recv_timeout(25ms)`) wake unconditionally at 40 Hz even while hidden/idle.
- `components/osd/src/rust_ui.rs:117-263,332-480` renders uppercase-only 5x7 glyphs (`to_ascii_uppercase()` at `:119`) and ignores `presentation.icon_name`. (Note: UID->PID socket is in BUG-0131, `--send --dry-run` in BUG-0141, `--benchmark-frames` in BUG-0151.)

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
