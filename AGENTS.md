# AGENTS.md — Project-Tycho Agent Guidance

Read `CLAUDE.md` before making any changes. Key invariants:

1. **Zero root `Cargo.toml` workspace:** Every Rust component under `components/<id>/` is an isolated Cargo package with its own `Cargo.toml` and `Cargo.lock`. Do not add a root `Cargo.toml` or cross-component path dependencies.
2. **`tycho-tiler` boundary:** Keep `components/tycho-tiler` free of Wayland, Smithay, and Cosmic dependencies.
3. **Per-component Rust CI gates:** Run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` inside each modified `components/<id>/` directory.
4. **Phased workflow (`rktb` -> `neb` -> `orrery`):** Follow `**Workflow:** phased` in `STEPPED_IMPLEMENTATION_PLAN.md` (`step_marker = "### STEP "`). Never hand-edit `.tracker/`; use `neb`. During Neon step execution, stay strictly inside `ALLOWED_FILES`, never modify `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`, and file out-of-scope issues as `pending` `neb` items.
