## Problem Description
Confirmed pre-release audit findings.

- `components/sharing/src/bin/tycho-sharing-helper.rs:99-103` + `firewall.rs:327-333` writes `/etc/samba/tycho-shares.conf` without adding an `include` directive to `/etc/samba/smb.conf` or reloading `smbd.service`.
- Zero `wayvnc.service` unit exists anywhere in the repo (despite `lib.rs:169` / `main.rs:346` referencing it), and `main.rs:534-542` (`vnc launch-cmd`) only prints JSON argv without running or supervising `wayvnc`. (Note: hardcoded `wayvnc.service` / `resolvectl` error is in BUG-0093, unused `DeleteAllow` in BUG-0095.)

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
