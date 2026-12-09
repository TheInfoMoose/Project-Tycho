# Tycho Tiler (`tycho-tiler`)

## Scope
Standalone pure-Rust adaptive grid layout engine (`components/tycho-tiler`, D3) implementing `TILER_SPEC.md` with instant snaps and zero move animations:
- **Slippery Tiles:** Tiled workspace mode with adaptive multi-aspect integer lattices (`32:9` `12x6` + Cockpit/Triple/Dual presets, `21:9`, `16:9`/`16:10` HiDPI), `place`, `move`, `edge_jump`, and `Meta+W/A/S/D` + Arrow edge-aware resize.
- **Sticky Tiles:** Modifier-activated floating snap, optional `EdgeBond`/`group` coupled seam resize, and startup profile resolution.
- **Isolation:** Strictly zero Wayland, Smithay, or Cosmic dependencies; deterministic, atomic operations returning `Vec<Move>` or `Blocked` / `NoFit`.

## Connections
- **Contained by:** `desktop`
- **Consumed by:** `tycho-compositor` (`layout-engine`, direct in-process Rust library crate)
