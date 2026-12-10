## Problem Description
Imported from roadmap step `STEP 5AC`: Auto-load /etc/tycho/outputs.toml (resolve_effective_output_profiles) and upgrade drm_backend + main to multi-output CRTC/connector scanout honoring arrange_outputs(), strict per-connector hotplug matching, and disconnect telemetry clear (TASK-0166, BUG-0082)
- Step ID: `STEP 5AC`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `components/tycho-compositor/src/lib.rs`
  - `components/tycho-compositor/src/output_config.rs`
  - `components/tycho-compositor/src/drm_backend.rs`
  - `components/tycho-compositor/src/main.rs`

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
