## Problem Description
Phase 4C review F19: components/osd/src/ui.rs:531-534 & lib.rs:386-388. run_osd_daemon never attaches close_request/signal exit to main_loop so _socket_handle is never dropped on shutdown; OsdSocketServer::bind does not unlink socket_path if fs::set_permissions(0o600) fails.

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
