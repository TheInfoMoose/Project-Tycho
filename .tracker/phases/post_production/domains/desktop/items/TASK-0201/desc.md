## Problem Description
Imported from roadmap step `STEP 5AP`: Wire session-entry full tycho-session.target autostart, tycho.desktop --xwayland, --outputs-config & /etc/tycho/startup.toml fallback (BUG-0168), startup workspace-map sync & SIGTERM/SIGHUP/SIGINT teardown (BUG-0169), and nebulous.component.toml/.rocket/ Rust-crate metadata fix (BUG-0170)
- Step ID: `STEP 5AP`
- Command: `/boost`
- Roadmap order: 7
- Target files:
  - `components/session-entry/{src/ipc.rs`
  - `src/lib.rs`
  - `src/main.rs`
  - `systemd/tycho-session.target`
  - `wayland-sessions/tycho.desktop`
  - `config/startup.toml`
  - `nebulous.component.toml`
  - `README.md}`
  - `.rocket/components/session-entry.toml`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
