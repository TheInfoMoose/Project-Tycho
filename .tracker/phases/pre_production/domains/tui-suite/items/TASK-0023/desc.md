## Problem Description
Research task for Integrated TUI Suite (`tui-suite`): investigate side-by-side compatibility of `impala` (which requires `iwd`) with existing `NetworkManager`/`wpa_supplicant` setups (versus switching NM to the `iwd` backend or using `nmtui`), and verify PipeWire/WirePlumber user service expectations for `wiremix`/`ncpamixer`.

Rocket Factory component: `.rocket/components/tui-suite.toml` (phase-2)

## Reproduction Steps
1. Inspect `components/tui-suite`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tui-suite`
