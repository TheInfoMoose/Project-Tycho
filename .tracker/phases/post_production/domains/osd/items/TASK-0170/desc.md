## Problem Description
Confirmed pre-release audit finding.

- No `systemd/tycho-osd.service` (`WantedBy=tycho-session.target`) exists in `components/osd/` or `packaging/novos-manifest.toml`.
- Zero runtime wiring feeds volume, brightness, media, or power-profile events from `power-session --key`, PipeWire, or backlight into `tycho-osd.sock` (only `CapsLock` works live).
- `components/osd/src/lib.rs:153,164-173` ignores `num_lock` in compositor modifier telemetry.

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
