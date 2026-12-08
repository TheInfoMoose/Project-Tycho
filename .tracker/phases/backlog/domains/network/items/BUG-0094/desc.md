## Problem Description
Phase 4A review F10 (components/network/src/lib.rs:85-96, components/sharing/src/main.rs:260-296): write_all()? on child.stdin returns Err(BrokenPipe) before wait_with_output() when pkexec exits early (e.g. Polkit auth cancel/denied), leaking child and hiding real stderr. sharing/src/main.rs:266 also inherits stdin when stdin_payload is None. Fix: ignore BrokenPipe on stdin write, always reap via wait_with_output(), and set Stdio::null() when stdin is None.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
