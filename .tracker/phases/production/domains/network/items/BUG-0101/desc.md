## Problem Description
Phase 4B review Card 1 (components/network/src/vpn.rs:617-627): raw_line.trim_matches([' ', '\t', '\r']) does not strip VT (0x0b) or FF (0x0c), so <ca>\n\x0b</ca>\nscript-security 2\nup /bin/id\n</ca> bypasses validate_openvpn_conf while OpenVPN C isspace() closes <ca>.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
