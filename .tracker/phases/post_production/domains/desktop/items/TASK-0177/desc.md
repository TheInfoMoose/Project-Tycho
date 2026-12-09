## Problem Description
Confirmed pre-release audit finding.

- `docs/baselines/phase0-ram-vram.md:7-12,51` contains only `x86_64` non-idle `sway`/`COSMIC` captures (zero live `tycho-compositor` idle RAM/VRAM <= 150 MiB, DRM VRR/tearing, or `arm64` captures).
- `docs/baselines/phase5a-rust-ui-eval.md:7,34` contains only `x86_64` offline headless `tycho-osd` metrics.

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
