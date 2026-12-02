# Desktop

## Notes
- **Umbrella architecture:** `Project-Tycho` organizes independent, non-workspace desktop components under `components/<id>/` (zero root `Cargo.toml`; strict versioned IPC, Wayland, D-Bus, and config contracts).
- **Slot model (`tycho-control`):** Unpinned Phase 1–2 off-the-shelf slots (`bar`, `launcher`, `notifications`, `terminal`, `wallpaper`, `greeter`, `tui-suite`) are configured cleanly without overwriting `user.d/` overrides and swap to Phase 3 `ratatui` / `panel-host` components once Spike S4 resolves.
- **Compositor & tiler separation:** `tycho-tiler` implements Slippery Tiles (adaptive multi-aspect lattices) and Sticky Tiles (floating snap + `EdgeBond`) with zero compositor dependencies; `river-adapter` is the provisional Phase 1 adapter (gated on Spike S1), while `cosmic-adapter` is optional.
- **OS consumption:** `NovOS` consumes Project-Tycho releases declaratively without embedding desktop crates.
