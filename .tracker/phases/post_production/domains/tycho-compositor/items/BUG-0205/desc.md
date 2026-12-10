## Problem Description
In components/tycho-compositor/src/capture.rs:256-290, compute_capture_geometry() compares rotated output_logical_dimensions() against unrotated output_physical_dimensions_for() (mode.size), clamping portrait 90/270-degree captures to min(w, h). Swap (mode.size.w, mode.size.h) for 90/270/Flipped90/Flipped270 transforms and add a rotated secondary-output capture_output_region regression test.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
