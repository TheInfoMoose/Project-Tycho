## Problem Description
Confirmed pre-release audit finding (Forensic Integrity Violation).

- `scripts/verify-release.sh:250-284` (`check_rust`) runs `cargo fmt`/`clippy`/`test` with default features only, completely skipping `tycho-compositor` `release_features = ["drm-kms", "xwayland"]` and `osd` `optional_features = ["rust-ui"]` declared in `packaging/novos-manifest.toml:41,238`.
- `scripts/verify-release.sh:99-197` (`check_manifest`) never validates `package`, `binaries[].name`, `release_features`, or duplicate `target` paths, and does not verify systemd unit `Wants=`/`WantedBy=` wiring or cross-component `/etc/tycho/slots.toml` parity. (Note: relative `--manifest` path resolution is in BUG-0161 and single-quoted TOML extractors in BUG-0162.)

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
