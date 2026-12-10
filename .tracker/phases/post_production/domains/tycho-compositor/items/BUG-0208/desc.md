## Problem Description
In components/tycho-compositor/src/session.rs:74-100 and state.rs:2973-2990, SessionLockHandler::new_surface() calls sync_surface_fractional_scale() BEFORE inserting the LockSurface into self.lock_surfaces, causing scale_for_surface() to miss and return primary output scale instead of the secondary output scale. Lines 74-94 also compute secondary lock-surface size from unrotated mode.size / scale rather than output_logical_rect(&output_name), ignoring 90/270-degree transforms.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
