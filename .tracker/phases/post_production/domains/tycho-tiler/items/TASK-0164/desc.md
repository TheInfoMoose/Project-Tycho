## Problem Description
Confirmed pre-release audit finding.

- Zero directional or cycle focus primitives (`focus_direction`, `focus_next`) exist in `components/tycho-tiler/src/` (`lib.rs:12-20`).
- `components/tycho-tiler/src/sticky.rs:199-226` exposes `bond_touching` and `resize_floating_seam` but lacks an `unbond`/break-bond helper.
- `components/tycho-tiler/src/slippery.rs:517,572,626-673` includes both `Pushed` and `Slid` victims in `moved_indices` for `settle_moved`, diverging from `TILER_SPEC.md:65` (§4.2 step 3 first sentence specifying `Slid` tiles).

## Reproduction Steps
1. Inspect `components/tycho-tiler`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-tiler`
