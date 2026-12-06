# CLAUDE.md — Project-Tycho Rules & Architecture Invariants

## Phased Workflow (`rktb` -> `neb` -> `orrery`)

- **Workflow mode:** `**Workflow:** phased` (`STEPPED_IMPLEMENTATION_PLAN.md`).
- **Orrery step marker:** `.orrery/project.toml` uses `step_marker = "### STEP "`.
- **Tracker ownership:** `.tracker/` is owned exclusively by `neb` (`/srv/devshare/Nebulous/target/release/neb --root /srv/devshare/Project-Tycho`). Never hand-edit `.tracker/*.toml`, scope files, or task files directly.
- **Role isolation:**
  - `Neon High` (`gemini-4-neon-high`, baseline; `Carbon` only for complex/high-assurance phases or escalations) handles `project-plan`, `phase-plan`, blind `phase-review`, and `phase-issue`.
  - `Neon Medium` (`neon-coder`, escalating via `--high` on `/boost` or Strike-1) executes one step inside `ALLOWED_FILES` and never edits `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `.orrery/*`, or `.phased/*` during step execution.
  - `Hydrogen` (`hydrogen-orchestrator`) is restricted strictly to mechanical intra-phase step dispatch and diff-checklist validation inside `orrery`.
  - Side findings outside the active step's `ALLOWED_FILES` are filed as `pending` `neb` items rather than fixed inline.

## Non-Workspace Component Isolation (Hard Invariant)

- **Zero root `Cargo.toml` workspace:** NEVER create a `Cargo.toml` at the repository root and NEVER link components across `components/<id>/` via Cargo workspace membership or path dependencies.
- Each Rust component (`tycho-tiler`, `tycho-compositor`, `tycho-control`, and any custom Rust/GTK 4 shell components such as `bar`, `launcher`, `notifications`, `osd`) owns an independent `Cargo.toml` and `Cargo.lock` inside `components/<id>/`.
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

## Architecture Authority & Unpinned Slots

- **Active DE Architecture:** `docs/DE_ARCHITECTURE.md` is the canonical component, protocol, and dependency specification (`tycho-compositor` on `smithay`, instant snaps with zero animations, decoupled `greetd`+`ReGreet`, `PipeWire`+`WirePlumber`, GTK 4 first shell chrome with Phase 5 pure-Rust UI evaluation).
- **Retired paths:** `river-adapter`, `cosmic-adapter`, `panel-host`, standalone `system-tray` (folded into `bar`), Spike S1 (`TASK-0026`), and Spike S4 (`TASK-0027`) are retired.
- **Unpinned optional slots:** Optional `tui-suite` companion tools and pluggable off-the-shelf slots remain unpinned at the architecture level and are configured via `tycho-control` slot contracts.
