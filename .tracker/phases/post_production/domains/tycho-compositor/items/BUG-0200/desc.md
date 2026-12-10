## Problem Description
In IpcServer::poll_once_inner (components/tycho-compositor/src/ipc.rs:507-583), breaking on LineOutcome::DeferInputReload leaves any pipelined trailing newline-delimited request in client.buf. Subsequent polls only parse client.buf inside the Ok(n) arm of client.stream.read(), so WouldBlock strands the buffered command (deadlocking the client) and keeps has_active_clients() permanently true (spinning the event loop at 16 ms). Fix: drain complete lines from client.buf before/outside Ok(n) on each poll.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
