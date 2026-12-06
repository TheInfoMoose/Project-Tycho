# Project-Tycho — Stepped Implementation Plan

## Step Execution Roadmap

**Workflow:** phased
**Base gate:** `rktb --path . audit --strict`
**Per-component Rust CI gates (required in `[POST_GATE]` for every step that modifies Rust code under `components/<id>/`):** `(cd components/<id> && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace)`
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

**Phase goal (Phase 0.1):** Phase 0 Polish — close the 3 active-phase (`pre_production`) Phase 0 review findings (`BUG-0001`, `BUG-0002`, `BUG-0003`) so root `nebulous.component.toml` matches `.rocket/components/desktop.toml` and `scripts/measure-baseline.sh` + `docs/baselines/phase0-ram-vram.md` cleanly support operator `[USER] 0G` (`TASK-0022`) hardware captures before Phase 1.

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
|---|---|---|---|---|---|
| 1 | **STEP 0H** | `/goal` | Sync root `nebulous.component.toml` (`description`, `files`) to `.rocket/components/desktop.toml` (`BUG-0003`) | `nebulous.component.toml` | — |
| 2 | **STEP 0I** | `/goal` | Fix baseline report append section order and `Top Compositor/Shell RSS` selection (`BUG-0001`, `BUG-0002`) | `docs/baselines/phase0-ram-vram.md`, `scripts/measure-baseline.sh` | — |
| 3 | **[USER] 0F** | `manual` | Enable `nebulous` adapter, run `rktb push`, and retire obsolete pre-pivot `neb` tasks (`TASK-0002/0005/0006/0020/0026/0027`) | `.rocket/project.toml`, `.rocket/components/*.toml`, `.tracker/` (via `rktb`/`neb` only) | STEP 0H |
| 4 | **[USER] 0G** | `manual` | Capture real-hardware Phase 0 idle RAM/VRAM baselines (`TASK-0022`: stock COSMIC vs. lean Wayland tiling, Steam open/closed) | `docs/baselines/phase0-ram-vram.md` | STEP 0I |

### Completed

| # | Step | Command | Scope | Target Files |
|---|---|---|---|---|
| 1 | **STEP 0A** | `COMPLETED (2026-12-02)` | M2 repository init, `tycho-control` scaffold, `.rocket/` alignment, `neb` & `orrery` onboarding | `.gitignore`, `README.md`, `CLAUDE.md`, `AGENTS.md`, `.rocket/`, `.orrery/` |
| 2 | **STEP 0B** | `COMPLETED (2026-12-05)` | Scaffold 5 new D1–D4 components (`tycho-compositor`, `greeter`, `audio-media`, `notifications`, `osd`) manifests & READMEs | `.rocket/components/{tycho-compositor,greeter,audio-media,notifications,osd}.toml`, `components/{tycho-compositor,greeter,audio-media,notifications,osd}/{nebulous.component.toml,README.md}` |
| 3 | **STEP 0C** | `COMPLETED (2026-12-05)` | Reconcile 6 core & shell chrome manifests (`desktop`, `tycho-tiler`, `tycho-control`, `bar`, `launcher`, `power-session`) to D1–D6 | `.rocket/components/{desktop,tycho-tiler,tycho-control,bar,launcher,power-session}.toml`, `components/{tycho-tiler,tycho-control,bar,launcher,power-session}/nebulous.component.toml` |
| 4 | **STEP 0D** | `COMPLETED (2026-12-05)` | Reconcile 11 session/plumbing manifests, rewire `.rocket/project.toml` connections, and remove 5 retired components | `.rocket/project.toml`, 11 retained `.rocket/components/*.toml` & `components/*/nebulous.component.toml`, remove 5 retired manifests/dirs |
| 5 | **STEP 0E** | `COMPLETED (2026-12-05)` | Add zero-Python Phase 0 RAM/VRAM measurement harness (`--self-test`) & baseline report template (`TASK-0022`) | `scripts/measure-baseline.sh`, `docs/baselines/phase0-ram-vram.md` |

### Future phases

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

---

### STEP 0B: Scaffold 5 New D1–D4 Components (Manifests & READMEs)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 0B: Create `.rocket/components/*.toml`, `components/*/nebulous.component.toml`, and `components/*/README.md` for `tycho-compositor`, `greeter`, `audio-media`, `notifications`, and `osd` so all 5 new D1–D4 components pass `rktb audit --strict`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - .rocket/components/tycho-compositor.toml (NEW)
  - .rocket/components/greeter.toml (NEW)
  - .rocket/components/audio-media.toml (NEW)
  - .rocket/components/notifications.toml (NEW)
  - .rocket/components/osd.toml (NEW)
  - components/tycho-compositor/nebulous.component.toml (NEW)
  - components/tycho-compositor/README.md (NEW)
  - components/greeter/nebulous.component.toml (NEW)
  - components/greeter/README.md (NEW)
  - components/audio-media/nebulous.component.toml (NEW)
  - components/audio-media/README.md (NEW)
  - components/notifications/nebulous.component.toml (NEW)
  - components/notifications/README.md (NEW)
  - components/osd/nebulous.component.toml (NEW)
  - components/osd/README.md (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:21-153 (D1-D6, Modular Component Catalog, Protocol Matrix, Dependency Matrix, Alignment Plan)
  - .rocket/components/tycho-tiler.toml:1-40 (schema reference for .rocket/components/*.toml)
  - components/tycho-tiler/nebulous.component.toml:1-20 (schema reference for nebulous.component.toml)
  - CLAUDE.md:14-41 (non-workspace isolation and architecture invariants)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.rocket/project.toml`, existing `.rocket/components/*.toml`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Do not create any root or component `Cargo.toml` in this step.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Register and document the 5 new D1–D4 architecture components (`tycho-compositor`, `greeter`, `audio-media`, `notifications`, `osd`) with matching `.rocket/` and `nebulous.component.toml` manifests and non-colliding board positions while leaving existing components untouched so `rktb audit --strict` remains green.

Contract & Behavior:
  1. Create each component's `.rocket/components/<id>.toml` (with `pushed = false` on every `[[features]]` entry, no `external_id`, and no `[[external_tasks]]`) and matching `components/<id>/nebulous.component.toml` (matching `id`, `name`, `relative_path`, `description`, `tech_stack`, `tags`, `flags`, `files`):
     - `tycho-compositor`: `kind = "service_core"`, `component_type = "rust_crate"`, `relative_path = "components/tycho-compositor"`, `position = { col = 1, row = 3 }`, `tech_stack = ["rust", "smithay", "wayland", "drm"]`, `tags = ["core", "compositor", "wayland", "smithay", "phase-1", "phase-2"]`, `files = ["docs/DE_ARCHITECTURE.md"]`, `flags = []`. Features: `tycho_compositor_f1` (minimal Smithay DRM/KMS + nested winit backend, `xdg-shell`, `wlr-layer-shell`, `tycho-tiler` instant-snap integration, Unix-socket IPC), `tycho_compositor_f2` (unified virtual input/seat, screencopy/image-copy-capture + DMA-BUF hooks, session-lock, idle-notify, data-control, optional XWayland).
     - `greeter`: `kind = "integration"`, `component_type = "custom"`, `relative_path = "components/greeter"`, `position = { col = 0, row = 2 }`, `tech_stack = ["rust", "gtk4", "pam", "wayland"]`, `tags = ["login", "greeter", "greetd", "regreet", "phase-3"]`, `files = []`, `flags = ["placeholder"]`. Feature: `greeter_f1` (decoupled `greetd` + `ReGreet` pre-login session with PAM handoff to `session-entry` and `keyring-secrets`).
     - `audio-media`: `kind = "service_core"`, `component_type = "custom"`, `relative_path = "components/audio-media"`, `position = { col = 3, row = 3 }`, `tech_stack = ["pipewire", "wireplumber", "dbus"]`, `tags = ["plumbing", "audio", "media", "pipewire", "phase-3"]`, `files = []`, `flags = ["placeholder"]`. Feature: `audio_media_f1` (PipeWire + WirePlumber user session routing, compat bridges, and volume/sink control contract).
     - `notifications`: `kind = "ui_view"`, `component_type = "ui_crate"`, `relative_path = "components/notifications"`, `position = { col = 3, row = 1 }`, `tech_stack = ["rust", "gtk4", "dbus", "wayland"]`, `tags = ["ui", "notifications", "dbus", "phase-4"]`, `files = []`, `flags = ["placeholder"]`. Feature: `notifications_f1` (D-Bus `org.freedesktop.Notifications` daemon rendered on `wlr-layer-shell`, GTK 4 first or slot-swappable).
     - `osd`: `kind = "ui_view"`, `component_type = "ui_crate"`, `relative_path = "components/osd"`, `position = { col = 5, row = 1 }`, `tech_stack = ["rust", "gtk4", "wayland"]`, `tags = ["ui", "osd", "layer-shell", "phase-4"]`, `files = []`, `flags = ["placeholder"]`. Feature: `osd_f1` (transient `wlr-layer-shell` overlay pop-ups for volume, brightness, and Caps Lock driven by PipeWire/backlight/`tycho-compositor` IPC).
  2. Create concise `components/<id>/README.md` for all 5 components covering: component responsibility, out-of-scope boundary (explicitly noting zero animations / zero media codecs inside `tycho-compositor`, standalone non-workspace isolation, and target phase from `docs/DE_ARCHITECTURE.md`), protocol/IPC interfaces, and system/crate dependencies.
  3. Preserve every existing `.rocket/components/*.toml` and `.rocket/project.toml` file untouched; verify all 5 new `[position]` cells do not collide with any existing component position on the 8x6 grid.

Must still work:
  - `rktb --path . audit --strict` must exit `0` with all existing components and connections still intact alongside the 5 new components.

Drops: none

Tests:
  - `rktb_audit_strict`: run `rktb --path . audit --strict` -> exits `0` with no audit findings.
  - `manifest_and_readme_presence`: verify all 5 `.rocket/components/<id>.toml`, `components/<id>/nebulous.component.toml`, and `components/<id>/README.md` files exist and contain matching `id` and `relative_path` values.

[POST_GATE]
rktb --path . audit --strict && for id in tycho-compositor greeter audio-media notifications osd; do test -f ".rocket/components/${id}.toml" && test -f "components/${id}/nebulous.component.toml" && test -f "components/${id}/README.md" && grep -qE "^id = \"${id}\"$" ".rocket/components/${id}.toml" && grep -qE "^id = \"${id}\"$" "components/${id}/nebulous.component.toml" || exit 1; done

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 0C: Reconcile Core & Shell Chrome Manifests to D1–D6

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 0C: Update `.rocket/components/*.toml` and `components/*/nebulous.component.toml` for `desktop`, `tycho-tiler`, `tycho-control`, `bar`, `launcher`, and `power-session` to match D1–D6 in `docs/DE_ARCHITECTURE.md`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - .rocket/components/desktop.toml
  - .rocket/components/tycho-tiler.toml
  - .rocket/components/tycho-control.toml
  - .rocket/components/bar.toml
  - .rocket/components/launcher.toml
  - .rocket/components/power-session.toml
  - components/tycho-tiler/nebulous.component.toml
  - components/tycho-control/nebulous.component.toml
  - components/bar/nebulous.component.toml
  - components/launcher/nebulous.component.toml
  - components/power-session/nebulous.component.toml
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:21-83 (D1-D6 and Modular Component Catalog)
  - docs/DE_ARCHITECTURE.md:109-153 (Dependency Matrix, sway-tools Adaptation Map, Alignment Plan)
  - CLAUDE.md:14-41 (component isolation and retired paths)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.rocket/project.toml`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Do not drop existing committed `[[external_tasks]]` (`TASK-*`) entries in `.rocket/components/*.toml`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Align the 6 core and shell chrome component manifests (`desktop`, `tycho-tiler`, `tycho-control`, `bar`, `launcher`, `power-session`) with D1–D6 (`tycho-compositor`, GTK 4 first shell chrome, zero animations / instant snaps, SNI tray inside `bar`, and `sway-tools` GTK 3 -> GTK 4 ports) while keeping `.rocket/components/<id>.toml` and `components/<id>/nebulous.component.toml` strictly synchronized.

Contract & Behavior:
  1. `desktop` (`.rocket/components/desktop.toml` only — `relative_path = "."`):
     - Update `description` to reference `tycho-compositor` (`smithay`), `tycho-tiler` (instant snaps, zero animations), decoupled `greetd`+`ReGreet`, GTK 4 first shell chrome, `tycho-control` slot architecture, and `amd64`/`arm64` `NovOS` consumption.
     - Set `files = ["docs/DE_ARCHITECTURE.md", "TILER_SPEC.md", "TUI_DESKTOP_SUMMARY.md"]`.
     - Update `desktop_f1` title accordingly; preserve existing `[position]` (`col = 7, row = 0`) and existing `TASK-0003`, `TASK-0022`, `TASK-0024` `[[external_tasks]]`.
  2. `tycho-tiler` (`.rocket/components/tycho-tiler.toml` + `components/tycho-tiler/nebulous.component.toml`):
     - Update `description` to state instant snaps (zero move animations per D3), Slippery + Sticky adaptive grid layout engine consumed by `tycho-compositor`, and strictly zero Wayland/Smithay/Cosmic dependencies.
     - Keep `kind = "logic"`, `component_type = "rust_crate"`, `tech_stack = ["rust"]`, `files = ["TILER_SPEC.md"]`, `[position]` (`col = 1, row = 4`), and `TASK-0009`.
  3. `tycho-control` (`.rocket/components/tycho-control.toml` + `components/tycho-control/nebulous.component.toml`):
     - Update `description` and `tycho_control_f1`/`tycho_control_f2` to cover the declarative slot registry (`bar`, `launcher`, `notifications`, `osd`, `greeter`, `display-wallpaper`, optional `tui-suite`), `user.d/`-preserving config compiler, `ratatui` Control Deck, and optional GTK 4 settings UI (`sway-settings` GTK 3 -> GTK 4 port, zero animations per D2/D6).
     - Set `tags = ["control", "slots", "config", "gtk4", "tui", "phase-4"]`, `tech_stack = ["rust", "toml", "ratatui", "gtk4"]`, `files = ["docs/DE_ARCHITECTURE.md", "TUI_DESKTOP_SUMMARY.md"]`; preserve `[position]` (`col = 4, row = 0`) and `TASK-0025`.
  4. `bar` (`.rocket/components/bar.toml` + `components/bar/nebulous.component.toml`):
     - Update `description` and `bar_f1` to GTK 4 first `wlr-layer-shell` panel/status bar displaying workspaces via `tycho-compositor` IPC, clock, and built-in D-Bus `StatusNotifierItem` (SNI) system tray (folded from retired `system-tray` per D4; slot-swappable, pure-Rust UI evaluated in Phase 5).
     - Set `tech_stack = ["rust", "gtk4", "dbus", "wayland"]`, `tags = ["ui", "bar", "sni", "gtk4", "phase-4"]`; preserve `[position]` (`col = 0, row = 1`) and `TASK-0001`.
  5. `launcher` (`.rocket/components/launcher.toml` + `components/launcher/nebulous.component.toml`):
     - Update `description` and `launcher_f1` to GTK 4 port of `sway-apps-menu` (categorized App Menu + `--spotlight` App/Action/Run Launcher reading XDG `.desktop` files, `$XDG_CURRENT_DESKTOP`, Unix toggle socket, `gtk4-layer-shell`, `tycho-control` slot config, zero animations per D2/D6).
     - Set `tech_stack = ["rust", "gtk4", "wayland"]`, `tags = ["ui", "launcher", "gtk4", "phase-4"]`; preserve `[position]` (`col = 2, row = 1`) and `TASK-0004`.
  6. `power-session` (`.rocket/components/power-session.toml` + `components/power-session/nebulous.component.toml`):
     - Update `description`, `power_session_f1`, and `power_session_f2` to GTK 4 port of `sway-power-menu` (`gtk4-layer-shell`, `systemd-logind`, `tycho-compositor` IPC session exit) and hardware volume/brightness/media key bindings feeding `osd` (not `osd-notifications`) per D4/D6.
     - Set `component_type = "rust_crate"`, `tech_stack = ["rust", "gtk4", "systemd", "wayland"]`, `tags = ["plumbing", "session", "power", "hotkeys", "gtk4", "phase-3"]`, `flags = []`; preserve `[position]` (`col = 6, row = 1`) and `TASK-0017`.
  7. Keep every `[[features]]` entry at `pushed = false` (no `external_id` added) and ensure `description`, `tech_stack`, `tags`, `flags`, and `files` match identically between `.rocket/components/<id>.toml` and `components/<id>/nebulous.component.toml`.

Must still work:
  - `rktb --path . audit --strict` must exit `0`.
  - Existing `[position]` coordinates and committed `TASK-*` `[[external_tasks]]` entries on all 6 components remain intact.

Drops:
  - `bar`, `launcher`, `tycho-control`: drop `panel-host` / `ratatui`-hosted layer-shell assumptions in favor of GTK 4 first (Phase 5 pure-Rust UI evaluation) per D2.
  - `tycho-tiler`: drop tile move animation expectation in favor of instant snaps per D3.
  - `power-session`: drop `osd-notifications` combined target in favor of dedicated `osd` component per D4.

Tests:
  - `rktb_audit_strict`: run `rktb --path . audit --strict` -> exits `0` with no audit findings.
  - `d1_d6_core_chrome_markers`: verify `bar.toml` references `StatusNotifierItem` and `gtk4`, `launcher.toml` references `sway-apps-menu` and `gtk4`, `power-session.toml` references `sway-power-menu` and `osd`, `tycho-tiler.toml` references `instant snaps`, and `desktop.toml` includes `docs/DE_ARCHITECTURE.md`.

[POST_GATE]
rktb --path . audit --strict && grep -q 'StatusNotifierItem' .rocket/components/bar.toml && grep -q 'sway-apps-menu' .rocket/components/launcher.toml && grep -q 'sway-power-menu' .rocket/components/power-session.toml && grep -q 'docs/DE_ARCHITECTURE.md' .rocket/components/desktop.toml && grep -q 'gtk4' components/bar/nebulous.component.toml && grep -q 'gtk4' components/launcher/nebulous.component.toml && grep -q 'gtk4' components/power-session/nebulous.component.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 0D: Reconcile Plumbing Manifests, Rewire `.rocket/project.toml` & Retire 5 Obsolete Components

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 0D: Update the 11 remaining plumbing/session manifests to D1–D5, rewire `.rocket/project.toml` connections for the 21 active functional components, and delete the 5 retired components (`river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`, `osd-notifications`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - .rocket/project.toml
  - .rocket/components/session-entry.toml
  - .rocket/components/portals-polkit.toml
  - .rocket/components/lock-idle.toml
  - .rocket/components/keyring-secrets.toml
  - .rocket/components/clipboard.toml
  - .rocket/components/display-wallpaper.toml
  - .rocket/components/input-config.toml
  - .rocket/components/desktop-compat.toml
  - .rocket/components/screenshot-capture.toml
  - .rocket/components/removable-media.toml
  - .rocket/components/tui-suite.toml
  - components/session-entry/nebulous.component.toml
  - components/portals-polkit/nebulous.component.toml
  - components/lock-idle/nebulous.component.toml
  - components/keyring-secrets/nebulous.component.toml
  - components/clipboard/nebulous.component.toml
  - components/display-wallpaper/nebulous.component.toml
  - components/input-config/nebulous.component.toml
  - components/desktop-compat/nebulous.component.toml
  - components/screenshot-capture/nebulous.component.toml
  - components/removable-media/nebulous.component.toml
  - components/tui-suite/nebulous.component.toml
  - .rocket/components/river-adapter.toml
  - .rocket/components/cosmic-adapter.toml
  - .rocket/components/panel-host.toml
  - .rocket/components/system-tray.toml
  - .rocket/components/osd-notifications.toml
  - components/river-adapter/nebulous.component.toml
  - components/cosmic-adapter/nebulous.component.toml
  - components/panel-host/nebulous.component.toml
  - components/system-tray/nebulous.component.toml
  - components/osd-notifications/nebulous.component.toml
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:48-153 (Modular Component Catalog, Retired Components, Protocol Matrix, Alignment Plan)
  - .rocket/components/tycho-compositor.toml:1-30 (verified new compositor component ID)
  - .rocket/components/greeter.toml:1-30 (verified new greeter component ID)
  - .rocket/components/audio-media.toml:1-30 (verified new audio-media component ID)
  - .rocket/components/notifications.toml:1-30 (verified new notifications component ID)
  - .rocket/components/osd.toml:1-30 (verified new osd component ID)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Keep `active_adapters = []` in `.rocket/project.toml` until `[USER] 0F` runs `rktb push`.

[PRE_GATE]
test -f .rocket/components/tycho-compositor.toml && test -f .rocket/components/greeter.toml && test -f .rocket/components/audio-media.toml && test -f .rocket/components/notifications.toml && test -f .rocket/components/osd.toml

[MUTATION_SPEC]
Goal: Complete `.rocket/` and `components/` topology reconciliation so exactly the 22 active nodes (`desktop` + 21 functional components from `docs/DE_ARCHITECTURE.md` §4) exist, all connections point to active D1–D6 interfaces, and all 5 retired components are removed cleanly.

Contract & Behavior:
  1. Update the 11 retained plumbing/session manifests (keeping `.rocket/components/<id>.toml` and `components/<id>/nebulous.component.toml` fields identical, keeping `pushed = false`, and preserving existing `[position]` and committed `TASK-*` `[[external_tasks]]`):
     - `session-entry`: handoff from `greeter` (`greetd`+`ReGreet`), launch `tycho-compositor` + `audio-media` + plumbing services, `systemd --user`/D-Bus env propagation, startup profile launcher via `tycho-compositor` IPC; tag `phase-3`.
     - `portals-polkit`: `xdg-desktop-portal` + `xdg-desktop-portal-gtk` (GTK 4) + screencast capture backend for `tycho-compositor` + Polkit auth agent; tag `phase-3`.
     - `lock-idle`: `ext-session-lock-v1` locker + `ext-idle-notify-v1` idle/DPMS daemon over `tycho-compositor`; tag `phase-3`.
     - `keyring-secrets`: `org.freedesktop.secrets` (`gnome-keyring`/`oo7`) + `SSH_AUTH_SOCK` unlocked via PAM/`greetd` handoff; tag `phase-3`.
     - `clipboard`: `wlr-data-control-v1`/`ext-data-control-v1` clipboard persistence & history picker over `tycho-compositor`; tag `phase-3`.
     - `display-wallpaper`: multi-aspect output profiles (`32:9`, `21:9`, `16:9`/`16:10`) + `wlr-layer-shell` background surface over `tycho-compositor`; tag `phase-3`.
     - `input-config`: `tycho-control` -> `tycho-compositor` XKB keymap, repeat rate, `libinput` pointer accel/sensitivity, optional `fcitx5` IME (removing `river` / multi-adapter references); tag `phase-3`.
     - `desktop-compat`: optional `XWayland` + GLAMOR bridge in `tycho-compositor`, cursor/GTK/Qt dark-mode portal, font stack, `xdg-mime` defaults; tag `phase-3`.
     - `screenshot-capture`: `zwlr_screencopy_manager_v1`/`ext-image-copy-capture-v1` + `PipeWire` region/window/full-screen capture over `tycho-compositor`; tag `phase-3`.
     - `removable-media`: headless `udisks2` + Polkit USB/external drive automount & safe ejection; tag `phase-3`.
     - `tui-suite`: optional keyboard-first TUI companion slots compiled by `tycho-control` (unpinned defaults); tag `phase-4`.
  2. Rewire `.rocket/project.toml`:
     - Update top-level `description` to reflect `tycho-compositor` (`smithay`), `tycho-tiler` (instant snaps), decoupled `greetd`+`ReGreet`, GTK 4 first shell chrome, and `NovOS` `amd64`/`arm64` consumption. Keep `active_adapters = []` and `[grid]` (`cols = 8`, `rows = 6`).
     - Replace all `[[connections]]` to remove every edge referencing `river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`, or `osd-notifications`, and wire all 21 active functional components per `docs/DE_ARCHITECTURE.md`:
       - `tycho-compositor -> tycho-tiler` (`depends_on`, `layout-engine`)
       - `greeter -> session-entry` (`invokes`, `pam-wayland-handoff`), `greeter -> keyring-secrets` (`data_flow`, `pam-unlock`)
       - `session-entry -> tycho-compositor`, `tycho-control`, `audio-media`, `portals-polkit`, `lock-idle`, `clipboard`, `display-wallpaper`, `keyring-secrets` (`depends_on`), and `session-entry -> tui-suite` (`invokes`, `startup-slots`)
       - `tycho-control -> tycho-compositor`, `tui-suite`, `bar`, `launcher`, `notifications`, `osd`, `display-wallpaper`, `input-config` (`data_flow`)
       - `input-config -> tycho-compositor` (`data_flow`)
       - `bar -> tycho-compositor` (`depends_on`), `bar -> tui-suite` (`invokes`)
       - `launcher -> tycho-compositor` (`depends_on`), `launcher -> tui-suite` (`invokes`)
       - `notifications -> tycho-compositor` (`depends_on`)
       - `osd -> tycho-compositor` (`depends_on`), `osd -> audio-media` (`data_flow`)
       - `power-session -> tycho-compositor` (`data_flow`), `power-session -> osd` (`data_flow`), `power-session -> lock-idle` (`invokes`), `power-session -> audio-media` (`data_flow`)
       - `lock-idle -> tycho-compositor`, `clipboard -> tycho-compositor`, `display-wallpaper -> tycho-compositor`, `desktop-compat -> tycho-compositor`, `desktop-compat -> portals-polkit`, `screenshot-capture -> tycho-compositor`, `screenshot-capture -> clipboard` (`data_flow`), `screenshot-capture -> audio-media`, `screenshot-capture -> portals-polkit`, `portals-polkit -> tycho-compositor`, `portals-polkit -> audio-media`, `removable-media -> portals-polkit`.
  3. Delete the 5 retired `.rocket/components/*.toml` manifests and their corresponding `components/<id>/nebulous.component.toml` files (and empty directories): `river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`, `osd-notifications`.

Must still work:
  - `rktb --path . audit --strict` must exit `0` with exactly 22 `.rocket/components/*.toml` files (`desktop` + 21 functional components) and 21 `components/*/nebulous.component.toml` files.

Drops:
  - Retire and remove `.rocket/components/` and `components/` manifests for `river-adapter` (D1), `cosmic-adapter` (D1), `panel-host` (D2), standalone `system-tray` (folded into `bar`, D4), and combined `osd-notifications` (split into `notifications` + `osd`, D4).
  - `input-config`: drop `river` / multi-adapter phrasing in favor of `tycho-compositor` IPC per D1.

Tests:
  - `rktb_audit_strict`: run `rktb --path . audit --strict` -> exits `0` with no audit findings.
  - `active_component_count_and_retirement`: verify 22 `.rocket/components/*.toml` files exist, 21 `components/*/nebulous.component.toml` files exist, none of the 5 retired manifests or directories remain, and `.rocket/project.toml` connects `tycho-compositor`, `greeter`, `audio-media`, `notifications`, and `osd`.

[POST_GATE]
rktb --path . audit --strict && test "$(ls -1 .rocket/components/*.toml | wc -l)" -eq 22 && test "$(ls -1 components/*/nebulous.component.toml | wc -l)" -eq 21 && for id in river-adapter cosmic-adapter panel-host system-tray osd-notifications; do test ! -e ".rocket/components/${id}.toml" && test ! -e "components/${id}/nebulous.component.toml" || exit 1; done && grep -q 'tycho-compositor' .rocket/project.toml && grep -q 'greeter' .rocket/project.toml && grep -q 'audio-media' .rocket/project.toml && grep -q 'notifications' .rocket/project.toml && grep -q '"osd"' .rocket/project.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 0E: Add Zero-Python Phase 0 RAM/VRAM Measurement Harness & Report Template (`TASK-0022`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 0E: Create a zero-Python POSIX/Bash Phase 0 RAM/VRAM measurement script (`scripts/measure-baseline.sh` with `--self-test`) and structured baseline report template (`docs/baselines/phase0-ram-vram.md`) for `TASK-0022`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - scripts/measure-baseline.sh (NEW)
  - docs/baselines/phase0-ram-vram.md (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:1-46 (vision, lean memory goals, amd64/arm64 targets)
  - TUI_DESKTOP_SUMMARY.md:1-80 (Phase 0 RAM/VRAM baseline rationale)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not invoke `python` or `python3` anywhere in `scripts/measure-baseline.sh`. Do not hardcode real hostnames, usernames, IPs, or hardware serials; use reserved placeholders (`test-host`, `testuser`) in fixtures and examples.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide a portable (`amd64`/`arm64`), zero-Python measurement helper and structured Markdown report template so the operator can capture reproducible idle RAM and VRAM baselines across stock COSMIC vs. lean Wayland tiling sessions (Steam open vs. closed) for `TASK-0022`.

Contract & Behavior:
  1. `scripts/measure-baseline.sh` (executable `chmod +x`, `#!/usr/bin/env bash`, `set -euo pipefail`, zero `python`/`python3` invocations):
     - CLI interface:
       - `--label <profile>` (required for normal capture, e.g. `cosmic-steam-closed`, `cosmic-steam-open`, `lean-steam-closed`, `lean-steam-open`)
       - `--out <path>` (optional; appends a Markdown summary row/block to `<path>` or prints to stdout when omitted)
       - `--meminfo <path>` and `--vram-file <path>` (optional input overrides for deterministic testing)
       - `--self-test` (runs built-in unit checks against temporary synthetic `/proc/meminfo` and DRM `mem_info_vram_used` fixture files in `mktemp -d`, cleans up on exit, verifies MiB math, Markdown row output, invalid-arg non-zero exit, and missing-VRAM `N/A` fallback; exits `0` on pass).
     - Metrics captured in normal mode using standard POSIX/Linux tools (`awk`, `ps`, `uname`, `/proc/meminfo`, `/sys/class/drm/card*/device/mem_info_vram_used`, optional `nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits` fallback when DRM sysfs VRAM file is absent):
       - Architecture (`uname -m`), kernel release (`uname -r`), session (`${XDG_CURRENT_DESKTOP:-unknown}` / `${WAYLAND_DISPLAY:-none}`)
       - System RAM used MiB (`MemTotal - MemAvailable` from `/proc/meminfo`, rounded to integer MiB) and swap used MiB (`SwapTotal - SwapFree`)
       - GPU VRAM used MiB (from sysfs bytes `/ 1048576` or `nvidia-smi`, or `N/A` if unavailable — never failing on headless/sandbox hosts)
       - Top 10 user processes by RSS (`ps` + `awk`, emitting `<comm>: <rss_mib> MiB`).
     - Error behavior: unknown flags or missing `--label` (outside `--self-test`) print concise usage to stderr and exit non-zero without touching any `--out` file.
  2. `docs/baselines/phase0-ram-vram.md`:
     - Contains structured sections:
       - `# Phase 0 RAM & VRAM Baseline (TASK-0022)`
       - `## 1. Test Matrix` (4-row table: `cosmic-steam-closed`, `cosmic-steam-open`, `lean-steam-closed`, `lean-steam-open` with columns `Profile`, `Arch`, `Session`, `RAM Used (MiB)`, `Swap Used (MiB)`, `VRAM Used (MiB)`, `Top Compositor/Shell RSS`, `Notes` initialized to `TBD`)
       - `## 2. Capture Protocol` (exact operator commands invoking `scripts/measure-baseline.sh`, idle settle period, display resolution/scale recording, Steam open vs. closed conditions)
       - `## 3. Raw Captures` (placeholder section where operator appends capture blocks)
       - `## 4. Takeaways & Budget Thresholds` (placeholder section for Phase 1–4 regression budget).
     - Uses reserved placeholder examples only (`test-host`, `amd64`/`arm64`).

Must still work:
  - `rktb --path . audit --strict` continues to exit `0`.
  - No permanent Python dependency or root `Cargo.toml` is introduced.

Drops: none

Tests:
  - `measure_baseline_syntax`: `bash -n scripts/measure-baseline.sh` -> exits `0`.
  - `measure_baseline_self_test`: `scripts/measure-baseline.sh --self-test` -> validates synthetic `MemTotal`/`MemAvailable` MiB calculation, synthetic DRM VRAM byte-to-MiB conversion, missing-VRAM `N/A` fallback, invalid-argument rejection, and exits `0`.
  - `baseline_doc_sections`: `docs/baselines/phase0-ram-vram.md` contains `## 1. Test Matrix`, all 4 profile labels (`cosmic-steam-closed`, `cosmic-steam-open`, `lean-steam-closed`, `lean-steam-open`), and `## 2. Capture Protocol`.

[POST_GATE]
rktb --path . audit --strict && bash -n scripts/measure-baseline.sh && test -x scripts/measure-baseline.sh && scripts/measure-baseline.sh --self-test && grep -qE '^## 1\. Test Matrix$' docs/baselines/phase0-ram-vram.md && grep -q 'cosmic-steam-closed' docs/baselines/phase0-ram-vram.md && grep -q 'lean-steam-open' docs/baselines/phase0-ram-vram.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 0F: Operator / `phase-review` Tracker Sync & Obsolete Task Retirement

- **Owner:** Operator (or executed by `phase-review` after operator approval; never by `neon-coder` inside Orrery because `.tracker/` mutations on existing items are forbidden during Neon execution).
- **Waits on:** `STEP 0C`, `STEP 0D`.
- **Actions:**
  1. Set `active_adapters = ["nebulous"]` in `.rocket/project.toml` and run `rktb --path /srv/devshare/Project-Tycho push` so `.tracker/` creates scopes/features for the reconciled 21 functional components (`tycho-compositor`, `greeter`, `audio-media`, `notifications`, `osd`, etc.).
  2. Close/supersede obsolete pre-pivot `neb` items referencing retired components/spikes (`TASK-0002` `cosmic-adapter`, `TASK-0005` `osd-notifications`, `TASK-0006` `river-adapter`, `TASK-0020` `system-tray`, `TASK-0026` Spike S1, `TASK-0027` Spike S4) via `neb` CLI/MCP (never hand-editing `.tracker/`).
  3. Verify `rktb --path /srv/devshare/Project-Tycho audit --strict` exits `0` and commit `.rocket/` + `.tracker/`.

### [USER] 0G: Operator Hardware Baseline Capture (`TASK-0022`)

- **Owner:** Operator (real hardware / desktop session capture).
- **Waits on:** `STEP 0E`.
- **Actions:**
  1. Boot stock COSMIC and capture `scripts/measure-baseline.sh --label cosmic-steam-closed` and `--label cosmic-steam-open` after 60s idle.
  2. Boot lean Wayland tiling session and capture `scripts/measure-baseline.sh --label lean-steam-closed` and `--label lean-steam-open` after 60s idle.
  3. Populate `docs/baselines/phase0-ram-vram.md` and close `TASK-0022` in `neb` during `phase-review`.

### STEP 0H: Sync Root `nebulous.component.toml` to `.rocket/components/desktop.toml` (`BUG-0003`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0003`

```text
[STEP_ID]
STEP 0H: Update root `nebulous.component.toml` (`description`, `files`) to match `.rocket/components/desktop.toml` so all 22 components have 100% manifest parity (`BUG-0003`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - nebulous.component.toml
READ_ONLY_REFS:
  - .rocket/components/desktop.toml:1-26 (authoritative desktop component manifest)
  - docs/DE_ARCHITECTURE.md:1-46 (D1-D6 architecture summary)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.rocket/components/desktop.toml`, `.rocket/project.toml`, any `components/*/nebulous.component.toml`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Eliminate metadata drift between root `nebulous.component.toml` and `.rocket/components/desktop.toml` so `desktop` reflects the custom Smithay `tycho-compositor` / GTK 4 / `greetd`+`ReGreet` architecture and tracks `docs/DE_ARCHITECTURE.md`.

Contract & Behavior:
  1. `nebulous.component.toml`:
     - Set `description` identically to `.rocket/components/desktop.toml`:
       `"Umbrella Project-Tycho desktop architecture: custom smithay tycho-compositor, pure-Rust tycho-tiler (instant snaps, zero animations), decoupled greetd+ReGreet greeter, GTK 4 first shell chrome, tycho-control slot architecture, and amd64/arm64 NovOS consumption."`
     - Set `files` identically to `.rocket/components/desktop.toml`:
       `["docs/DE_ARCHITECTURE.md", "TILER_SPEC.md", "TUI_DESKTOP_SUMMARY.md"]`
     - Preserve `id = "desktop"`, `name = "Desktop"`, `relative_path = "."`, `component_type = "custom"`, `tech_stack = []`, `tags = ["desktop", "top-level"]`, and `flags = []`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - All other 21 `components/*/nebulous.component.toml` files remain untouched and synchronized with `.rocket/components/*.toml`.

Drops: none

Tests:
  - `rktb_audit_strict`: run `rktb --path . audit --strict` -> exits `0`.
  - `desktop_manifest_parity`: compare `description` and `files` in `nebulous.component.toml` against `.rocket/components/desktop.toml` -> identical values, including `docs/DE_ARCHITECTURE.md`, `tycho-compositor`, and `GTK 4 first shell chrome`.

[POST_GATE]
rktb --path . audit --strict && grep -qF 'description = "Umbrella Project-Tycho desktop architecture: custom smithay tycho-compositor, pure-Rust tycho-tiler (instant snaps, zero animations), decoupled greetd+ReGreet greeter, GTK 4 first shell chrome, tycho-control slot architecture, and amd64/arm64 NovOS consumption."' nebulous.component.toml && grep -qF '"docs/DE_ARCHITECTURE.md"' nebulous.component.toml && grep -qF '"TILER_SPEC.md"' nebulous.component.toml && grep -qF '"TUI_DESKTOP_SUMMARY.md"' nebulous.component.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 0I: Fix Baseline Report Append Order & `Top Compositor/Shell RSS` Metric (`BUG-0001`, `BUG-0002`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0001`, `BUG-0002`

```text
[STEP_ID]
STEP 0I: Reorder `docs/baselines/phase0-ram-vram.md` so `Raw Captures` is the final EOF-appendable section and update `scripts/measure-baseline.sh` so `Top Compositor/Shell RSS` filters known compositor/shell processes with deterministic `--ps-file` test coverage (`BUG-0001`, `BUG-0002`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - docs/baselines/phase0-ram-vram.md
  - scripts/measure-baseline.sh
READ_ONLY_REFS:
  - .phased/reviews/phase-0.md:7-16,83-98 (F1 and F2 findings and fix sketches)
  - docs/DE_ARCHITECTURE.md:21-83 (compositor and shell component names)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not invoke `python` or `python3` in `scripts/measure-baseline.sh`. Do not hardcode real hostnames, usernames, or IPs; use reserved placeholders (`test-host`, `testuser`). Do not modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Ensure `scripts/measure-baseline.sh --out docs/baselines/phase0-ram-vram.md` appends `### Capture:` blocks under the `Raw Captures` section (not inside `Takeaways & Budget Thresholds`), and ensure the `Top Compositor/Shell RSS` table cell reports the highest-RSS running Wayland compositor or desktop shell process rather than unrelated heavy apps such as `steamwebhelper`.

Contract & Behavior:
  1. `docs/baselines/phase0-ram-vram.md`:
     - Reorder Sections 3 and 4 so `## 3. Takeaways & Budget Thresholds` precedes `## 4. Raw Captures`, making `## 4. Raw Captures` the final section at EOF where `--out` appends `### Capture:` blocks.
     - Update step 5 under `## 2. Capture Protocol` so section cross-references point accurately to `## 4. Raw Captures` and `## 3. Takeaways & Budget Thresholds`.
     - Preserve `# Phase 0 RAM & VRAM Baseline (TASK-0022)`, `## 1. Test Matrix` with all 4 profile rows (`cosmic-steam-closed`, `cosmic-steam-open`, `lean-steam-closed`, `lean-steam-open`), and all existing capture commands and placeholder host/user conventions.
  2. `scripts/measure-baseline.sh` (preserve executable mode `chmod +x`, `#!/usr/bin/env bash`, `set -euo pipefail`, zero Python):
     - Add optional `--ps-file <path>` CLI override (accepting lines of `<rss_kib> <comm>`, mirroring `--meminfo` and `--vram-file`) for deterministic process-table testing; reject missing/empty `--ps-file` value with usage on stderr and non-zero exit without touching `--out`; reject unreadable `--ps-file` with error on stderr and non-zero exit without touching `--out`.
     - Scan the full user process table (`ps -u "$uid" -o rss=,comm=` fallback `ps -eo rss=,comm=`, or `--ps-file` when provided) — not just the top 10 — to select the highest-RSS process whose `comm` matches (case-insensitively) a known Wayland compositor or desktop shell process, accounting for Linux's 15-char `TASK_COMM_LEN` truncation:
       - `tycho-compositor`, `tycho-composito`, `tycho-bar`, `tycho-launcher`, `tycho-osd`, `tycho-notificat`, `tycho-notifications`, `tycho-control`
       - `cosmic-comp`, `cosmic-panel`, `cosmic-bg`, `cosmic-osd`, `cosmic-applets`, `cosmic-launcher`, `cosmic-notifica`, `cosmic-notifications`, `cosmic-workspaces`, `cosmic-greeter`
       - `sway`, `swaybg`, `swaybar`, `swaync`, `river`, `hyprland`, `niri`, `labwc`, `wayfire`, `cage`, `weston`, `kwin_wayland`, `gnome-shell`, `mutter`
       - `waybar`, `mako`, `dunst`, `fnott`, `ironbar`, `yambar`, `sfwbar`, `eww`, `ags`, `fuzzel`, `wofi`, `rofi`, `tofi`
     - Format the `Top Compositor/Shell RSS` table cell as `<comm>: <rss_mib> MiB` (rounded integer MiB) when a matching process is found, or `N/A (see top 10)` when no matching compositor/shell process is present.
     - Keep `Top 10 user processes by RSS:` listing the top 10 overall user processes sorted descending by RSS (so heavy non-shell apps like `steamwebhelper` remain visible below the summary row).
     - Update `usage()` to document `--ps-file <path>`.
  3. `--self-test` in `scripts/measure-baseline.sh`:
     - Preserve all 4 existing checks (synthetic RAM/Swap/VRAM math, missing `--vram-file` `N/A` fallback, missing `--label` error, unknown flag error).
     - Add test checks using synthetic fixtures in `mktemp -d`:
       - Compositor/shell RSS filtering when a non-compositor process has higher RSS (`steamwebhelper` at 655360 kB vs. `cosmic-comp` at 143360 kB and `cosmic-panel` at 51200 kB -> `Top Compositor/Shell RSS` cell is `cosmic-comp: 140 MiB` while `steamwebhelper: 640 MiB` still appears in `Top 10 user processes by RSS:`).
       - Truncated 15-char Linux `comm` matching (`tycho-composito` at 30720 kB alongside heavier non-shell processes -> cell is `tycho-composito: 30 MiB`).
       - No matching compositor/shell process (`steamwebhelper`, `bash` only -> cell is `N/A (see top 10)`).
       - Appending via `--out` to a copy of a multi-section report matching `docs/baselines/phase0-ram-vram.md` (`## 3. Takeaways & Budget Thresholds` followed by `## 4. Raw Captures`) -> `### Capture:` appears after `## 4. Raw Captures` and not between `## 3.` and `## 4.`.

Must still work:
  - Existing CLI flags (`--label`, `--out`, `--meminfo`, `--vram-file`, `--self-test`, `-h`/`--help`) keep identical behavior and exit codes.
  - `Top 10 user processes by RSS:` still prints up to 10 overall user processes in `- <comm>: <mib> MiB` format.
  - `rktb --path . audit --strict` exits `0`.

Drops: none

Tests:
  - `measure_baseline_syntax`: `bash -n scripts/measure-baseline.sh` -> exits `0`.
  - `measure_baseline_self_test`: `scripts/measure-baseline.sh --self-test` -> passes all original checks plus compositor/shell RSS filtering (`cosmic-comp` over `steamwebhelper`), 15-char `tycho-composito` matching, `N/A (see top 10)` fallback, and multi-section `--out` append placement under `## 4. Raw Captures`; exits `0`.
  - `baseline_doc_section_order`: `docs/baselines/phase0-ram-vram.md` contains `## 3. Takeaways & Budget Thresholds` strictly before `## 4. Raw Captures`, and retains `## 1. Test Matrix` and all 4 profile rows.

[POST_GATE]
rktb --path . audit --strict && bash -n scripts/measure-baseline.sh && test -x scripts/measure-baseline.sh && scripts/measure-baseline.sh --self-test && grep -q -- '--ps-file' scripts/measure-baseline.sh && grep -qE '^## 1\. Test Matrix$' docs/baselines/phase0-ram-vram.md && awk '/^## 3\. Takeaways & Budget Thresholds$/ { s3 = NR } /^## 4\. Raw Captures$/ { s4 = NR } END { exit !(s3 > 0 && s4 > s3) }' docs/baselines/phase0-ram-vram.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```
