## Problem Description
fulfill_pending_screencopies_software_impl (components/tycho-compositor/src/capture.rs:839-859) only composites CursorImageStatus::Surface(_) when overlay_cursor is true, silently omitting the cursor for CursorImageStatus::Named(_) unlike the GPU/Glow path (build_cursor_elements_glow). Fix: alpha-blend the 24x24 default arrow bitmap onto SoftwareCanvas when cursor_status() is Named(_).

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
