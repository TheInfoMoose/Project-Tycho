## Problem Description
Imported from roadmap step `STEP 3O`: Harden session-entry with pre-spawn live-socket probe, Linux SO_PEERCRED peer-PID verification, and wait-ready --pid <u32>, and wire greeter to pass --pid + verify socket ownership (BUG-0059, BUG-0058, closes FEAT-0020, TASK-0007, FEAT-0008)
- Step ID: `STEP 3O`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/session-entry/{Cargo.toml`
  - `Cargo.lock`
  - `src/ipc.rs`
  - `src/main.rs}`
  - `components/greeter/bin/{tycho-greeter-session`
  - `tycho-greeter-verify.sh}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
