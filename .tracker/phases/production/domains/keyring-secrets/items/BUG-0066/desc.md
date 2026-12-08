## Problem Description
components/keyring-secrets/bin/tycho-keyring-init:233-240: probe_rc != 0 && != 1 treats ssh-add exit 127/126 identically to exit 2 (unreachable/stale socket), unlinking a live fallback ssh-agent socket and spawning a duplicate agent. Fix: only unlink/respawn on probe_rc == 2; preserve socket and report error on 126/127; add missing TYCHO_SSH_ADD_BIN test in tycho-keyring-verify.sh.

## Reproduction Steps
1. Inspect `components/keyring-secrets`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/keyring-secrets`
