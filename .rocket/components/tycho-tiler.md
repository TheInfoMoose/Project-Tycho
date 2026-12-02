# Tycho Tiler (`tycho-tiler`)

## Scope
Standalone pure-Rust adaptive grid layout engine crate implementing `TILER_SPEC.md` (draft 2):
- **Slippery Tiles:** Tiled workspace mode with adaptive monitor profiles (`32:9` `12x6` + Cockpit/Triple/Dual presets, `21:9`, `16:9`/`16:10` HiDPI).
- **Sticky Tiles:** Floating modifier-snap and optional `EdgeBond` / `group` coupled seam resize.

## Constraints
- No Wayland, Smithay, or Cosmic dependencies.
- Standalone `Cargo.toml` so it can be tested, swapped, or removed independently.
- Deterministic, atomic operations returning `Vec<Move>` or `Blocked` / `NoFit`.

## Connections
- **Consumed by:** `river-adapter` (provisional Phase 1), `cosmic-adapter` (optional secondary)
