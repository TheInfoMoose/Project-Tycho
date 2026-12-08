## Problem Description
Phase 4A review F6 (components/network/src/vpn.rs:152-168,175): validate_wireguard_field rejects '[' and ']' across all fields including endpoint, blocking all IPv6 WireGuard endpoints such as [2001:db8::1]:51820. Fix: add dedicated validate_wireguard_endpoint supporting [ipv6]:port and host:port while blocking control chars/newlines.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
