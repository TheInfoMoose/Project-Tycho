## Problem Description
Phase 1 Review Finding F8 (`components/tycho-tiler/src/sticky.rs:309-338`).

`resize_floating_seam` only adjusts direct opposing-seam neighbors of `id` (1-hop `shares_opposing_seam`) rather than the transitive connected component of same-`GroupId` windows sharing the seam line. In a 3-window bonded T-junction (`W1 (0,0,500,500)`, `W2 (500,0,500,250)`, `W3 (500,250,500,250)`), resizing `W2`'s `Edge::Left` by `+100` moves `W2` and `W1` while leaving `W3` behind, creating a 100x250 px overlap between `W1` and `W3` (or a 100 px gap for `-100`).

Fix sketch: Compute the transitive connected component of same-`GroupId` windows touching the target seam coordinate (both opposing and same-side collinear edges) and apply `delta_px` atomically to every edge in that component. Blast radius: `components/tycho-tiler/src/sticky.rs`.

## Reproduction Steps
1. Inspect `components/tycho-tiler`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-tiler`
