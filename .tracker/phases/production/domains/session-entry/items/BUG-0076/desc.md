## Problem Description
In components/session-entry/src/ipc.rs:161-189, kill(pid, 0) returning EPERM falls through to /proc/{pid}/stat, which returns ErrorKind::NotFound under hidepid=2 while /proc/self exists, returning Err instead of Ok(()). Return Ok(()) on EPERM or only treat NotFound as dead when rc == 0.

## Reproduction Steps
1. Inspect `components/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/session-entry`
