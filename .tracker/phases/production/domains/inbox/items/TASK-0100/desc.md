## Problem Description
Imported from roadmap step `STEP 3U`: Reject Linux zombie/dead processes via /proc/{pid}/stat in session-entry is_process_alive (BUG-0065) and restrict keyring-secrets fallback ssh-agent unlink/respawn to ssh-add exit 2 (BUG-0066)
- Step ID: `STEP 3U`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/session-entry/src/ipc.rs`
  - `components/keyring-secrets/bin/{tycho-keyring-init`
  - `tycho-keyring-verify.sh}`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
