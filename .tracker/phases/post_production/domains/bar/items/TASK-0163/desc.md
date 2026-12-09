## Problem Description
Confirmed pre-release audit finding.

- Missing `systemd/tycho-bar.service` (`WantedBy=tycho-session.target`) in `components/bar/` and `packaging/novos-manifest.toml`.
- Missing default `/etc/tycho/bar.toml` configuration file.
- `components/bar/src/main.rs:160-169` only loads config when `--config` is explicitly passed (no default config auto-load).

## Reproduction Steps
1. Inspect `components/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/bar`
