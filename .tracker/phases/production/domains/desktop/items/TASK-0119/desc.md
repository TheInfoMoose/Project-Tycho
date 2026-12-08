## Problem Description
Imported from roadmap step `STEP 4F`: Harden validate_openvpn_conf (reject quoted/escaped directive tokens, block config/file-write/management/chroot/env directives, validate <connection> blocks & restrict opaque inline tags) and add IPv6 [addr]:port endpoint validation in render_wireguard_manual_config (BUG-0085, BUG-0089)
- Step ID: `STEP 4F`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/network/src/{vpn`
  - `lib}.rs`
  - `components/network/README.md`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
