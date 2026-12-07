## Problem Description
state.rs:351-358, main.rs:437-449, drm_backend.rs:1420-1457: when the active locker disconnects without unlock_and_destroy, nothing detects !surface.alive() to evict the dead LockSurface and call request_redraw(), leaving the crashed locker frame frozen on demand-driven winit/drm backends.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
