## Problem Description
In components/session-entry/src/main.rs (lines 438-470, 538-600), wait_for_compositor_or_signal calls send_request(ExitSession) with a 5s timeout before sending SIGTERM and starting the 3s grace timer, and readiness/startup-profile loops do not check SHUTDOWN_REQUESTED.

## Reproduction Steps
1. Inspect `crates/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/session-entry`
