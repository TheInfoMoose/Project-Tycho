# Project-Tycho

Project-Tycho is a lightweight, keyboard- and mouse-driven TUI desktop umbrella layered over a swappable Wayland compositor (`TILER_SPEC.md` draft 2, `TUI_DESKTOP_SUMMARY.md`). Graphical applications and games launch normally alongside TUI workflows, and `NovOS` consumes Project-Tycho releases declaratively without embedding desktop crates.

## Topology & Component Isolation

- **Zero root `Cargo.toml` workspace:** Components live independently under `components/<id>/` with standalone `Cargo.toml` and `Cargo.lock` files where Rust is used. There are no cross-component Rust workspace or path dependencies.
- **Versioned contracts only:** Components interact exclusively over IPC, Wayland protocols, D-Bus, or declarative `tycho-control` slot and configuration contracts.

## Core Architecture

- **`tycho-tiler` (`components/tycho-tiler`):** Standalone pure-Rust adaptive grid layout engine implementing **Slippery Tiles** (tiled workspace mode across `32:9` `12x6` with Cockpit/Triple/Dual presets, `21:9`, and `16:9`/`16:10` HiDPI profiles) and **Sticky Tiles** (floating modifier-snap and optional `EdgeBond` coupled seam resize). Strictly zero Wayland, Smithay, or Cosmic dependencies.
- **Compositor adapters:**
  - `river-adapter` (`components/river-adapter`): Provisional Phase 1 default compositor adapter, gated on **Spike S1** (`river-layout-v3` vs. `river-window-management-v1` vs. alternatives).
  - `cosmic-adapter` (`components/cosmic-adapter`): Optional secondary compositor adapter (off the Phase 1–2 critical path).
- **`tycho-control` (`components/tycho-control`):** Standalone declarative slot registry (`bar`, `launcher`, `notifications`, `terminal`, `wallpaper`, `greeter`, `tui-suite`), zero-dotfile `ratatui` Control Deck settings TUI, and config compiler preserving `user.d/` overrides across Phase 1–2 off-the-shelf slots and Phase 3 Tycho replacements.
- **`tui-suite` & Phase 1–2 shell slots:** Unpinned slot roles and declarative config/popover contracts; concrete default tools are selected per component during Rocket Bench staging.
- **`panel-host` (`components/panel-host`):** Phase 3 `wlr-layer-shell` TUI surface host, gated on **Spike S4**, enabling `bar`, `launcher`, and `osd-notifications` to swap cleanly from Phase 1–2 off-the-shelf slots to thin `ratatui` apps via `tycho-control`.

## Planning & Development Workflow

Project-Tycho uses the **Rocket Bench (`rktb`) -> Nebulous (`neb`) -> Orrery (`orrery`)** phased workflow (`**Workflow:** phased`, `STEPPED_IMPLEMENTATION_PLAN.md` with `### STEP ` markers).

### Verification Gates

- Architecture & component audit:
  ```bash
  rktb --path /srv/devshare/Project-Tycho audit --strict
  ```
- Per-component Rust CI (run inside each modified Rust component `components/<id>/`):
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```
