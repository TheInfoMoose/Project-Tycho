## Problem Description
Phase 1 Review Finding F11 (`components/tycho-compositor/src/ipc.rs:217-246,304-307,552-558`).

Two IPC framing/transport bugs in `IpcServer`:
1. In `poll_once`, `client.buf[..MAX_IPC_LINE_BYTES].contains(&b'\n')` stays true if a client sends a leading `\n` followed by megabytes without a second newline, allowing unbounded buffer allocation before lines are drained; conversely, a valid exact 65536-byte line plus `\n` at index 65536 is falsely rejected as `frame_too_large`.
2. `write_json_line` calls `stream.write_all` on non-blocking `UnixStream`s without handling `ErrorKind::WouldBlock` / partial writes, dropping subscribers or truncating JSON frames under backpressure.

Fix sketch: Enforce a hard per-client read buffer cap with exact `..=MAX_IPC_LINE_BYTES` line framing, and queue per-client/subscriber write buffers flushed across polls instead of dropping on `WouldBlock`. Blast radius: `components/tycho-compositor/src/ipc.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
