## Problem Description
components/session-entry/src/lib.rs:183-200 (sibling: components/power-session/src/actions.rs:294-306) — SystemProcessRunner::spawn_detached drops std::process::Child without reaping, so exited startup-profile children remain <defunct> zombies for the entire tycho-session lifetime; SystemActionRunner::spawn_detached shares the same pattern (latent until Phase 3B resident GUI). Reap detached children on a lightweight waiter thread or double-fork.

## Reproduction Steps
1. Inspect `crates/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/session-entry`
