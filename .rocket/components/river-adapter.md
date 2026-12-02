# River Layout Adapter (`river-adapter`)

## Scope
Provisional Phase 1 compositor adapter connecting `river` to `tycho-tiler` across `amd64` and `arm64`, gated on **Spike S1** (`river-layout-v3` vs. `river-window-management-v1` vs. alternatives).

## Responsibilities
- Translate `river` layout and floating window events into `tycho-tiler` Slippery Tiles and Sticky Tiles (`EdgeBond`) operations.
- Handle adaptive multi-aspect HiDPI pixel rounding consistently so adjacent tiles share edges.
- Manage workspace overflow and keybind dispatch (`Meta+W/A/S/D` + Arrows for edge resize, move, `edge_jump`, and Sticky modifier-snap).

## Connections
- **Depends on:** `tycho-tiler`
- **Feeds:** `session-entry`
