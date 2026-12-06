# Project-Tycho — Stepped Implementation Plan

## Step Execution Roadmap

**Workflow:** phased
**Base gate:** `rktb --path /srv/devshare/Project-Tycho audit --strict` (plus per-component Rust CI gates inside each modified `components/<id>/`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`)
**Forbidden paths:** `docs/DE_ARCHITECTURE.md:TILER_SPEC.md:TUI_DESKTOP_SUMMARY.md:STEPPED_IMPLEMENTATION_PLAN.md:.orrery/*:.phased/*`
**Planning files:** `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`
**Who runs what (phased workflow):**
- **Neon High (`gemini-4-neon-high`, baseline; `Carbon` only for complex/high-assurance phases or escalations):** `project-plan`, `phase-plan`, blind `phase-review`, and `phase-issue`.
- **Neon Medium (`gemini-4-neon-medium`, escalating via `--high` on `/boost` or Strike-1):** `neon-coder` implements one contract step strictly inside `ALLOWED_FILES`, never edits `STEPPED_IMPLEMENTATION_PLAN.md`, specs, `.orrery/*`, or `.phased/*`, never hand-edits `.tracker/`, and files side findings as `pending` `neb` items.
- **Hydrogen:** Mechanical intra-phase step dispatch and diff-checklist validation strictly inside `orrery` (`hydrogen-orchestrator`).

### Decisions

- **D1:** Pivot fully to a custom Rust `smithay` compositor (`tycho-compositor`, Anvil-derived); retire `river-adapter`, `cosmic-adapter`, and Spike S1 (`TASK-0026`).
- **D2:** Pivot shell chrome (`bar`, `launcher`, `notifications`, `osd`) to GTK 4 first (evaluating pure-Rust UI `iced`/`egui`/`xilem` in Phase 5); retire `panel-host` and Spike S4 (`TASK-0027`), retaining `tycho-control` and optional `tui-suite`.
- **D3:** Keep `tycho-tiler` (Slippery + Sticky modes, zero Wayland/Smithay deps) as the layout engine consumed by `tycho-compositor`, dropping animations in favor of instant snaps.
- **D4:** Standardize modular components: add `tycho-compositor`, `greeter` (`greetd`+`ReGreet`), and `audio-media` (`PipeWire`+`WirePlumber`); split `osd` from `notifications`; fold D-Bus SNI tray into `bar`; retain paired plumbing (`portals-polkit`, `lock-idle`, `display-wallpaper`, `keyring-secrets`, `clipboard`, `desktop-compat`, `input-config`, `screenshot-capture`, `removable-media`, `session-entry`, `power-session`).
- **D5:** Build remote-session hooks (frame/DMA-BUF capture + unified virtual input/seat) into `tycho-compositor` early; target `amd64` + `arm64` for declarative consumption by `NovOS`.
- **D6:** Import and adapt existing Rust `sway-tools` (`~/.local/src/sway-tools`) from GTK 3 (`gtk` 0.18 + `gtk-layer-shell`) to GTK 4 (`gtk4` + `gtk4-layer-shell`) across isolated Tycho packages: `sway-apps-menu` (categorized App Menu + `--spotlight` App Launcher) → `components/launcher`, `sway-power-menu` → `components/power-session`, and `sway-settings` → optional GTK 4 frontend for `components/tycho-control` (dropping `sway-autotiling`).

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
|---|---|---|---|---|---|

### Completed

| # | Step | Command | Scope | Target Files |
|---|---|---|---|---|
| **STEP 0A** | **COMPLETED** (2026-12-02) | — | M2 repository init, `tycho-control` scaffold, `.rocket/` alignment, `neb` & `orrery` onboarding | `.gitignore`, `README.md`, `CLAUDE.md`, `AGENTS.md`, `.rocket/`, `.orrery/` |

### Future phases

- **Phase 0 — Architecture Alignment, `.rocket/`/`neb` Sync & Baseline Measurement (`Neon High` / `Neon Medium`):**
  - **Goal:** Reconcile `.rocket/` component manifests, `components/<id>/nebulous.component.toml`, and `.tracker/` tasks with `docs/DE_ARCHITECTURE.md` (D1–D5), and record real-hardware idle RAM/VRAM baselines (`TASK-0022`).
  - **Done looks like:** `rktb --path /srv/devshare/Project-Tycho audit --strict` passes with the 21 active functional components (`tycho-compositor`, `greeter`, `audio-media`, split `notifications`/`osd`, SNI in `bar`; retired `river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`), obsolete `neb` items superseded/closed, and Phase 0 baseline recorded.
  - **Step titles:**
    1. Reconcile `.rocket/project.toml`, `.rocket/components/*.toml`, and `components/*/nebulous.component.toml` for D1–D5 component topology
    2. Sync `.rocket/` changes to `.tracker/` via `rktb`/`neb` and retire Spike S1/S4 and obsolete adapter/panel-host tasks
    3. Scaffold `components/tycho-compositor`, `components/greeter`, `components/audio-media`, `components/notifications`, and `components/osd` manifests & READMEs
    4. Record Phase 0 baseline RAM/VRAM measurements (`TASK-0022`, `[USER]`-assisted hardware capture)

- **Phase 1 — `tycho-tiler` Pure-Rust Engine & Minimal `tycho-compositor` Core (`Carbon` candidate for Smithay DRM/KMS/input steps; `Neon` for `tycho-tiler`):**
  - **Goal:** Deliver the deterministic pure-Rust `tycho-tiler` layout engine (instant snaps, zero animations) and a bootable/testable minimal `smithay` compositor core supporting `xdg-shell`, `wlr-layer-shell`, `libinput`, DRM/KMS + nested `winit` dev backend, and compositor IPC.
  - **Done looks like:** `tycho-tiler` passes all T1–T12 and property tests with zero Wayland/Smithay deps; `tycho-compositor` launches Wayland clients and layer-shell surfaces in nested/DRM sessions, applies instant-snap Slippery/Sticky layouts via `tycho-tiler`, and exposes versioned Unix-socket state/command IPC.
  - **Step titles:**
    1. Implement `tycho-tiler` core data model, adaptive lattice profiles, `place`, `resize`, `move`, and `edge_jump` (Slippery Tiles)
    2. Implement `tycho-tiler` Sticky Tiles (`snap`, optional `EdgeBond` coupled resize), startup profile resolver, and property tests
    3. Define versioned `tycho-tiler` ↔ `tycho-compositor` layout contract (IPC/crate boundary) and compositor IPC schema
    4. Bootstrap `tycho-compositor` (`smithay`) with nested `winit`/headless backend, `xdg-shell`, subsurfaces, damage tracking, and clipboard/data device
    5. Add DRM/KMS + GBM/EGL + `libseat` + `libinput` backend, multi-output/DPI configuration, and frame pacing (zero animations)
    6. Add `zwlr_layer_shell_v1` (background/bottom/top/overlay + exclusive zones) and wire `tycho-tiler` instant-snap layout & keybinds

- **Phase 2 — Compositor Extensions, Virtual Input, Capture Hooks & XWayland (`Carbon` candidate):**
  - **Goal:** Complete the compositor protocol surface required by desktop plumbing, legacy X11 apps, and external remote-session tools without adding media codecs or shell chrome to the compositor.
  - **Done looks like:** External clients can inject keyboard/pointer/touch through the unified seat path, capture frames/DMA-BUFs, lock the session, track idle state, persist clipboards, and run XWayland apps cleanly.
  - **Step titles:**
    1. Implement unified virtual input/seat protocols (`zwp_virtual_keyboard_v1`, virtual pointer, virtual touch) routed through the single compositor input path
    2. Implement frame/buffer capture hooks (`zwlr_screencopy_manager_v1` / `ext-image-copy-capture-v1` + `linux-dmabuf-v1`)
    3. Implement `ext-session-lock-v1`, `ext-idle-notify-v1`, and `wlr-data-control-v1` / `ext-data-control-v1`
    4. Add optional `XWayland` rootless bridge (GLAMOR + DPI scaling) and Caps Lock / modifier state events over compositor IPC

- **Phase 3 — Greeter, Session Lifecycle & Core Desktop Plumbing (`Neon Medium` / `Neon High`):**
  - **Goal:** Wire the decoupled login greeter, session startup/power management, PipeWire/WirePlumber audio-media stack, portals/polkit, security, and Wayland plumbing components around `tycho-compositor`.
  - **Done looks like:** A complete end-to-end login → desktop session → lock/logout/suspend lifecycle works cleanly on `amd64` and `arm64` with working audio, keyring unlock, portals, Polkit prompts, wallpaper, clipboard persistence, screenshots, input profiles, and removable media automount.
  - **Step titles:**
    1. Configure `greeter` (`greetd` + `ReGreet`) decoupled pre-login session and PAM handoff to `keyring-secrets`
    2. Implement `session-entry` (Wayland session entry, systemd/D-Bus env propagation, startup profile launcher) and `power-session` (port `sway-power-menu` GTK 3 → GTK 4 wired to `systemd-logind` + `tycho-compositor` IPC, plus hardware media keys)
    3. Integrate `audio-media` (`PipeWire` + `WirePlumber`) user services and volume/sink control contract
    4. Integrate `portals-polkit` (`xdg-desktop-portal` + `xdg-desktop-portal-gtk` + screencast capture backend + Polkit auth agent)
    5. Integrate `lock-idle` (`ext-session-lock-v1` + `ext-idle-notify-v1`), `keyring-secrets` (`org.freedesktop.secrets` + SSH agent), and `clipboard` persistence
    6. Integrate `display-wallpaper` (`wlr-layer-shell` background layer + output profiles), `input-config`, `desktop-compat` (XWayland/theming/MIME), `screenshot-capture`, and `removable-media`

- **Phase 4 — Modular Shell Chrome (GTK 4 First), `tycho-control` & `NovOS` Packaging (`Neon Medium` / `Neon High`):**
  - **Goal:** Build/integrate the modular shell widgets (GTK 4 first, slot-swappable), `tycho-control` declarative slot registry & config compiler, and optional `tui-suite` companion slots for declarative consumption by `NovOS`.
  - **Done looks like:** Panel/status bar (workspaces, clock, D-Bus SNI tray), `.desktop` launcher, D-Bus notification daemon, volume/brightness/Caps Lock OSD, and `tycho-control` (`user.d/`-preserving compiler) run as isolated processes with zero compositor coupling and clean `NovOS` package manifests on `amd64` and `arm64`.
  - **Step titles:**
    1. Implement `tycho-control` declarative slot registry, config compiler (`user.d/` overrides), and Control Deck UI (evaluating `sway-settings` GTK 3 → GTK 4 port as graphical settings frontend)
    2. Implement/integrate `bar` (GTK 4 `wlr-layer-shell` panel: workspaces via compositor IPC, clock, and D-Bus `StatusNotifierItem` system tray)
    3. Port `sway-apps-menu` (categorized App Menu + `--spotlight` App/Action/Run Launcher) from GTK 3 → GTK 4 into `components/launcher`, replacing Sway/hardcoded assumptions with `$XDG_CURRENT_DESKTOP`, `tycho-compositor` IPC, and `tycho-control` slot config
    4. Implement/integrate `notifications` (`org.freedesktop.Notifications` over D-Bus) and `osd` (volume, brightness, Caps Lock pop-ups)
    5. Wire optional `tui-suite` companion slot contracts and validate declarative `NovOS` consumption (`amd64` + `arm64`)

- **Phase 5 — Pure-Rust UI Evaluation & Optional Modules (`Neon High` / Future):**
  - **Goal:** Benchmark and evaluate pure-Rust UI toolkits (`iced`, `egui`, `xilem`) for swapping individual GTK 4 shell slots where custom rendering or single-language ergonomics justify migration, plus optional out-of-core modules (VRAM/LLM governor, game hub).
  - **Done looks like:** Documented toolkit evaluation against RAM/latency/borrow-ergonomics criteria; any adopted swap happens cleanly via `tycho-control` slot contracts without touching `tycho-compositor`.
  - **Step titles:**
    1. Evaluate `iced` / `egui` / `xilem` prototype on one shell slot (`osd` or `bar`) against GTK 4 baseline
    2. Stage optional out-of-core modules (compositor-agnostic VRAM/LLM governor, optional game hub) if within feature budget

### Open Questions

1. **`tycho-tiler` ↔ `tycho-compositor` Boundary (Phase 1):** Confirm whether `tycho-compositor` calls `tycho-tiler` over a versioned local IPC protocol (preserving strict zero-cross-component Cargo path dependency isolation per `CLAUDE.md`) or via a versioned published/vendored crate dependency (still zero root Cargo workspace).
2. **Screencast Portal Backend for `tycho-compositor` (Phase 2–3):** Confirm whether `portals-polkit` pairs `xdg-desktop-portal-gtk` with `xdg-desktop-portal-wlr` (using `zwlr_screencopy_manager_v1`) or a lightweight custom `tycho` screencast portal over `ext-image-copy-capture-v1` + `PipeWire`.
3. **Notification Daemon Selection (Phase 4):** Decide whether `notifications` integrates an existing lightweight daemon (`mako` / `swaync`) in Phase 4 or builds a custom GTK 4 `org.freedesktop.Notifications` daemon from the start.
4. **Same-`app_id` Profile Matching (`TILER_SPEC.md` §8 #5):** Verify deterministic window tiebreaking by map order inside `tycho-compositor` for startup profile rules.
5. **Adapter Unit Pixel Rounding (`TILER_SPEC.md` §8 #6):** Confirm integer pixel rounding strategy across non-divisible widths (e.g., `5120 / 12`) so adjacent tiles share exact pixel edges.
6. **Non-32:9 Lattice Defaults (`TILER_SPEC.md` §8 #8):** Finalize exact default lattice dimensions and min/default cell spans for `21:9` and `16:9`/`16:10` HiDPI profiles before Phase 1 `tycho-tiler` implementation.
7. **Uncommitted `.rocket/` / `.tracker/` Sync in Working Tree:** Existing uncommitted edits from 2026-12-02 exist in `.rocket/` and `.tracker/`; confirm in Phase 0 whether to commit them as a pre-pivot snapshot or supersede them directly during Phase 0 `.rocket/` reconciliation.
8. **Settings UI Frontend (`sway-settings` Port vs. `ratatui` Control Deck, Phase 4):** Confirm whether `tycho-control` should adopt a GTK 4 port of `sway-settings` (with zero transitions) as its primary graphical settings UI, alongside or instead of the `ratatui` Control Deck TUI.

---

### STEP 0A: M2 Repository & Phased Onboarding (COMPLETED)

- **Goal:** Initialize `Project-Tycho` git repository, author project-specific governance docs, scaffold `tycho-control`, align `.rocket/` and `nebulous.component.toml` manifests with `TILER_SPEC.md` (draft 2) and `TUI_DESKTOP_SUMMARY.md`, deduplicate and sync `.tracker/` via `neb` CLI, and onboard `.orrery/` with `step_marker = "### STEP "`.
- **Outcome:** Completed on 2026-12-02; `### Up Next` remains empty pending Hydrogen `phase-plan` after **Spike S1** (`TASK-0026`).
