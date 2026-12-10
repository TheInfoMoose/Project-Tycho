## Problem Description
In components/tycho-compositor/src/drm_backend.rs:1229-1250,2365 and state.rs:306-307,353-354,1215-1275,3296-3310: (a) select_connected_drm_outputs() hardcodes vrr_supported: false on disabled_heads, rejecting one-shot re-enable + set_adaptive_sync(Enabled); (b) drm_backend.rs:2365 (vrr_enabled()) and state.rs:353-354 (vrr_mode != Off) disagree on adaptive_sync_enabled for VrrMode::FullscreenOnly when no fullscreen window is active, causing double-broadcasts; (c) poll_ipc() SetOutputVrr and legacy set_output_display_policy/update_output_hardware_caps do not call wlr_output_manager_state.update_head_vrr().

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
