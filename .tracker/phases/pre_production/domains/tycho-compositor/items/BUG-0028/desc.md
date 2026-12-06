## Problem Description
`components/tycho-compositor/src/capture.rs:36` (`CLEAR_COLOR_F32`) and `components/tycho-compositor/src/capture.rs:130` (`CaptureTarget::Dmabuf::dmabuf`) emit `dead_code` warnings when compiled with `--no-default-features` (no `winit-backend` or `drm-kms` GlowRenderer). Suggested fix: gate `CLEAR_COLOR_F32` with `#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]` and prefix or cfg-gate `dmabuf` in `CaptureTarget::Dmabuf`.
Kind: bug
Found during: STEP 2E (Neon)

## Reproduction Steps
1. `cd components/tycho-compositor && cargo clippy --workspace --all-targets --no-default-features -- -D warnings`
2. Observe: `error: constant CLEAR_COLOR_F32 is never used` and `error: field dmabuf is never read` in `src/capture.rs`.

## Fix Log & Agent Notes
