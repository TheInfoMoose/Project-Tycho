## Problem Description
Imported from roadmap step `STEP 2F`: Fix --no-default-features dead_code in capture.rs, gate screencopy linux_dmabuf + validate DMA-BUF fourcc/imports + honor TextureMapping::flipped(), and fix software subsurface back-to-front order, view.offset location & xdg_popup compositing (BUG-0028, BUG-0032, BUG-0035)
- Step ID: `STEP 2F`
- Command: `/boost`
- Roadmap order: 1
- Target files:
  - `components/tycho-compositor/src/{capture`
  - `state}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
