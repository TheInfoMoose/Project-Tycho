## Problem Description
Confirmed pre-release audit finding (with nuance).

- `components/portals-polkit/systemd/tycho-polkit-agent.service:7-10` sets `Restart=on-failure`, `RestartSec=2` while `bin/tycho-polkit-agent:106-110` exits `1` when none of the 4 Polkit agents is installed (nuance: systemd's default `StartLimitBurst=5`/`10s` halts retries into `failed` state rather than looping forever).
- Paired with missing Polkit agent package (`lxqt-policykit`/`mate-polkit`) in `packaging/novos-manifest.toml`.

## Reproduction Steps
1. Inspect `components/portals-polkit`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/portals-polkit`
