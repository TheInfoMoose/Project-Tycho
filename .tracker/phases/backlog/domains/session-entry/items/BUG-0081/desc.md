## Problem Description
components/session-entry/src/ipc.rs:147-172,192,200-205,787-823 — is_process_alive returns early on Some(libc::EPERM) and passes kill_eperm=false to evaluate_proc_stat_result, leaving the tested kill_eperm=true branch dead in production and skipping readable /proc/{pid}/stat zombie ('Z'/'X') checks for cross-UID processes under hidepid=0. Route EPERM into evaluate_proc_stat_result(..., true, ...) so readable Z/X states are rejected while NotFound is tolerated on EPERM.

## Reproduction Steps
1. Inspect `crates/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/session-entry`
