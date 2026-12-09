## Problem Description
Imported from roadmap step `STEP 5H`: Fix components/osd pure-Rust render_osd_pill_argb8888 value_label horizontal budget so short titles yield unused space (rendering Media "play-pause" unclipped at 240px/260px) and add pixel-column non-clipping regression tests (BUG-0148, TASK-0150)
- Step ID: `STEP 5H`
- Command: `/goal`
- Roadmap order: 3
- Target files:
  - `components/osd/src/rust_ui.rs`

## Reproduction Steps
1. Inspect `components/osd`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/osd`
