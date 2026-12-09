## Problem Description
Confirmed pre-release audit finding.

- `components/tycho-tiler/src/grid.rs:253-310` `ZonePreset::rects()` hardcodes 12-column coordinates (`x1` up to `12`) with no `6x6` `AspectProfile::Standard16x9` layout (`cols() == 6` at `grid.rs:195`).
- Causes `Layout::from_tiles` (`components/tycho-tiler/src/slippery.rs:686-690`) and `tycho-compositor` `apply_zone_preset` (`layout_bridge.rs:628-649`) to fail with `LayoutError::InvalidRect` on 16:9 displays whenever >= 2 tiled windows exist. (Pairs with BUG-0018 in `tycho-compositor`.)

## Reproduction Steps
1. Inspect `components/tycho-tiler`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-tiler`
