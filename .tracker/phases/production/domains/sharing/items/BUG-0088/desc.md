## Problem Description
Phase 4A review F4 (components/sharing/src/lib.rs:170, src/firewall.rs:21): On Debian openssh-server, ssh.service is the real unit and sshd.service is an Alias created only when enabled; systemctl enable --now sshd.service fails from the safe-off disabled state. Fix: whitelist/canonicalize ssh.service (mapping sshd.service alias) in firewall.rs, lib.rs, main.rs, and README.md.

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
