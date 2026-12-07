## Problem Description
Phase 3B review F6 (components/keyring-secrets/bin/tycho-keyring-init:230-266): --dry-run omits SSH_AUTH_SOCK when TYCHO_SSH_AGENT_ENABLE=0, but live gnome-keyring mode still exports and propagates SSH_AUTH_SOCK from gnome-keyring-daemon stdout.

## Reproduction Steps
1. Inspect `crates/keyring-secrets`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/keyring-secrets`
