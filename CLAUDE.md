# CLAUDE.md — Project-Tycho Rules & Architecture Invariants

## Phased Workflow (`rktb` -> `neb` -> `orrery`)

- **Workflow mode:** `**Workflow:** phased` (`STEPPED_IMPLEMENTATION_PLAN.md`).
- **Orrery step marker:** `.orrery/project.toml` uses `step_marker = "### STEP "`.
- **Tracker ownership:** `.tracker/` is owned exclusively by `neb` (`/srv/devshare/Nebulous/target/release/neb --root /srv/devshare/Project-Tycho`). Never hand-edit `.tracker/*.toml`, scope files, or task files directly.
- **Role isolation:**
  - Hydrogen handles `project-plan`, `phase-plan`, `phase-review`, and phased orchestration.
  - Neon executes one step inside `ALLOWED_FILES` and never edits `STEPPED_IMPLEMENTATION_PLAN.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `.orrery/*`, or `.phased/*` during step execution.
  - Side findings outside the active step's `ALLOWED_FILES` are filed as `pending` `neb` items rather than fixed inline.

## Non-Workspace Component Isolation (Hard Invariant)

- **Zero root `Cargo.toml` workspace:** NEVER create a `Cargo.toml` at the repository root and NEVER link components across `components/<id>/` via Cargo workspace membership or path dependencies.
- Each Rust component (`tycho-tiler`, `river-adapter`, `cosmic-adapter`, `tycho-control`, `panel-host`, `bar`, `launcher`, `osd-notifications`) owns an independent `Cargo.toml` and `Cargo.lock` inside `components/<id>/`.
- Cross-component integration occurs strictly through versioned IPC, Wayland protocols, D-Bus interfaces, or `tycho-control` slot and configuration contracts.
- **`tycho-tiler` purity boundary:** `components/tycho-tiler/Cargo.toml` MUST contain zero Wayland, Smithay, or Cosmic dependencies.

## Per-Component Rust CI Gates

Before marking any work inside a Rust component `components/<id>/` complete, run all three gates from `components/<id>/` (and include them in every Rust step's `POST_GATE` / verification contract):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Repo-level schema/audit gate:

```bash
rktb --path /srv/devshare/Project-Tycho audit --strict
```

## Gating Spikes & Unpinned Slots

- **Spike S1 (`river-adapter`):** Phase 1 compositor adapter implementation waits on Spike S1 (`river 0.3` `river-layout-v3` vs. `river 0.4` `river-window-management-v1` vs. alternatives) against `TILER_SPEC.md` (draft 2) Slippery and Sticky requirements.
- **Spike S4 (`panel-host`):** Phase 3 `panel-host` implementation (`wlr-layer-shell` + `ratatui`) waits on Spike S4 before migrating `bar`, `launcher`, and `osd-notifications`.
- **Unpinned slots:** `tui-suite` and Phase 1–2 off-the-shelf shell slots remain unpinned at the architecture level; concrete tool selections are finalized per component during Rocket Bench staging.
