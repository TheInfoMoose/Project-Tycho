## Problem Description
components/greeter/bin/tycho-greeter-session:86-88,115-123,137-139 — EXIT trap runs before --dry-run exits and unconditionally executes rm -f on GREETER_SOCK, deleting pre-existing files/live sockets during --dry-run and error exits; pre-launch rm -f also unlinks active sockets before IpcServer::bind can return SocketInUse. Exit --dry-run before arming cleanup, track OWNED_GREETER_SOCK, drop pre-launch rm -f, guard cleanup unlink with owned non-symlink socket checks, and add regression checks in tycho-greeter-verify.sh.

## Reproduction Steps
1. Inspect `components/greeter`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/greeter`
