## Problem Description
Confirmed pre-release audit findings.

- `components/network/src/backend.rs:421-422` (`self.list_links()?`) fails `snapshot()` hard if `networkctl` is absent, unlike `iwctl`/`bluetoothctl` which degrade gracefully.
- `components/network/src/bin/tycho-network-helper.rs:95,144-154` `reload-networkd` has zero callers in `tycho-network-ctl`.
- `components/network/src/main.rs:194-196` provides no interactive TUI for the `network_tui` slot. (Note: `iwctl --passphrase` argv leak & missing `--` is tracked in BUG-0092; unused `toml` dep in BUG-0096.)

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
