## Problem Description
Imported from roadmap step `STEP 1A`: Implement tycho-tiler adaptive lattices (32:9 5120×1440 primary + 21:9/16:9 fallbacks), pixel seam rounding, place, resize, move_tile, edge_jump, and T1–T12 (FEAT-0027, TASK-0009)
- Step ID: `STEP 1A`
- Command: `/boost`
- Roadmap order: 1
- Target files:
  - `components/tycho-tiler/Cargo.toml`
  - `components/tycho-tiler/src/{lib`
  - `grid`
  - `slippery}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
