## Problem Description
Confirmed pre-release audit finding.

`components/session-entry/nebulous.component.toml:4-10` declares `component_type = "custom"`, `"compiling tycho-control config"`, and `tech_stack = ["shell", "systemd", "dbus"]`, despite `components/session-entry/` being a Rust crate (`Cargo.toml`) that never invokes `tycho-control`.

## Reproduction Steps
1. Inspect `components/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/session-entry`
