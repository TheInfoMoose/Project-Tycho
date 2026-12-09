## Problem Description
Confirmed pre-release audit findings.

- `components/sharing/src/config.rs:79-120` SSH/SFTP/FTP ports and options drive `build_firewall_plan` (`firewall.rs:161-179`) only and never generate or install `sshd` or `vsftpd`/`proftpd` configs.
- Zero `smbpasswd` management helper exists in `components/sharing/`.
- `snapshot()` spawns sequential `resolvectl`/`systemctl` subprocesses.

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
