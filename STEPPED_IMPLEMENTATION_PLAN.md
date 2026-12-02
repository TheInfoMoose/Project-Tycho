# Project-Tycho — Stepped Implementation Plan

## Step Execution Roadmap

**Workflow:** phased
**Base gate:** `rktb --path /srv/devshare/Project-Tycho audit --strict` (plus per-component Rust CI gates inside each modified `components/<id>/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`)
**Forbidden paths:** `TILER_SPEC.md:TUI_DESKTOP_SUMMARY.md:STEPPED_IMPLEMENTATION_PLAN.md:.orrery/*:.phased/*`
**Planning files:** `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`
**Who runs what (phased workflow):**
- **Hydrogen:** `project-plan`, `phase-plan`, `phase-review`, and phased step orchestration (`agy-hydrogen-orch` / `agy-hydrogen-val`).
- **Neon:** Implements one contract step strictly inside `ALLOWED_FILES`, never edits `STEPPED_IMPLEMENTATION_PLAN.md`, specs, `.orrery/*`, or `.phased/*`, never hand-edits `.tracker/`, and files side findings as `pending` `neb` items.

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
|---|---|---|---|---|---|

### Completed

| # | Step | Command | Scope | Target Files |
|---|---|---|---|---|
| **STEP 0A** | **COMPLETED** (2026-12-02) | — | M2 repository init, `tycho-control` scaffold, `.rocket/` alignment, `neb` & `orrery` onboarding | `.gitignore`, `README.md`, `CLAUDE.md`, `AGENTS.md`, `.rocket/`, `.orrery/` |

### Future phases

- **Phase 0 — Measure & Spike:** Baseline idle RAM/VRAM on real hardware (`TASK-0022`) and execute **Spike S1** (`TASK-0026`: `river 0.3` `river-layout-v3` vs. `river 0.4` `river-window-management-v1` vs. alternatives against `TILER_SPEC.md` draft 2 Slippery + Sticky requirements).
- **Phase 1 — Core Tiler & Validated Compositor Adapter:** Implement `tycho-tiler` (pure-Rust Slippery + Sticky engine with property/unit tests) and the Spike-S1-validated Phase 1 compositor adapter (`river-adapter` candidate) across `amd64` and `arm64`.
- **Phase 2 — Control Deck, Session Entry & Unpinned Slots:** Implement `tycho-control` (slot registry, zero-dotfile `ratatui` Control Deck, `user.d/`-preserving config compiler), `session-entry`, and unpinned off-the-shelf `tui-suite` / Phase 1–2 shell slots for declarative consumption by `NovOS`.
- **Phase 3 — Panel Host Spike & Native TUI Shell:** Execute **Spike S4** (`TASK-0027`: `wlr-layer-shell` + `ratatui` rendering vs. existing panel modes), implement `panel-host`, and swap `bar`, `launcher`, and `osd-notifications` slots via `tycho-control`.
- **Phase 4 — Optional Modules:** Compositor-agnostic VRAM/LLM governor and optional game hub outside the base desktop core.

### Open Questions

1. **Spike S1 — Compositor & Tiler Protocol (`TASK-0026`, gates Phase 1):** Verify whether `river 0.3` (`river-layout-v3`), `river 0.4` (`river-window-management-v1`), or an alternative Wayland compositor cleanly supports both Slippery Tiles (adaptive multi-aspect lattice) and Sticky Tiles (floating modifier-snap + optional `EdgeBond` coupled resize) alongside RDP, XDG portals, VRR, fractional HiDPI, and XWayland.
2. **Spike S4 — TUI Panel Host Rendering (`TASK-0027`, gates Phase 3):** Evaluate `wlr-layer-shell` + `ratatui` rendering vs. existing panel modes for hosting `bar`, `launcher`, and `osd-notifications` without accruing premature VT-core maintenance debt.
3. **Same-`app_id` Profile Matching (`TILER_SPEC.md` §8 #5):** Verify deterministic window tiebreaking by map order on Wayland for startup profile rules.
4. **Adapter Unit Pixel Rounding (`TILER_SPEC.md` §8 #6):** Confirm integer pixel rounding strategy across non-divisible widths (e.g., `5120 / 12`) so adjacent tiles share exact pixel edges.
5. **Non-32:9 Lattice Defaults (`TILER_SPEC.md` §8 #8):** Finalize exact default lattice dimensions and min/default cell spans for `21:9` and `16:9`/`16:10` HiDPI profiles during Rocket Bench staging.

---

### STEP 0A: M2 Repository & Phased Onboarding (COMPLETED)

- **Goal:** Initialize `Project-Tycho` git repository, author project-specific governance docs, scaffold `tycho-control`, align `.rocket/` and `nebulous.component.toml` manifests with `TILER_SPEC.md` (draft 2) and `TUI_DESKTOP_SUMMARY.md`, deduplicate and sync `.tracker/` via `neb` CLI, and onboard `.orrery/` with `step_marker = "### STEP "`.
- **Outcome:** Completed on 2026-12-02; `### Up Next` remains empty pending Hydrogen `phase-plan` after **Spike S1** (`TASK-0026`).
