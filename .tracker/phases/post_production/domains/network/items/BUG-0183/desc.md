## Problem Description
Confirmed pre-release audit finding.

Full verified call chain:
`tycho-control` startup (`tui.rs:758`/`gui.rs:929`) -> `bridge.rs:371-373,532` runs `tycho-network-ctl vpn list` -> `components/network/src/main.rs:493-501,913-918` calls `list_vpn_profiles_in_dir` (`vpn.rs:836-841`) on `/etc/wireguard` (created `0o700` at `vpn.rs:742`) -> `PermissionDenied` triggers `pkexec /usr/libexec/tycho-network-helper list` (`main.rs:441-445,498-500`) -> `org.tycho.network.policy:15` requires `auth_admin_keep`, prompting for a root password simply by opening `tycho-control`.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
