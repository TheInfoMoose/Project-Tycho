## Problem Description
Confirmed pre-release audit finding.

- `components/tycho-compositor/src/shell.rs:187` (`cursor_image`) is an empty `{}` stub.
- `components/tycho-compositor/src/capture.rs:894-904` passes `&[]` custom elements (and lock render at `:870-885` draws only `lock_surface`).
- `components/tycho-compositor/src/drm_backend.rs` implements neither a hardware cursor plane nor software cursor rendering, leaving the mouse pointer completely invisible on DRM/KMS hardware.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
