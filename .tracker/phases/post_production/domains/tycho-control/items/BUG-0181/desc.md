## Problem Description
Confirmed pre-release audit findings.

- `components/tycho-control/src/tui.rs:390` and `gui.rs:748` unconditionally pass `config_dir.join("sharing.toml")` (`~/.config/tycho/sharing.toml`) with no `/etc/tycho/sharing.toml` fallback, breaking firewall apply out-of-the-box.
- `components/tycho-control/src/slots.rs:148-153` binds `network_tui` to `tycho-network-ctl` with empty args, which exits immediately with `"missing command"` (`components/network/src/main.rs:194-196`).

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
