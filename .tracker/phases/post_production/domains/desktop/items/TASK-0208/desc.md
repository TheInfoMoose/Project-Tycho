## Problem Description
Imported from roadmap step `STEP 5AV`: Update power-session core: default tycho-lock, requires_confirmation/confirm_destructive_actions, /etc/tycho/power-session.toml auto-load, send_osd_envelope + default_osd_socket_path, and privileged tycho-power-profile-helper + Polkit policy with PermissionDenied fallback (BUG-0179, BUG-0180)
- Step ID: `STEP 5AV`
- Command: `/goal`
- Roadmap order: 6
- Target files:
  - `components/power-session/{Cargo.toml`
  - `Cargo.lock`
  - `src/lib.rs`
  - `src/actions.rs`
  - `src/bin/tycho-power-profile-helper.rs`
  - `polkit/org.tycho.power-profile.policy`
  - `config/power-session.toml}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
