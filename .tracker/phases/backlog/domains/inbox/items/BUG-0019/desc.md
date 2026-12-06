## Problem Description
Phase 1 Review Finding F12 (`components/tycho-tiler/src/slippery.rs:525-532`).

In `Layout::displace_overlaps`, when a victim tile is displaced perpendicularly (`MoveCause::Slid`), the recursive `displace_overlaps(victim_idx, active_rect, push_dir, ...)` passes the original `push_dir` rather than the direction the victim actually slid. When a blocked tile slides sideways into a shorter neighbor with room in the original resize direction, the neighbor is pushed along original `push_dir` instead of the slide direction. All safety invariants and T1-T12 hold.

Fix sketch: Pass the candidate's actual slide direction into the recursive `displace_overlaps(victim_idx, ...)` call while keeping `push_dir` for remaining victims of `source_idx`. Blast radius: `components/tycho-tiler/src/slippery.rs`.

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
