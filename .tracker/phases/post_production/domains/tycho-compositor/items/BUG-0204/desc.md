## Problem Description
In components/tycho-compositor/src/drm_backend.rs:2191-2204,2359-2360 and wlr_output_management.rs:966-983, WlrOutputReconfigure drops Transform and passes OutputProfileConfig into apply_wlr_output_reconfigure() -> plan_drm_outputs_for_connectors() -> arrange_outputs(), recomputing unrotated logical dimensions and overwriting managed.logical_rect/workspaces (and collapsing flush neighbor positions on false overlap). Carry per-connector Transform through WlrOutputReconfigure/DrmRuntime and apply with transforms.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
