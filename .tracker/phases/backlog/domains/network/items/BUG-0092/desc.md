## Problem Description
Phase 4A review F5 (components/network/src/backend.rs:327-335, src/main.rs:174-190): SystemdIwdBackend::connect_wifi passes passphrase in iwctl --passphrase argv (/proc/<pid>/cmdline exposure), and tycho-network-ctl parse_args rejects any positional starting with '-' with no '--' separator. Fix: support '--' in CLI and migrate connect_wifi to net.connman.iwd D-Bus.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
