## Problem Description
Phase 4A review F2 (components/network/src/main.rs:850-866, src/vpn.rs:589-593,679-684): tycho-network-helper install creates /etc/wireguard and /etc/openvpn/client with 0o700 root:root (matching Debian defaults), so unprivileged tycho-network-ctl vpn list calling fs::read_dir fails with EACCES. Fix: add a read-only listing path via tycho-network-helper/Polkit policy or non-privileged listing contract without weakening 0o700 directory/0o600 file security.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
