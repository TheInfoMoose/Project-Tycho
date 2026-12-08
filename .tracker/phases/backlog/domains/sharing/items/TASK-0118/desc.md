## Problem Description
Phase 4A review F13 (components/sharing/src/main.rs:528-648, components/network/src/main.rs:962-1136): sharing/src/main.rs only unit-tests parse_args (run_cli exit-code-2 confirmation gate, validate-config config/sharing.toml, --dry-run JSON, and tycho-sharing-helper::execute_command are untested); network/src/main.rs leaves prepare_vpn_file_config, prepare_vpn_manual_config, read_passphrase_from_stdin, and run_polkit_helper untested.

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
