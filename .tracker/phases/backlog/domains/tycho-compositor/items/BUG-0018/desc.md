## Problem Description
Phase 1 Review Finding F10 (`components/tycho-compositor/src/layout_bridge.rs:489-585`).

Two `WorkspaceSet` edge cases:
1. `resize_active`, `move_active`, and `edge_jump_active` do not check if the focused window is `WindowMode::Fullscreen { restore: SavedMode::Tiled }`; because fullscreen tiled windows remain in `ws.layout`, these actions silently mutate and displace hidden background tiles.
2. `apply_zone_preset` uses 12-column `ZonePreset::rects()` unconditionally (returning `InvalidRect` on 6-column `Standard16x9` outputs whenever >= 2 tiled windows exist) and overwrites overflow tiles' mode to `Floating` even if fullscreen.

Fix sketch: Reject tiled ops when focused window is fullscreen; scale or guard `ZonePreset` on `Standard16x9` and preserve fullscreen state on overflow. Blast radius: `layout_bridge.rs`, optionally `grid.rs`.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
