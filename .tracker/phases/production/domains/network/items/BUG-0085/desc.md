## Problem Description
Phase 4A review F1 (components/network/src/vpn.rs:453-524): validate_openvpn_conf can be bypassed via config /tmp/evil.ovpn, quoted/escaped directive names ("script-security", "up", 'plugin'), and omitted privileged directives (tls-crypt-v2-verify, management, log, log-append, writepid, status, setenv, setenv-safe, cd, chroot, tmp-dir). Also skips <connection> blocks unconditionally, rejecting valid configs that declare remote inside <connection>. Fix: unquote/reject quoted directive tokens, expand blocklist, allow/validate <connection> blocks, and restrict inline blocks to known safe PEM/key tags.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
