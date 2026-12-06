## Problem Description
From phase-1-2 review (F6, ipc.rs:224-308). In IpcServer::poll_once, a client that writes a request and calls shutdown(Shutdown::Write) while write_buf still has unflushed bytes due to WouldBlock hits Ok(0) on read, sets keep=false, and drops the connection with unsent response bytes. Track read_closed on ClientConn and retain until write_buf drains or flush fails.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
