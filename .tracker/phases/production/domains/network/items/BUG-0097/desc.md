## Problem Description
Two verified high-severity OpenVPN 2.6.19 bypasses in components/network/src/vpn.rs: (1) validate_openvpn_conf uses Unicode raw_line.trim() and interior .trim().to_ascii_lowercase() on <...> tags, so 'ignore-unknown-option <' + '< ca >' + 'script-security 2' + 'up ...' + '<ca>...</ca>' (or leading NBSP '\u{00A0}<ca>') passes validation while OpenVPN executes the directives as root; fix by trimming only ASCII space/tab/CR, requiring exact lowercase <tag>/</tag> with zero interior whitespace, and rejecting <...> inside opaque blocks except the matching closer. (2) BLOCKED_OPENVPN_DIRECTIVES omits arbitrary-file-writing directives 'genkey', 'memstats', and 'ifconfig-pool-persist' (verified locally: 'genkey secret <path>' immediately truncates/writes target file).

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
