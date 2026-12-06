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

**Phase goal (Phase 1):** Deliver the pure-Rust `tycho-tiler` layout engine (`32:9` `5120×1440` `12×6` primary lattice + `21:9` and `16:9`/`16:10` fallbacks, Slippery Tiles, Sticky Tiles + `EdgeBond`, startup profile resolver, and property tests with zero Wayland/Smithay deps), retire `CLAUDE.md` into `AGENTS.md`, and bootstrap the custom `smithay` `tycho-compositor` linking `tycho-tiler` directly (`xdg-shell`, `zwlr_layer_shell_v1` exclusive zones, headless + nested `winit` + feature-gated `drm-kms` backends, multi-output/DPI config, unified input/keybind routing, instant-snap commits, and versioned Unix-socket IPC).

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
|---|---|---|---|---|---|
| 1 | **STEP 1A** | `/boost` | Implement `tycho-tiler` adaptive lattices (`32:9` `5120×1440` primary + `21:9`/`16:9` fallbacks), pixel seam rounding, `place`, `resize`, `move_tile`, `edge_jump`, and T1–T12 (`FEAT-0027`, `TASK-0009`) | `components/tycho-tiler/Cargo.toml`, `components/tycho-tiler/src/{lib,grid,slippery}.rs` | — |
| 2 | **STEP 1B** | `/goal` | Implement `tycho-tiler` Sticky Tiles (`snap`, `EdgeBond` coupled seam resize), `StartupRule` resolver, and `proptest` invariants (`FEAT-0028`, `TASK-0009`) | `components/tycho-tiler/Cargo.toml`, `components/tycho-tiler/src/{lib,sticky,profile}.rs` | STEP 1A |
| 3 | **STEP 1C** | `/goal` | Retire `CLAUDE.md` into `AGENTS.md`, bootstrap `tycho-compositor` linking `tycho-tiler`, and implement `WorkspaceSet` layout bridge + Unix-socket `IpcServer` (`FEAT-0023`) | `CLAUDE.md`, `AGENTS.md`, `README.md`, `components/tycho-compositor/{README.md,Cargo.toml}`, `components/tycho-compositor/src/{lib,layout_bridge,ipc}.rs` | STEP 1B |
| 4 | **STEP 1D** | `/boost` | Bootstrap `tycho-compositor` `smithay` core (`xdg-shell`, core Wayland globals, damage tracking, headless & nested `winit` backends) *(Carbon escalation candidate)* (`FEAT-0023`) | `components/tycho-compositor/Cargo.toml`, `components/tycho-compositor/src/{lib,state,shell,main}.rs` | STEP 1C |
| 5 | **STEP 1E** | `/boost` | Add multi-output/HiDPI config, zero-animation `FramePacer`, unified `Meta+WASD+Arrow` input routing, and feature-gated `drm-kms` backend *(Carbon escalation candidate)* (`FEAT-0023`) | `components/tycho-compositor/Cargo.toml`, `components/tycho-compositor/src/{lib,output_config,input,drm_backend}.rs` | STEP 1D |
| 6 | **STEP 1F** | `/boost` | Add `zwlr_layer_shell_v1` exclusive zones and wire live `tycho-tiler` instant-snap keybinds, Sticky pointer snap, and `TYCHO_COMPOSITOR_SOCK` loop *(Carbon escalation candidate)* (`FEAT-0023`) | `components/tycho-compositor/src/{state,shell,main}.rs` | STEP 1E |
| 7 | **[USER] 1G** | `manual` | Install host DRM/seat/input dev headers (`libinput-dev`, `libseat-dev`, `libdisplay-info-dev`), run `cargo clippy/test --all-features`, and smoke-test nested `winit` (`FEAT-0023`) | Host packages & `components/tycho-compositor/` verification | STEP 1F |

### Completed

| # | Step | Command | Scope | Target Files |
|---|---|---|---|---|
| 1 | **STEP 0A** | `COMPLETED (2026-12-02)` | M2 repository init, `tycho-control` scaffold, `.rocket/` alignment, `neb` & `orrery` onboarding | `.gitignore`, `README.md`, `CLAUDE.md`, `AGENTS.md`, `.rocket/`, `.orrery/` |
| 2 | **STEP 0B** | `COMPLETED (2026-12-05)` | Scaffold 5 new D1–D4 components (`tycho-compositor`, `greeter`, `audio-media`, `notifications`, `osd`) manifests & READMEs | `.rocket/components/{tycho-compositor,greeter,audio-media,notifications,osd}.toml`, `components/{tycho-compositor,greeter,audio-media,notifications,osd}/{nebulous.component.toml,README.md}` |
| 3 | **STEP 0C** | `COMPLETED (2026-12-05)` | Reconcile 6 core & shell chrome manifests (`desktop`, `tycho-tiler`, `tycho-control`, `bar`, `launcher`, `power-session`) to D1–D6 | `.rocket/components/{desktop,tycho-tiler,tycho-control,bar,launcher,power-session}.toml`, `components/{tycho-tiler,tycho-control,bar,launcher,power-session}/nebulous.component.toml` |
| 4 | **STEP 0D** | `COMPLETED (2026-12-05)` | Reconcile 11 session/plumbing manifests, rewire `.rocket/project.toml` connections, and remove 5 retired components | `.rocket/project.toml`, 11 retained `.rocket/components/*.toml` & `components/*/nebulous.component.toml`, remove 5 retired manifests/dirs |
| 5 | **STEP 0E** | `COMPLETED (2026-12-05)` | Add zero-Python Phase 0 RAM/VRAM measurement harness (`--self-test`) & baseline report template (`TASK-0022`) | `scripts/measure-baseline.sh`, `docs/baselines/phase0-ram-vram.md` |
| 6 | **STEP 0H** | `COMPLETED (2026-12-05)` | Sync root `nebulous.component.toml` (`description`, `files`) to `.rocket/components/desktop.toml` (`BUG-0003`) | `nebulous.component.toml` |
| 7 | **STEP 0I** | `COMPLETED (2026-12-05)` | Fix baseline report append section order and `Top Compositor/Shell RSS` selection (`BUG-0001`, `BUG-0002`) | `docs/baselines/phase0-ram-vram.md`, `scripts/measure-baseline.sh` |
| 8 | **[USER] 0F** | `COMPLETED (2026-12-05)` | Enable `nebulous` adapter, run `rktb push`, and retire obsolete pre-pivot `neb` tasks (`TASK-0002/0005/0006/0020/0026/0027`) | `.rocket/project.toml`, `.rocket/components/*.toml`, `.tracker/` |
| 9 | **[USER] 0G** | `COMPLETED (2026-12-05)` | Capture partial `sway` hardware RAM/VRAM baseline (`TASK-0022`; stock COSMIC deferred until laptop available) | `docs/baselines/phase0-ram-vram.md` |

### Future phases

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

1. **Screencast Portal Backend for `tycho-compositor` (Phase 2–3):** Confirm whether `portals-polkit` pairs `xdg-desktop-portal-gtk` with `xdg-desktop-portal-wlr` (using `zwlr_screencopy_manager_v1`) or a lightweight custom `tycho` screencast portal over `ext-image-copy-capture-v1` + `PipeWire`.
2. **Notification Daemon Selection (Phase 4):** Decide whether `notifications` integrates an existing lightweight daemon (`mako` / `swaync`) in Phase 4 or builds a custom GTK 4 `org.freedesktop.Notifications` daemon from the start.
3. **Settings UI Frontend (`sway-settings` Port vs. `ratatui` Control Deck, Phase 4):** Confirm whether `tycho-control` should adopt a GTK 4 port of `sway-settings` (with zero transitions) as its primary graphical settings UI, alongside or instead of the `ratatui` Control Deck TUI.
4. **Resolved in Phase 1 Planning:**
   - `tycho-tiler` ↔ `tycho-compositor` boundary: direct pure-Rust library crate dependency (`path = "../tycho-tiler"`, zero root Cargo workspace); `CLAUDE.md` retired into self-contained `AGENTS.md`.
   - Adaptive lattice profiles: `32:9` (`5120×1440` primary, `12×6`, default `3×3`, min `2×2`), `21:9` (`12×6`, default `4×3`, min `2×2`), and `16:9`/`16:10` (`6×6`, default `3×3`, min `2×2`), with monotonic edge-consistent pixel seam rounding and 0-based map-order `StartupRule` matching.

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

### STEP 1A: Implement `tycho-tiler` Adaptive Lattices & Slippery Tiles Core (`FEAT-0027`, `TASK-0009`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 1A: Create pure-Rust `components/tycho-tiler` implementing `32:9` (`5120×1440` primary) / `21:9` / `16:9` adaptive integer lattices, edge-consistent pixel seam rounding, and Slippery Tiles (`place`, `resize`, `move_tile`, `edge_jump`) passing T1–T12 (`Advances: FEAT-0027, TASK-0009`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-tiler/Cargo.toml (NEW)
  - components/tycho-tiler/Cargo.lock (NEW)
  - components/tycho-tiler/src/lib.rs (NEW)
  - components/tycho-tiler/src/grid.rs (NEW)
  - components/tycho-tiler/src/slippery.rs (NEW)
READ_ONLY_REFS:
  - TILER_SPEC.md:21-82 (Coordinate System, Adaptive Monitor Profiles, Data Model, Slippery Operations)
  - TILER_SPEC.md:116-163 (Crate Rules, Test Cases T1–T12, Resolved Open Items)
  - components/tycho-tiler/nebulous.component.toml:1-14 (component metadata and purity invariant)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Zero Wayland, Smithay, Cosmic, GTK, or X11 dependencies in `components/tycho-tiler/Cargo.toml`. Never create a root `Cargo.toml` or touch `.tracker/*`, `TILER_SPEC.md`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/tycho-tiler/nebulous.component.toml

[MUTATION_SPEC]
Goal: Provide a deterministic, pure-Rust `tycho-tiler` library crate implementing multi-aspect adaptive lattices (`32:9` `5120×1440` primary + `21:9` and `16:9`/`16:10` fallbacks), zero-gap pixel boundary rounding, and atomic Slippery Tiles operations (`place`, `resize`, `move_tile`, `edge_jump`) verified against all `TILER_SPEC.md` §7 cases (`Advances: FEAT-0027, TASK-0009`).

Contract & Behavior:
  1. `components/tycho-tiler/Cargo.toml`: Standalone package `name = "tycho-tiler"`, `version = "0.1.0"`, edition `2021` or `2024`. Runtime dependencies restricted to pure-Rust `serde = { version = "1", features = ["derive"] }` (plus `thiserror` if desired); zero `wayland*`, `smithay*`, `cosmic*`, `gtk*`, or `x11*` crates anywhere in `Cargo.toml` or `Cargo.lock`.
  2. `src/grid.rs` & `src/lib.rs`:
     - Public types deriving `Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize`: `TileId(pub u64)`, `GroupId(pub u64)`, half-open bottom-left Y-up `Rect { pub x0: i32, pub y0: i32, pub x1: i32, pub y1: i32 }` (`x0 < x1` and `y0 < y1`, with `new`, `width`, `height`, `overlaps`, `contains_rect`, `shifted`), `PixelRect { pub x: i32, pub y: i32, pub width: u32, pub height: u32 }`, `Tile { pub id: TileId, pub rect: Rect, pub group: Option<GroupId> }`, `Edge { Top, Left, Bottom, Right }`, `KeyModEdge { W, A, S, D }` (`to_edge`: `W => Top`, `A => Left`, `S => Bottom`, `D => Right`), `Direction { Up, Down, Left, Right }`, `MoveCause { Placed, Resized, Pushed, Slid, Settled, Moved }`, `Move { pub tile: TileId, pub from: Rect, pub to: Rect, pub cause: MoveCause }`, and `LayoutError { NoFit, Blocked, TileNotFound(TileId), InvalidRect }`.
     - `AspectProfile { SuperUltrawide32x9, Wide21x9, Standard16x9 }` with `AspectProfile::from_dimensions(width_px: u32, height_px: u32) -> Self`:
       - `width_px == 0 || height_px == 0` or `width_px * 10 >= height_px * 26` (`aspect >= 2.6`, e.g. `5120×1440`) => `SuperUltrawide32x9` (`cols = 12`, `rows = 6`, `default_rect = (0, 3, 3, 6)`, `min_span = (2, 2)`, `resize_step = (2, 2)`).
       - `height_px * 19 <= width_px * 10 < height_px * 26` (`1.9 <= aspect < 2.6`, e.g. `3440×1440`) => `Wide21x9` (`cols = 12`, `rows = 6`, `default_rect = (0, 3, 4, 6)`, `min_span = (2, 2)`, `resize_step = (2, 2)`).
       - `width_px * 10 < height_px * 19` (`aspect < 1.9`, e.g. `2560×1440`, `3840×2160`, `2560×1600`) => `Standard16x9` (`cols = 6`, `rows = 6`, `default_rect = (0, 3, 3, 6)`, `min_span = (2, 2)`, `resize_step = (2, 2)`).
     - `ZonePreset { Cockpit, TripleEqual, Dual16x9 }` returning full-height `12×6` preset rects `[(0,0,3,6),(3,0,9,6),(9,0,12,6)]`, `[(0,0,4,6),(4,0,8,6),(8,0,12,6)]`, and `[(0,0,6,6),(6,0,12,6)]`.
     - `pub fn lattice_to_pixels(rect: Rect, cols: i32, rows: i32, usable_x: i32, usable_y: i32, usable_w: u32, usable_h: u32) -> PixelRect`: converts bottom-left Y-up lattice `[x0, x1) × [y0, y1)` to top-left Y-down pixel coordinates `[x0, x1) × [rows - y1, rows - y0)` using monotonic boundary rounding `boundary(u, span, total) = ((u as i64 * total as i64 + (span as i64 / 2)) / span as i64) as i32` (exact `0` at `u = 0` and `total` at `u = span`) so adjacent tiles share exact pixel seams with zero 1 px gaps or overlaps on `5120 / 12`.
  3. `src/slippery.rs`:
     - `pub struct Layout` holding profile dimensions `(cols, rows)`, configurable `default_rect`, `min_span`, and deterministic ordered `Vec<Tile>`. Every mutating operation is pure (`&self -> Result<(Layout, Vec<Move>), LayoutError>`), atomic (commits nothing on error), and enforces postconditions (no pairwise overlaps, all tiles within `(0, 0, cols, rows)`, all tiles `>= min_span`). Also provide `Layout::from_tiles(profile, tiles) -> Result<Self, LayoutError>` and `remove(&self, id: TileId) -> Result<Layout, LayoutError>`.
     - `place(&self, id: TileId) -> Result<(Layout, Vec<Move>), LayoutError>`: rejects duplicate `id` with `Blocked`; tries `default_rect`, then scans integer positions top-row-first (`y = rows - h` down to `0`) and left-to-right (`x = 0` to `cols - w`) at default span, stepping down size ladder to `(2, 2)` before returning `Err(LayoutError::NoFit)`.
     - `resize(&self, id: TileId, edge: Edge, direction: Direction) -> Result<(Layout, Vec<Move>), LayoutError>`: snaps `edge` to the next 2-unit resize-grid line in `direction` (e.g. `3 -> 4 -> 6`), enforces `min_span` (`2×2`) and bounds (`Blocked` otherwise), never moves neighbors when shrinking, and when growing displaces overlapped tiles in strict `TILER_SPEC.md` §4.2 order: (1) cascading push in `direction` if in bounds, (2) else perpendicular sideways slide away from active tile by minimum clearance (tie-breaking toward nearest screen side per §8 #2) with recursive displacement, (3) downward `-y` settle onto `y = 0` or a supporting tile strictly for tiles moved during this operation; returns `Err(LayoutError::Blocked)` if any displaced tile has no valid placement.
     - `move_tile(&self, id: TileId, direction: Direction) -> Result<(Layout, Vec<Move>), LayoutError>` & `edge_jump(&self, id: TileId, direction: Direction) -> Result<(Layout, Vec<Move>), LayoutError>`: implements slot-jump by active tile span with `-delta` opposite-vector cascade (returning `Blocked` if any shifted tile leaves bounds or overlaps the moved active tile, without gravity/settle) and repeated move with clamped final edge step per §4.3–4.4.

Must still work:
  - `components/tycho-tiler/nebulous.component.toml` and `.rocket/components/tycho-tiler.toml` remain valid under `rktb --path . audit --strict`.

Drops: none

Tests:
  - `t1_resize_slide_and_settle` through `t12_move_blocked_at_screen_edge` in `src/slippery.rs`: setup exact `12×6` tile coordinates from `TILER_SPEC.md` §7 T1–T12 -> assert exact resulting tile rectangles or `Err(LayoutError::Blocked | LayoutError::NoFit)`.
  - `adaptive_profiles_and_5120_pixel_seam_exactness` in `src/grid.rs`: pass `5120×1440`, `3440×1440`, and `2560×1440` into `AspectProfile::from_dimensions` and convert contiguous tiles spanning `x = 0..12` on `5120×1440` via `lattice_to_pixels` -> adjacent `x + width` equals next tile's `x` and rightmost edge equals `5120`.
  - `cargo_toml_has_zero_wayland_or_smithay_deps` in `src/lib.rs`: read `Cargo.toml` via `env!("CARGO_MANIFEST_DIR")` -> assert none of `wayland`, `smithay`, `cosmic`, `gtk`, or `winit` appear as dependencies.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-tiler && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct Layout' components/tycho-tiler/src/slippery.rs && grep -qE 'fn t1_resize_slide_and_settle' components/tycho-tiler/src/slippery.rs && grep -qE 'fn t12_move_blocked_at_screen_edge' components/tycho-tiler/src/slippery.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1B: Implement `tycho-tiler` Sticky Tiles, Startup Profile Resolver & Property Tests (`FEAT-0028`, `TASK-0009`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 1B: Extend `components/tycho-tiler` with Sticky Tiles modifier-activated magnetic `snap`, `EdgeBond` coupled seam resizing, deterministic map-order `StartupRule` resolution, and `proptest` layout invariants (`Advances: FEAT-0028, TASK-0009`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-tiler/Cargo.toml
  - components/tycho-tiler/Cargo.lock
  - components/tycho-tiler/src/lib.rs
  - components/tycho-tiler/src/sticky.rs (NEW)
  - components/tycho-tiler/src/profile.rs (NEW)
READ_ONLY_REFS:
  - TILER_SPEC.md:83-96 (Sticky Tiles snap & EdgeBond, Startup Profile)
  - TILER_SPEC.md:116-121 (Crate Rules & Property Test Postconditions)
  - components/tycho-tiler/src/grid.rs:1-200 (Rect, PixelRect, TileId, GroupId, Edge, LayoutError)
  - components/tycho-tiler/src/slippery.rs:1-300 (Layout operations for proptest)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Keep runtime `[dependencies]` strictly free of Wayland, Smithay, Cosmic, GTK, or X11 crates (`proptest` allowed in `[dev-dependencies]` only).

[PRE_GATE]
test -f components/tycho-tiler/src/slippery.rs

[MUTATION_SPEC]
Goal: Complete `tycho-tiler` with floating Sticky Tiles (`snap` + optional `EdgeBond` coupled seam resize), deterministic 0-based map-order `StartupRule` resolution, and `proptest` verification of non-overlap, bounds, atomicity, and determinism (`Advances: FEAT-0028, TASK-0009`).

Contract & Behavior:
  1. `components/tycho-tiler/Cargo.toml` & `src/lib.rs`: Add `proptest = "1"` under `[dev-dependencies]` only, and export `pub mod sticky;` and `pub mod profile;` (re-exporting core Sticky and Startup types at crate root).
  2. `src/sticky.rs` (Sticky Tiles Floating Snap & `EdgeBond` Coupled Resize):
     - `SnapMode { Free, ScreenEdgesOnly, MagneticAll }` (`Free` leaves drag position untouched; `ScreenEdgesOnly` snaps within `<= threshold_px` to screen inner edges; `MagneticAll` — held Sticky modifier — snaps within `<= threshold_px` to screen inner edges, other tiled/floating window outer edges, and active grid pixel lines).
     - `SnapTargets { pub screen_bounds: PixelRect, pub window_rects: Vec<PixelRect>, pub vertical_grid_lines: Vec<i32>, pub horizontal_grid_lines: Vec<i32> }` with helper `SnapTargets::with_lattice_lines(screen_bounds: PixelRect, cols: i32, rows: i32, window_rects: Vec<PixelRect>) -> Self`.
     - `pub fn snap(rect: PixelRect, targets: &SnapTargets, threshold_px: u32, mode: SnapMode) -> PixelRect`: preserves `rect.width` and `rect.height`; per axis independently selects the candidate delta with minimal `|delta| <= threshold_px`, breaking ties deterministically (`screen_bounds` > `window_rects` > `grid_lines`, then smaller coordinate).
     - `FloatingWindow { pub id: TileId, pub rect: PixelRect, pub group: Option<GroupId> }`:
       - `pub fn bond_touching(windows: &mut [FloatingWindow], a: TileId, b: TileId, group: GroupId) -> bool`: assigns shared `group` (merging existing group IDs if one already has a `GroupId`) only when `a` and `b` share an exact collinear seam (`a.right == b.left`, `a.left == b.right`, `a.bottom == b.top`, or `a.top == b.bottom`) with positive orthogonal overlap.
       - `pub fn resize_floating_seam(windows: &[FloatingWindow], id: TileId, edge: Edge, delta_px: i32, min_size: (u32, u32), screen_bounds: PixelRect) -> Result<Vec<FloatingWindow>, LayoutError>`: moves `id`'s `edge` by `delta_px`; if `id` belongs to a `GroupId`, every window in that same `GroupId` sharing that exact pre-resize seam coordinate moves its opposing touching edge by `delta_px` so zero gap/overlap remains along the seam; aborts atomically with `Err(LayoutError::Blocked)` if `id` or any coupled neighbor violates `min_size` or leaves `screen_bounds`, leaving unbonded windows untouched.
  3. `src/profile.rs` (Startup Profile Resolver & Property Suite):
     - `StartupRule { pub app_id: String, pub title_substring: Option<String>, pub rect: Rect, pub workspace: u32, pub command: Option<String> }` and `StartupPlacement { pub rect: Rect, pub workspace: u32 }`.
     - `pub fn resolve_startup(rules: &[StartupRule], app_id: &str, title: Option<&str>, nth_window_of_app: usize) -> Option<StartupPlacement>`: matches exact `app_id` and optional `title_substring` (requires `title.is_some_and(|t| t.contains(sub))` when `Some`) and returns the `nth_window_of_app`-th matching rule's `(rect, workspace)` in slice order.
     - Property tests (`proptest!`) over sequences of `place`, `resize`, `move_tile`, `edge_jump`, and `remove` across `SuperUltrawide32x9`, `Wide21x9`, and `Standard16x9` asserting: zero pairwise overlaps, all rects in bounds and `>= min_span`, failed calls preserve original `Layout`, and repeated execution is deterministic.

Must still work:
  - All `STEP 1A` Slippery Tiles T1–T12 tests, pixel seam rounding tests, and zero-Wayland/Smithay dependency test continue to pass unchanged.

Drops: none

Tests:
  - `sticky_snap_modes_free_screen_and_magnetic`: drag floating `400×300` rect within `12 px` of screen edge, neighbor window edge, and `5120×1440` grid line (`threshold = 16`) -> `Free` keeps exact coords, `ScreenEdgesOnly` snaps only near screen border, `MagneticAll` sticks flush to neighbor edge and grid line with zero overlap.
  - `edge_bond_coupled_seam_resize_and_min_size_block`: bond two touching floating windows at `x = 1280`, resize left window's `Edge::Right` by `+120` -> left widens by `120`, right shrinks from left by `120` preserving `x = 1400` seam while third unbonded window stays unchanged; resizing past `min_size` returns `Err(LayoutError::Blocked)` without partial mutation.
  - `startup_profile_nth_window_map_order`: configure two `app_id = "org.example.Term"` rules on workspaces `1` and `2` -> `nth = 0` resolves first rect, `nth = 1` resolves second rect, `nth = 2` returns `None`.
  - `prop_slippery_sequences_preserve_invariants`: `proptest` running `>= 100` random multi-step operation sequences -> all postconditions and determinism hold.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-tiler && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn snap' components/tycho-tiler/src/sticky.rs && grep -qE 'pub fn resolve_startup' components/tycho-tiler/src/profile.rs && grep -qE 'fn prop_slippery_sequences_preserve_invariants' components/tycho-tiler/src/profile.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1C: Retire `CLAUDE.md`, Bootstrap `tycho-compositor` Package & Implement Layout Bridge + Unix-Socket IPC (`FEAT-0023`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 1C: Fold `CLAUDE.md` rules into `AGENTS.md` and remove `CLAUDE.md`, scaffold `components/tycho-compositor` linking `tycho-tiler` directly, and implement `WorkspaceSet` layout/overflow/fullscreen management plus versioned Unix-socket `IpcServer` (`Advances: FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - CLAUDE.md
  - AGENTS.md
  - README.md
  - components/tycho-compositor/README.md
  - components/tycho-compositor/Cargo.toml (NEW)
  - components/tycho-compositor/Cargo.lock (NEW)
  - components/tycho-compositor/src/lib.rs (NEW)
  - components/tycho-compositor/src/layout_bridge.rs (NEW)
  - components/tycho-compositor/src/ipc.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:10-46 (Core Principles, Principle 7 `tycho-tiler` library carve-out, Compositor Scope)
  - TILER_SPEC.md:97-115 (Fullscreen Policy, Overflow Policy, Compositor Duties)
  - components/tycho-tiler/src/lib.rs:1-120 (public `tycho-tiler` API)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Never create a root `Cargo.toml`. Do not edit `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.tracker/*`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/tycho-tiler/Cargo.toml && test -f components/tycho-tiler/src/sticky.rs

[MUTATION_SPEC]
Goal: Remove `CLAUDE.md` in favor of a self-contained `AGENTS.md`, create the standalone `components/tycho-compositor` package linking `tycho-tiler` as a Rust library, and deliver compositor-side workspace/overflow/fullscreen orchestration (`WorkspaceSet`) plus the versioned newline-delimited JSON Unix-socket IPC server (`TYCHO_COMPOSITOR_SOCK`) (`Advances: FEAT-0023`).

Contract & Behavior:
  1. Governance & documentation alignment (`CLAUDE.md`, `AGENTS.md`, `README.md`, `components/tycho-compositor/README.md`):
     - Delete `CLAUDE.md`.
     - Update `AGENTS.md` (removing `Read CLAUDE.md before making any changes.`) so it self-contains all active project invariants: zero root `Cargo.toml` workspace, `tycho-compositor` permitted to link pure-Rust `tycho-tiler = { path = "../tycho-tiler" }` directly while all separate desktop processes interact strictly via Wayland/D-Bus/IPC/`tycho-control` contracts, `tycho-tiler` zero Wayland/Smithay/Cosmic deps, per-component Rust CI gates (`fmt`, `clippy -D warnings`, `test`), `rktb --path . audit --strict`, `docs/DE_ARCHITECTURE.md` authority + retired components, and phased `neb`/`orrery` rules.
     - Update `README.md` and `components/tycho-compositor/README.md` to reflect `tycho-compositor`'s direct `tycho-tiler` library dependency (with zero root Cargo workspace).
  2. `components/tycho-compositor/Cargo.toml`:
     - Standalone package `name = "tycho-compositor"`, `version = "0.1.0"`, linking `tycho-tiler = { path = "../tycho-tiler" }`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, and `thiserror = "2"` (or `"1"`).
  3. `src/layout_bridge.rs` (`WorkspaceSet`):
     - `OverflowPolicy { NextWorkspace, FloatWindow }` and `WindowMode { Tiled, Floating(PixelRect), Fullscreen { restore: Box<WindowMode> } }` (or non-recursive restore enum `SavedMode { Tiled, Floating(PixelRect) }`).
     - `pub struct WorkspaceSet`: tracks numbered workspaces (`1..=N`), active workspace index (starting at `1`), output logical dimensions + usable area `(usable_x, usable_y, usable_w, usable_h)` (default `5120×1440`), `OverflowPolicy`, `Vec<StartupRule>`, and per-`app_id` map-order count (`nth_window_of_app`).
     - Lone windows are **never** automatically fullscreen (`TILER_SPEC.md` §4.7): mapping a single window on `5120×1440` places it at top-left `3×3` (`1280×720`). Fullscreen applies only on explicit `set_fullscreen(id, true)` or `toggle_fullscreen(id)` (covering full output dimensions and restoring prior tiled/floating geometry on exit).
     - `map_window(&mut self, id: TileId, app_id: &str, title: Option<&str>) -> Vec<(TileId, u32, PixelRect)>`: checks `resolve_startup` first (using and incrementing `nth_window_of_app` for `app_id`); falls back to `Layout::place` on the target/active workspace; on `LayoutError::NoFit` either tries existing workspaces `1..=N` in order and creates trailing workspace `N + 1` (`OverflowPolicy::NextWorkspace`) or places centered as `Floating` (`OverflowPolicy::FloatWindow`).
     - Provides instant-snap geometry methods (`unmap_window`, `set_usable_area`, `switch_workspace`, `resize_active`, `move_active`, `edge_jump_active`, `toggle_floating`, `toggle_fullscreen`, `apply_zone_preset`, `snap_floating_drag`, `resize_floating_seam`) returning immediate `PixelRect` commits.
  4. `src/ipc.rs` (`TYCHO_COMPOSITOR_SOCK` Versioned Unix-Socket Protocol):
     - `pub const IPC_PROTOCOL_VERSION: u32 = 1;`, `pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";`, `pub const MAX_IPC_LINE_BYTES: usize = 65_536;`.
     - `IpcRequest { pub version: u32, pub command: IpcCommand }` with `IpcCommand` variants: `Ping`, `GetState`, `GetWorkspaces`, `GetOutputs`, `SwitchWorkspace { index: u32 }`, `ResizeActive { edge: Edge, direction: Direction }`, `MoveActive { direction: Direction }`, `EdgeJumpActive { direction: Direction }`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset { preset: ZonePreset }`, `SubscribeEvents`, `ExitSession`.
     - `IpcResponse` (`Ok { version: u32, payload: IpcPayload }` and `Error { version: u32, code: String, message: String }`) and `IpcEvent` (`WorkspaceChanged { active: u32 }`, `FocusChanged { window_id: Option<u64>, app_id: Option<String> }`, `OutputsChanged`, `ModifiersChanged { caps_lock: bool, num_lock: bool }`).
     - `pub struct IpcServer`: binds non-blocking `UnixListener` at `socket_path` (removing an existing path only if `UnixStream::connect` refuses connection, never unlinking a regular file or directory, and setting `0o600` socket permissions), polls incoming client requests + broadcasts `IpcEvent`s to subscribers via `poll_once`, rejects `version != 1` with `code = "unsupported_version"`, and rejects frames `> MAX_IPC_LINE_BYTES` with `code = "frame_too_large"` without panicking. Include synchronous client helper `send_ipc_request`.

Must still work:
  - `components/tycho-tiler` remains completely unchanged with zero Wayland/Smithay dependencies.
  - `rktb --path . audit --strict` exits `0` after removing `CLAUDE.md` and adding `components/tycho-compositor/Cargo.toml`.

Drops:
  - Retire `CLAUDE.md` (folding active governance rules into `AGENTS.md`).
  - Drop the cross-component Cargo path-dependency prohibition specifically for `tycho-compositor -> tycho-tiler` so `tycho-compositor` links `tycho-tiler` directly as a Rust library crate (keeping zero root `Cargo.toml` workspace and process/IPC isolation for all other components).

Tests:
  - `claude_md_removed_and_agents_self_contained` in `src/lib.rs`: verify `../../CLAUDE.md` does not exist and `../../AGENTS.md` exists without mentioning `CLAUDE.md`.
  - `lone_window_not_fullscreen_and_overflow_creates_spare_workspace` in `src/layout_bridge.rs`: map 1 window on `5120×1440` -> receives `(0, 0, 1280, 720)` (not fullscreen), toggle fullscreen on/off -> covers `5120×1440` then restores `(0, 0, 1280, 720)`, fill workspace 1 to capacity and map 1 more window -> automatically lands on workspace 2.
  - `ipc_unix_socket_roundtrip_and_guards` in `src/ipc.rs`: bind `IpcServer` in a unique `std::env::temp_dir()` subdirectory, send `Ping`, `GetWorkspaces`, `version = 99`, and an oversized `> 65536`-byte line -> valid commands return `IpcResponse::Ok`, `version = 99` returns `unsupported_version`, oversized frame returns `frame_too_large`, and subscribed client receives `WorkspaceChanged`.

[POST_GATE]
rktb --path . audit --strict && test ! -e CLAUDE.md && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct WorkspaceSet' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'pub struct IpcServer' components/tycho-compositor/src/ipc.rs && grep -qE 'fn claude_md_removed_and_agents_self_contained' components/tycho-compositor/src/lib.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1D: Bootstrap `tycho-compositor` Smithay Core (`xdg-shell`, Headless & Nested `winit` Backends) (`FEAT-0023`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 1D: Add `smithay` Wayland server core (`wl_compositor`, `wl_shm`, `wl_subcompositor`, `wl_seat`, `wl_output`, `wl_data_device_manager`, `xdg-shell`, `zxdg-decoration`, `zxdg-output`, damage tracking) plus `--backend headless` and nested `--backend winit` execution (`Advances: FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/state.rs (NEW)
  - components/tycho-compositor/src/shell.rs (NEW)
  - components/tycho-compositor/src/main.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:32-45 (Compositor Scope: In Scope & Out of Scope)
  - docs/DE_ARCHITECTURE.md:93-106 (Compositor Protocol Matrix Phase 1 rows)
  - components/tycho-compositor/src/layout_bridge.rs:1-260 (WorkspaceSet)
  - components/tycho-compositor/src/ipc.rs:1-260 (IpcServer)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Zero animations, blur shaders, media codecs, or shell chrome in `tycho-compositor`. Do not enable `renderer_pixman` or `libinput`/`libseat` in default Cargo features so container and host default builds succeed without missing `.pc` headers.

[PRE_GATE]
test -f components/tycho-compositor/src/layout_bridge.rs && test -f components/tycho-compositor/src/ipc.rs

[MUTATION_SPEC]
Goal: Turn `tycho-compositor` into a working `smithay` Wayland compositor binary and library advertising core Phase 1 Wayland globals and `xdg-shell` toplevel/popup lifecycle with instant-snap `WorkspaceSet` geometry in both `--backend headless` and nested `--backend winit` modes (`Advances: FEAT-0023`).

Contract & Behavior:
  1. `components/tycho-compositor/Cargo.toml`:
     - Add `smithay` (`0.7`, `default-features = false`, `features = ["wayland_frontend", "desktop"]`), `wayland-server`, `calloop`, `tracing`, and `tracing-subscriber` (plus `wayland-client` / `wayland-protocols` in `[dev-dependencies]` if needed for round-trip tests).
     - Define Cargo features: `default = ["winit-backend"]`, `winit-backend = ["smithay/backend_winit", "smithay/backend_egl", "smithay/renderer_glow"]`, and placeholder `drm-kms = []` (populated in `STEP 1E`).
  2. `src/state.rs` & `src/shell.rs` (`TychoCompositorState` & `smithay` Delegates):
     - `pub struct TychoCompositorState` owning `DisplayHandle`, `Space<Window>`, `PopupManager`, `CompositorState`, `ShmState`, `OutputManagerState` (`with_xdg_output`), `SeatState<Self>` + `Seat<Self>` (keyboard + pointer), `DataDeviceState`, `XdgShellState`, `XdgDecorationState`, `OutputDamageTracker`, `WorkspaceSet`, `Option<IpcServer>`, `running: bool`, and monotonic `TileId` allocation per mapped `ToplevelSurface`.
     - Implement required Smithay handler traits and `delegate_compositor!`, `delegate_shm!`, `delegate_output!`, `delegate_seat!`, `delegate_data_device!`, `delegate_xdg_shell!`, `delegate_xdg_decoration!` macros in `src/shell.rs` (including subsurface commit and buffer/damage propagation).
     - On `new_toplevel`: allocate `TileId`, compute initial `PixelRect` via `WorkspaceSet::map_window` (reading `app_id` / `title` from XDG surface state when available), set pending `ToplevelSurface` size + `Activated` + server-side/borderless decoration mode, call `send_configure()`, and map `Window` into `Space<Window>` at `(rect.x, rect.y)` immediately (**zero animation timers**). On `toplevel_destroyed`, unmap from `Space<Window>` and `WorkspaceSet`.
  3. `src/main.rs` (CLI Entry Point & Backends):
     - Parse CLI flags `--backend <headless|winit|drm>` (default `winit` when `DISPLAY`/`WAYLAND_DISPLAY` is set, else `headless`), `--width <u32>` (default `5120`), `--height <u32>` (default `1440`), `--socket <PATH>`, and `--check-init` (initializes `EventLoop`, `Display`, Wayland listening socket, `Output`, and `IpcServer`, runs one non-blocking dispatch tick, and exits `0`).
     - `--backend headless`: binds Wayland socket (`ListeningSocketSource`) + `IpcServer`, creates virtual `Output` at `--width × --height @ 120_000 mHz`, logs `WAYLAND_DISPLAY` and `TYCHO_COMPOSITOR_SOCK`, and pumps `calloop::EventLoop` until `ExitSession` or signal.
     - `--backend winit` (`#[cfg(feature = "winit-backend")]`): initializes `smithay::backend::winit::init()`, creates output matching window size, handles `WinitEvent::Resized` (updating `Output` + `WorkspaceSet` usable area), `WinitEvent::Redraw` (damage-tracked `GlowRenderer` render + frame callbacks), and `WinitEvent::CloseRequested` -> clean exit.

Must still work:
  - All `STEP 1C` `layout_bridge`, `ipc`, and `claude_md_removed_and_agents_self_contained` tests continue to pass.

Drops: none

Tests:
  - `headless_compositor_advertises_core_and_xdg_globals` in `src/shell.rs`: construct `TychoCompositorState` + `Display` on `5120×1440`, connect an in-process Wayland client (`UnixStream::pair` + `DisplayHandle::insert_client` or listening socket in temp dir) and round-trip `wl_registry` -> confirm `wl_compositor`, `wl_subcompositor`, `wl_shm`, `wl_seat`, `wl_output`, `wl_data_device_manager`, `xdg_wm_base`, `zxdg_output_manager_v1`, and `zxdg_decoration_manager_v1` are all advertised.
  - `check_init_headless_bootstrap_succeeds` in `src/state.rs`: invoke headless initialization helper with temp `XDG_RUNTIME_DIR` / socket path -> binds Wayland + IPC sockets, ticks `EventLoop` once without error, and cleans up cleanly.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct TychoCompositorState' components/tycho-compositor/src/state.rs && grep -qE 'delegate_xdg_shell!' components/tycho-compositor/src/shell.rs && grep -qE 'fn headless_compositor_advertises_core_and_xdg_globals' components/tycho-compositor/src/shell.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1E: Add Multi-Output/HiDPI Config, Unified Input Routing & Feature-Gated DRM/KMS Backend (`FEAT-0023`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 1E: Implement multi-output/HiDPI configuration, zero-animation `FramePacer`, unified `Meta+WASD+Arrow` input/chord routing, and Cargo feature-gated `drm-kms` (`DRM/KMS` + `GBM/EGL` + `libseat` + `libinput` + `udev`) backend (`Advances: FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/output_config.rs (NEW)
  - components/tycho-compositor/src/input.rs (NEW)
  - components/tycho-compositor/src/drm_backend.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:34-40 (Display/Output Management, Unified Input & Seat Routing)
  - TILER_SPEC.md:54-68 (Meta + W/A/S/D + Arrow edge-selection & resize semantics)
  - components/tycho-compositor/src/state.rs:1-240 (TychoCompositorState)
  - components/tycho-compositor/src/ipc.rs:1-260 (IpcEvent::ModifiersChanged)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Keep `drm-kms` out of `default` Cargo features so `cargo clippy/test --workspace` succeeds before `[USER] 1G` installs host `libinput-dev`/`libseat-dev`. Zero animations or interpolation curves.

[PRE_GATE]
test -f components/tycho-compositor/src/state.rs && test -f components/tycho-compositor/src/shell.rs

[MUTATION_SPEC]
Goal: Deliver backend-agnostic multi-output/HiDPI layout, VBlank frame pacing, and unified `Meta+WASD+Arrow` / Sticky-modifier input translation (compiled and unit-tested unconditionally), plus the `#[cfg(feature = "drm-kms")]` Smithay `DRM/KMS + GBM/EGL + libseat + libinput + udev` TTY session backend (`Advances: FEAT-0023`).

Contract & Behavior:
  1. `components/tycho-compositor/Cargo.toml`:
     - Populate optional feature `drm-kms = ["smithay/backend_drm", "smithay/backend_gbm", "smithay/backend_egl", "smithay/backend_udev", "smithay/backend_libinput", "smithay/backend_session_libseat", "smithay/renderer_glow"]` (remaining non-default).
  2. `src/output_config.rs` (Always Compiled — Multi-Output, HiDPI & Frame Pacing):
     - `OutputProfileConfig { pub connector: String, pub physical_px: (u32, u32), pub refresh_mhz: u32, pub scale: f64, pub position: Option<(i32, i32)> }`: rejects non-finite or `<= 0.0` scale with structured error, computes logical size `((w as f64 / scale).round().max(1.0) as u32, (h as f64 / scale).round().max(1.0) as u32)`, resolves `AspectProfile::from_dimensions(logical_w, logical_h)`, and `arrange_outputs(configs) -> Result<Vec<ResolvedOutput>, OutputConfigError>` auto-places `position: None` outputs left-to-right with zero logical overlap while rejecting overlapping explicit positions.
     - `pub struct FramePacer`: computes VBlank period from `refresh_mhz` (clamped `>= 1_000 mHz`), tracks `pending_vblank: bool` and monotonic frame counter, and decides immediate commit vs wait-for-VBlank with **zero** geometry interpolation.
  3. `src/input.rs` (Always Compiled — Unified Input Pipeline & Chord State):
     - `CompositorAction` enum covering `ResizeEdge(Edge, Direction)`, `MoveTile(Direction)`, `EdgeJump(Direction)`, `SwitchWorkspace(u32)`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset(ZonePreset)`, and `ExitSession`.
     - `pub struct InputRouter`: single backend-agnostic state machine accepting key press/release (`Keysym` / keycode + modifier booleans `logo/meta`, `shift`, `ctrl`, `alt`, `caps_lock`, `num_lock`) and pointer motion/button events:
       - Tracks held `W`/`A`/`S`/`D` keys while `Meta` (`logo`) is down: pressing `Up`/`Down`/`Left`/`Right` while `Meta + W/A/S/D` is held emits `CompositorAction::ResizeEdge(edge, dir)` (`W => Top`, `A => Left`, `S => Bottom`, `D => Right`).
       - Without `W/A/S/D` held: `Meta + Arrow` emits `MoveTile(dir)`, `Meta + Shift + Arrow` emits `EdgeJump(dir)`, `Meta + F` emits `ToggleFullscreen`, `Meta + Space` emits `ToggleFloating`, `Meta + 1..=9` emits `SwitchWorkspace(1..=9)`, `Meta + Shift + Q` emits `ExitSession`.
       - Exposes `snap_mode(&self) -> SnapMode`: returns `SnapMode::MagneticAll` when the Sticky modifier (`Meta + Shift` or explicit `sticky_mod_active`) is held during floating drag, else `SnapMode::Free`.
       - Detects `caps_lock` / `num_lock` transitions and returns `Option<IpcEvent::ModifiersChanged>` so OSD/IPC subscribers stay in sync.
  4. `src/drm_backend.rs` (Mode Selection + `#[cfg(feature = "drm-kms")]` Hardware Backend):
     - Always-compiled `DrmModeCandidate { pub size_px: (u32, u32), pub refresh_mhz: u32, pub preferred: bool }` and `pub fn select_best_drm_mode(modes: &[DrmModeCandidate], target_px: Option<(u32, u32)>, target_mhz: Option<u32>) -> Option<DrmModeCandidate>`.
     - Under `#[cfg(feature = "drm-kms")]`: `pub fn run_drm_compositor(...) -> Result<(), DrmBackendError>` initializing `LibSeatSession`, `UdevBackend` primary GPU discovery, `LibinputInputBackend` (handling `SessionEvent::PauseSession` / `ActivateSession`), `DrmDevice` + `GbmDevice` + `EGLDisplay` + `GlowRenderer`, and VBlank callback scheduling via `FramePacer`. Under `#[cfg(not(feature = "drm-kms"))]`, `run_drm_compositor` returns a structured `DrmBackendError::FeatureDisabled` explaining how to build with `--features drm-kms`.

Must still work:
  - Default `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` succeed cleanly without `libinput-dev` or `libseat-dev` installed.

Drops: none

Tests:
  - `multi_output_hidpi_arrangement_and_frame_pacer` in `src/output_config.rs`: arrange primary `DP-1` (`5120×1440@120000mHz`, `scale = 1.0`) + secondary `DP-2` (`3840×2160@60000mHz`, `scale = 2.0`, `position = None`) -> `DP-1` resolves `SuperUltrawide32x9` at `(0, 0, 5120, 1440)` (`8_333_333 ns` period) and `DP-2` resolves `Standard16x9` at `(5120, 0, 1920, 1080)`; `scale = 0.0` returns error.
  - `meta_wasd_arrow_chords_and_caps_lock_events` in `src/input.rs`: drive `InputRouter` with `Meta + W + Up` -> `ResizeEdge(Top, Up)`, release `W` then `Meta + Right` -> `MoveTile(Right)`, `Meta + Shift + Right` -> `EdgeJump(Right)`, floating drag modifier check -> `SnapMode::MagneticAll`, and `caps_lock` flip -> emits `IpcEvent::ModifiersChanged { caps_lock: true, .. }`.
  - `drm_mode_selection_prefers_requested_5120x1440_120hz` in `src/drm_backend.rs`: pass multiple `DrmModeCandidate` entries -> selects exact `5120×1440@120000` over `60000` fallback, and falls back to `preferred = true` when no target is requested.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE '^drm-kms\s*=' components/tycho-compositor/Cargo.toml && grep -qE 'pub struct FramePacer' components/tycho-compositor/src/output_config.rs && grep -qE 'pub struct InputRouter' components/tycho-compositor/src/input.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1F: Add `zwlr_layer_shell_v1` Exclusive Zones & Wire Live `tycho-tiler` Instant-Snap Loop (`FEAT-0023`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 1F: Register `zwlr_layer_shell_v1` (`Background`, `Bottom`, `Top`, `Overlay` + exclusive zones) in `tycho-compositor` and wire `InputRouter`, Sticky pointer drag/resize, and live `TYCHO_COMPOSITOR_SOCK` commands into instant-snap `WorkspaceSet` commits (`Advances: FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/shell.rs
  - components/tycho-compositor/src/main.rs
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:96-106 (Shell layers `zwlr_layer_shell_v1` & Compositor IPC rows)
  - components/tycho-compositor/src/layout_bridge.rs:1-280 (WorkspaceSet usable area & instant-snap actions)
  - components/tycho-compositor/src/input.rs:1-240 (InputRouter & CompositorAction)
  - components/tycho-compositor/src/ipc.rs:1-280 (IpcServer, IpcCommand, IpcEvent)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Zero layout animations, zero shell widget UI inside the compositor, and zero edits to `components/tycho-tiler/*`.

[PRE_GATE]
test -f components/tycho-compositor/src/input.rs && test -f components/tycho-compositor/src/output_config.rs

[MUTATION_SPEC]
Goal: Complete Phase 1 `tycho-compositor` integration by adding `zwlr_layer_shell_v1` layer surfaces with automatic usable-area exclusive-zone recalculation and wiring keyboard `InputRouter` chords, floating Sticky pointer snap/`EdgeBond` resize, and live `TYCHO_COMPOSITOR_SOCK` IPC requests/events to instant-snap `tycho-tiler` commits (`Advances: FEAT-0023`).

Contract & Behavior:
  1. `src/shell.rs` & `src/state.rs` (`zwlr_layer_shell_v1` & Exclusive Zone Re-Snap):
     - Add `WlrLayerShellState` to `TychoCompositorState` and implement `WlrLayerShellHandler` + `delegate_layer_shell!(TychoCompositorState)` in `src/shell.rs` supporting `Layer::Background`, `Layer::Bottom`, `Layer::Top`, and `Layer::Overlay`.
     - Whenever a layer surface maps, commits updated anchor/size/`exclusive_zone`, or unmaps on an `Output`: call `layer_map_for_output(&output).arrange()`, read `non_exclusive_zone()`, update `WorkspaceSet::set_usable_area`, and immediately commit updated `PixelRect` positions and `ToplevelSurface` pending sizes to all tiled windows on that output (**zero animation frames**).
     - Honor `KeyboardInteractivity::Exclusive` on `Overlay` and `Top` layer surfaces when assigning keyboard focus so future `launcher` and `lock` surfaces receive keys cleanly.
  2. `src/state.rs` & `src/main.rs` (Unified Action Dispatcher, Sticky Pointer Drag & Live IPC):
     - Own `InputRouter` on `TychoCompositorState` and expose `pub fn apply_action(&mut self, action: CompositorAction) -> Vec<(TileId, u32, PixelRect)>` shared by both `winit`/`drm` input handlers and `IpcServer` command dispatch (`ResizeActive`, `MoveActive`, `EdgeJumpActive`, `SwitchWorkspace`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset`, `ExitSession`).
     - Every geometry-changing action updates `Space<Window>` element locations + `ToplevelSurface` pending size configures immediately and broadcasts `IpcEvent::WorkspaceChanged` / `FocusChanged` to subscribed IPC clients; `ExitSession` sets `running = false` for clean loop termination.
     - Provide pointer floating move/resize helpers on `TychoCompositorState` calling `WorkspaceSet::snap_floating_drag` with `self.input_router.snap_mode()` (`MagneticAll` when Sticky modifier held, `Free` otherwise) and `WorkspaceSet::resize_floating_seam` for `EdgeBond`-grouped floating windows.
     - Wire `IpcServer::poll_once` into the `calloop` event loop in `src/main.rs` (`headless`, `winit`, and `drm` runners) so external clients can query live workspaces/outputs/focus and dispatch actions over `TYCHO_COMPOSITOR_SOCK`.

Must still work:
  - All `STEP 1C`–`1E` unit and Wayland global tests pass unchanged; `--check-init` still exits `0`.

Drops: none

Tests:
  - `layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles` in `src/shell.rs`: verify `zwlr_layer_shell_v1` global is advertised to a Wayland client on `5120×1440`, apply a top `32 px` exclusive zone (`usable = (0, 32, 5120, 1408)`), confirm a mapped top-left `3×3` window instantly snaps from `(0, 0, 1280, 720)` to `(0, 32, 1280, 704)` with zero overlap into `y = 0..32`, and restores `(0, 0, 1280, 720)` when the exclusive zone clears.
  - `live_keybind_and_ipc_resize_commit_instant_snap` in `src/state.rs`: map 3 windows matching `TILER_SPEC.md` T1 (`a`, `b`, `c`) on `5120×1440`, trigger `Meta + W + Up` through `InputRouter` -> `apply_action` AND query/dispatch via `IpcServer` -> verify all 3 windows immediately settle to T1 pixel coordinates (`a` `(0, 720, 1707, 720)` / bottom-left `(0,0,4,4)` mapped to `5120×1440` Y-down) and subscribed IPC client receives `WorkspaceChanged`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'delegate_layer_shell!' components/tycho-compositor/src/shell.rs && grep -qE 'fn layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles' components/tycho-compositor/src/shell.rs && grep -qE 'fn live_keybind_and_ipc_resize_commit_instant_snap' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 1G: Install Host DRM/Seat/Input Dev Headers & Run `--all-features` Verification (`FEAT-0023`)

* **Operator Action (`manual`, after `STEP 1F`):**
  1. Install missing host C headers required by `smithay`'s `drm-kms` feature (`libinput`, `libseat`, `libdisplay-info`):
     ```bash
     sudo apt install -y libinput-dev libseat-dev libdisplay-info-dev
     ```
  2. Run full-feature `tycho-compositor` CI gates (compiling and testing `#[cfg(feature = "drm-kms")]` hardware FFI glue):
     ```bash
     cd /srv/devshare/Project-Tycho/components/tycho-compositor
     cargo fmt --all -- --check
     cargo clippy --workspace --all-targets --all-features -- -D warnings
     cargo test --workspace --all-features
     ```
  3. Optional nested `winit` smoke run inside active Wayland session:
     ```bash
     cargo run --manifest-path /srv/devshare/Project-Tycho/components/tycho-compositor/Cargo.toml -- --backend winit --width 1920 --height 1080
     ```
