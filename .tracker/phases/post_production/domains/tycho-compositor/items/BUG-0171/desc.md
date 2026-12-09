## Problem Description
Confirmed pre-release audit finding.

- `components/tycho-compositor/src/drm_backend.rs:1460-1523` drops `InputEvent::PointerAxis` (and `DeviceAdded`) in `_ => {}` (`:1522`).
- `components/tycho-compositor/src/main.rs:405-448` drops both `InputEvent::PointerAxis` and relative `PointerMotion` in `_ => {}` (`:447`).
- Only `virtual_input.rs:346-400` handles virtual-pointer axis events; physical mouse wheel and touchpad scrolling are completely broken on both DRM/KMS and winit.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
