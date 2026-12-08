## Problem Description
Imported from roadmap step `STEP 4G`: Add read-only list subcommand to tycho-network-helper (sorted profile stems JSON only, hardcoded dirs) and wire tycho-network-ctl vpn list to fall back to pkexec /usr/libexec/tycho-network-helper list on PermissionDenied (EACCES) against 0o700 VPN dirs (BUG-0086)
- Step ID: `STEP 4G`
- Command: `/boost`
- Roadmap order: 2
- Target files:
  - `components/network/src/{vpn`
  - `lib`
  - `main}.rs`
  - `components/network/src/bin/tycho-network-helper.rs`
  - `components/network/README.md`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
