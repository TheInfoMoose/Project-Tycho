## Problem Description
Phase 4C review F3: components/osd/src/ui.rs:429-456. In tycho-osd-compositor-ipc thread, backoff sleep runs only on UnixStream::connect Err(_). If connect succeeds and the stream closes (EOF), write fails, or read_bounded_line errors (e.g. FrameTooLarge), the loop immediately reconnects with zero sleep at 100% CPU, violating STEP 4Y bounded reconnect backoff.

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
