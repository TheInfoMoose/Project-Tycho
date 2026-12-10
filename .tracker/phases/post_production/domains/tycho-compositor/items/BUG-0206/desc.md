## Problem Description
In components/tycho-compositor/src/state.rs:1002-1145,1808-1858 and layout_bridge.rs:221-226,403-413, when managed_outputs[0] has a non-zero logical origin (e.g. DP-1 at (0,0) disabled/unplugged leaving HDMI-A-1 at (2560,0) as primary), WorkspaceSet::full_output_rect() still returns x: 0, y: 0 so fullscreen windows map off-screen at (0,0), and set_output_dimensions() clamps usable_x/usable_y into 0..clamped_w discarding non-zero origin. Track output_x/output_y on WorkspaceSet and preserve it in full_output_rect and set_output_dimensions.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
