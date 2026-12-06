## Problem Description
Phase 2 review Finding 5 (origin: plan+coder). In capture.rs:155-167,267-270,350-361,454,885-952: (1) start_capture_frame emits linux_dmabuf even when state.dmabuf_global.is_none() (headless software mode); (2) validate_capture_buffer checks only dimensions and never validates dmabuf.format().code (missing Error::InvalidBuffer); (3) DmabufHandler::dmabuf_imported accepts any non-zero size without checking advertised formats; (4) Glow SHM readback ignores TextureMapping::flipped() and always sends Flags::empty().

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
