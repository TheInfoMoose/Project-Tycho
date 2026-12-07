## Problem Description
Phase 3B review F1 (components/keyring-secrets/bin/tycho-keyring-init:250-252, tycho-keyring-verify.sh:271-276): invokes foreground D-Bus daemon oo7-daemon synchronously inside Type=oneshot tycho-keyring.service, hanging indefinitely before ssh-agent and env propagation, and silently exits 0 when oo7-daemon is absent. Replace with non-blocking D-Bus/user-unit activation or missing-binary error and add foreground-blocking mock test.

## Reproduction Steps
1. Inspect `components/keyring-secrets`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/keyring-secrets`
