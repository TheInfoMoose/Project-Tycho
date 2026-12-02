## Problem Description
Implement Tycho Tiler (`tycho-tiler`) component: standalone pure-Rust 12x6 grid layout engine (`place`, edge-aware `resize`, `move`, `edge_jump`, `snap`, startup profile) with zero Wayland/Smithay/Cosmic dependencies.

Features:
- `tycho_tiler_f1`: 12x6 integer lattice, `place`, `move`, `edge_jump`, and Meta+WASD+Arrow edge-aware resize
- `tycho_tiler_f2`: Modifier-activated floating snap, startup profile resolver, and property tests

Spec: `TILER_SPEC.md`
Rocket Factory component: `.rocket/components/tycho-tiler.toml` (phase-1)

## Reproduction Steps
1. Inspect `components/tycho-tiler`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-tiler`
