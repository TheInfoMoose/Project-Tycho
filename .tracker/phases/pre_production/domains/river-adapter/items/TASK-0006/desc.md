## Problem Description
Implement River Layout Adapter (`river-adapter`) component: Phase 1 Wayland compositor adapter implementing the River layout generator protocol on top of `tycho-tiler` for daily-driver use and portability testing.

Features:
- `river_adapter_f1`: River layout protocol client translating `tycho-tiler` rects and integer pixel rounding
- `river_adapter_f2`: Keybind bridge for Meta+WASD+Arrow resize, move, `edge_jump`, and modifier-snap

Rocket Factory component: `.rocket/components/river-adapter.toml` (phase-1)

## Reproduction Steps
1. Inspect `components/river-adapter`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/river-adapter`
