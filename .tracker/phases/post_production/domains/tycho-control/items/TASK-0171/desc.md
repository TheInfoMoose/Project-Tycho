## Problem Description
Confirmed pre-release audit findings.

- `ControlBackend::{import_vpn_file, set_sharing_service, plan_sharing_firewall}` (`components/tycho-control/src/bridge.rs:162-165,634-666`) are unused outside tests.
- Both `tui.rs` and `gui.rs` omit ~80% of settings controls: Display lacks mode/scale/position; Input lacks XKB/libinput/IME fields; Network lacks Wi-Fi/VPN/`bluetui`; Sharing lacks service toggles/shares/plan; Slots is read-only.
- GUI (`gui.rs:808-950`) has no Refresh control; `main.rs:639,828` ignores the passed `backend` parameter in `CliCommand::Gui`.
- Missing `org.tycho.Control.desktop` application entry. (Note: `confirm_check` race is in BUG-0113, degraded audio hint in BUG-0114, `spawn_blocking` Err drop in BUG-0115.)

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
