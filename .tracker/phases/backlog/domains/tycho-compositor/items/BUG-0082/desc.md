## Problem Description
components/tycho-compositor/src/drm_backend.rs:1001-1015,1041-1057,1173-1188,1198-1205 — Retain output_profiles on DrmRuntime, match strictly by connector name (defaulting unlisted connectors to Off/false instead of .first()), re-apply matching profile on connector switch in reconfigure_scanout, and clear active VRR/tearing telemetry on all-output disconnect.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
