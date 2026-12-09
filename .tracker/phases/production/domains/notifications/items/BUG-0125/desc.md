## Problem Description
Phase 4C review F11: components/notifications/src/lib.rs:42,981. send_control_request reads the server response with MAX_CONTROL_LINE_BYTES (16_384), causing ControlRequest::History to fail with FrameTooLarge once ~20-50 notifications accumulate under default max_history = 50. Separate MAX_CONTROL_RESPONSE_BYTES (e.g. 524_288) for client reads and add a 50-entry History round-trip test.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
