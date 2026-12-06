# Repo Rules — Project-Tycho

Project-Tycho is the umbrella repository for a lean, modular, keyboard- and mouse-driven Wayland desktop environment built around a custom `smithay` compositor (`tycho-compositor`), pure-Rust adaptive grid tiler (`tycho-tiler`, instant snaps, zero animations), GTK 4 first shell chrome, and `tycho-control` slot contracts (`docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`).

## Hard Invariants

1. **Zero root `Cargo.toml` workspace:** Every Rust component lives as a standalone package under `components/<id>/` with its own `Cargo.toml` and `Cargo.lock`. Never create a root `Cargo.toml`. `tycho-compositor` is explicitly permitted to depend directly on pure-Rust `tycho-tiler` (`path = "../tycho-tiler"`); all other separate desktop components interact strictly over Wayland protocols, D-Bus, versioned IPC, or `tycho-control` slot contracts.
2. **`tycho-tiler` isolation:** `components/tycho-tiler/Cargo.toml` MUST have zero Wayland, Smithay, or Cosmic dependencies.
3. **Per-component Rust CI gates:** Whenever a step touches a Rust component `components/<id>/`, run from inside `components/<id>/`:
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
4. **Repo-level audit gate:** `rktb --path . audit --strict` must exit `0`.
5. **Tracker ownership:** `.tracker/` is managed exclusively by `neb` (`neb --root .`). Never hand-edit `.tracker/*.toml`, scope files, or task files.
6. **Forbidden paths during Neon step execution:** Never modify `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*` during step implementation. File out-of-scope discoveries as `pending` `neb` items.
