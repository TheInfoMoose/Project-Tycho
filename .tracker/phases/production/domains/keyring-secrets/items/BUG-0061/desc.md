## Problem Description
Phase 3B review F5 (components/keyring-secrets/bin/tycho-keyring-init:223-227): [[ ! -S fallback_sock ]] skips launching ssh-agent when a stale Unix socket file remains after a crash, propagating a dead SSH_AUTH_SOCK (ECONNREFUSED). Probe socket liveness and unlink stale non-listening sockets (refusing symlinks/non-sockets) before ssh-agent -a.

## Reproduction Steps
1. Inspect `components/keyring-secrets`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/keyring-secrets`
