# Phase 2-2 review

Range: `9b109a9a027fa19969068f98c023149094501940..fd2ed7f4ab7fdb29d594c93d503f98950ac30147`

## Independent pass

### Findings

1. **`on_demand_layer_focus` is not cleared when IPC `FocusWindow` or window-targeting actions target the already-focused workspace window**
   - **Location:** `components/tycho-compositor/src/state.rs:1458-1486` (`poll_ipc`), `components/tycho-compositor/src/state.rs:708-714` (`apply_action`)
   - **Class:** `new defect`
   - **Trigger:** Workspace 1 has focused window `tile1` (`workspaces.focused_window() == Some(tile1)`). The user clicks an `OnDemand` layer surface, setting `self.on_demand_layer_focus = Some(layer)` while `workspaces.focused_window()` remains `Some(tile1)`. Next, either (a) an IPC client sends `IpcCommand::FocusWindow { window_id: tile1.0 }`, or (b) the user invokes a same-window compositor action such as `ToggleFullscreen` or `ToggleFloating` via `apply_action`.
   - **Effect:** Because `self.workspaces.focused_window() == prev_focused` and `active_workspace == prev_workspace`, both `focus_changed` and `workspace_changed` evaluate to `false`. `self.on_demand_layer_focus` is left set and (in `poll_ipc`) `refresh_keyboard_focus()` is never called, leaving keyboard focus stuck on the `OnDemand` layer and `tile1` unactivated even though `FocusWindow` returned `Ok(Ack)` (or `tile1` just entered fullscreen). In contrast, `handle_pointer_button` (`state.rs:1042`) and `handle_touch_down` (`state.rs:1128`) unconditionally clear `on_demand_layer_focus` and call `refresh_keyboard_focus()` when targeting an already-focused Space window.

2. **`zwp_virtual_keyboard_v1.keymap` resets seat XKB state without resynchronizing `input_router` modifiers**
   - **Location:** `components/tycho-compositor/src/virtual_input.rs:203-207`
   - **Class:** `new defect`
   - **Trigger:** Non-zero modifier state is active in both the seat XKB state and `state.input_router` (for example, `logo == true` or `caps_lock == true` from prior input). A virtual keyboard client uploads a valid XKB v1 keymap via `zwp_virtual_keyboard_v1.keymap`.
   - **Effect:** `keyboard.set_keymap_from_string(state, keymap_text)` installs a fresh XKB keymap and zeroed `xkb::State` on the seat, but `state.input_router.modifiers()` retains the stale pre-keymap modifier flags (and no `IpcEvent::ModifiersChanged` is broadcast if `caps_lock`/`num_lock` reset). Until a subsequent key or `vk.modifiers` event arrives, pointer operations checking `self.input_router.modifiers().logo` (e.g., `handle_pointer_button` at `state.rs:1058`) treat Meta as still held and can initiate unintended floating drags, while IPC subscribers observe stale lock state.

3. **`floating_z_order` omits windows promoted to `Floating` via `ToggleFloating` or focused via `apply_action`**
   - **Location:** `components/tycho-compositor/src/state.rs:671-735` (`apply_action`), `components/tycho-compositor/src/state.rs:1466-1476` (`poll_ipc`)
   - **Class:** `old bug`
   - **Trigger:** Workspace has two floating windows `float_a`, `float_b` (`floating_z_order = [float_a, float_b]`) and a tiled window `tiled_c`. User focuses `tiled_c`, invokes `ToggleFloating` (via keybind or IPC `ToggleFloatingActive`), and then focuses a tiled window `tiled_d`.
   - **Effect:** Neither `apply_action` nor `poll_ipc` (where `focus_changed` is `false` during `ToggleFloatingActive`) appends `tiled_c` to `floating_z_order`. While `tiled_c` is focused it sorts above `float_a`/`float_b` due to `is_focused == true` (`state.rs:470-476`), but once focus moves away its `float_rank` is `None < Some(0)`, causing `tiled_c` to drop abruptly underneath all other floating windows.

4. **Software screencopy drops position offsets of bufferless intermediate subsurfaces**
   - **Location:** `components/tycho-compositor/src/capture.rs:566-573` (`composite_surface_tree_software`)
   - **Class:** `new defect`
   - **Trigger:** A parent surface owns a positioned child `wl_subsurface` (`set_position(dx, dy)`) that has no attached buffer (`RendererSurfaceState::view()` is `None`), which in turn owns a grandchild `wl_subsurface` with an attached SHM buffer.
   - **Effect:** The `with_surface_tree_upward` pre-order closure accumulates `view.offset` only when `guard.view()` is `Some`, ignoring `SubsurfaceCachedState::location` for bufferless intermediate subsurfaces. Grandchild surfaces composite at `(0, 0)` relative to the parent instead of `(dx, dy)`.

5. **Virtual keyboard modifier test does not exercise non-zero layout `group` or `mods_latched`**
   - **Location:** `components/tycho-compositor/src/virtual_input.rs:564-636`
   - **Class:** `test defect`
   - **Trigger:** `virtual_keyboard_keymap_modifiers_no_keymap_and_pointer_axis_timestamp` compiles a two-layout keymap (`"us,de"`) but invokes `vk.modifiers(logo_mask, 0, caps_lock_mask, 0)` with `mods_latched = 0` and `group = 0`.
   - **Effect:** Layout group selection/clamping (`effective_group` at `state.rs:845-859`, `880`) and latched modifier propagation are unverified by tests.

### Traced & verified clean
- All 7 changed files in `components/tycho-compositor/src/` (`capture.rs`, `drm_backend.rs`, `ipc.rs`, `main.rs`, `shell.rs`, `state.rs`, `virtual_input.rs`) read in full across every diff hunk.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, and `XDG_RUNTIME_DIR=/tmp cargo test --workspace` + `--all-features` all passed (35/35 unit tests).
- Zero existing assertions loosened or deleted; zero sensitive data found in diffs.
- Verified `suppressed_pointer_buttons` chord + cancelled-drag tracking, `copy_with_damage` vs immediate `copy()` gating, `DrmScanoutTracker::screencopy_dispatch` VT-pause gating, `sync_active_workspace_space` z-order reapplication, and `PendingAxisFrame` timestamp preservation after `axis_source`.

### Not checked
- Live hardware/compositor execution of `GlowRenderer` (`run_winit`, `run_drm_compositor`, GPU `ExportMem::copy_framebuffer` / `mapping.flipped()` orientation for sub-region SHM and DMA-BUF blits, and real KMS VBlank / VT pause-resume cycles) was not executed in this headless sandbox environment.

<!-- SEALED: Independent pass locked -->


## Contract pass

### Step-by-step contract verification (Phase 2.1: STEP 2F–2I)
- **STEP 2F (`TASK-0059`, closed, `90d4ae0` — `BUG-0028`, `BUG-0032`, `BUG-0035`):** All contract items met (`--no-default-features` clippy clean with zero `#[allow(dead_code)]`, `dmabuf_formats` tracking + v3 `linux_dmabuf` gating + `TextureMapping::flipped()` row flip, `with_surface_tree_upward` + `view.offset` + `PopupManager::popups_for_surface`, strengthened round-trip + subsurface/popup tests).
- **STEP 2G (`TASK-0060`, closed, `94056c4` — `BUG-0029`):** All contract items met (immediate `copy()` decoupled from `request_redraw()`, real `render_damage` in `run_winit`, `DrmScanoutTracker::screencopy_dispatch` + `render_and_queue_flip() -> bool` + DRM loop gating, both new tests passing).
- **STEP 2H (`TASK-0061`, closed, `d77b379` — `BUG-0030`, `BUG-0033`, `BUG-0034`):** Deferred once (`4576c33`, `.phased/deferred/2H.md`) due to missing `IpcCommand::FocusWindow` (`TASK-0063`), restaged cleanly via `phase-issue` (`5943bec`), then passed. All contract items met (`on_demand_layer_focus` persistence, `IpcCommand::FocusWindow`, `reapply_active_workspace_z_order()` in `sync_active_workspace_space` + `poll_ipc` floating raise, per-button `suppressed_pointer_buttons`, all 3 new tests passing). Minor unrequested improvement: `space.raise_element(&window, true)` changed to `false` (`state.rs:1051, 1137`), preventing premature `Activated` configure before `refresh_keyboard_focus()`.
- **STEP 2I (`TASK-0062`, closed, `c011fc9` — `BUG-0031`, `BUG-0036`, `TASK-0058`):** Cascade-deferred once on `PRE_GATE` (`fcd7714`, `.phased/deferred/2I.md`) while `STEP 2H` was deferred, restaged with `STEP 2H` (`5943bec`), then passed. All contract items met (real XKB keymap parsing/validation + `Error::NoKeymap`, `apply_virtual_keyboard_modifiers` into seat XKB + focused client + `InputRouter`, `PendingAxisFrame` `has_timestamp` preservation after `AxisSource`, updated existing test + new round-trip test).
- **Manual gate (`[USER] 1G`):** Remains in `### Up Next` for operator interactive nested `winit` smoke verification.
- **Amendments:** None (`.phased/amendments/` absent).

### Nebulous lifecycle stage check
- `.tracker/project.toml` `active_phase = "production"` matches `STEPPED_IMPLEMENTATION_PLAN.md` (`**Nebulous stage:** production`).
- No git tags exist (`git tag -l` empty), and Phase 2B / Phase 3 / Phase 4 core implementation remains ahead. **No stage transition proposed.**

### Rocket Bench hierarchy check
- `.rocket/` was unchanged during Phase 2.1.
- `rktb --path . audit --strict` exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Origin assignment for independent findings
- **Finding 1** (`on_demand_layer_focus` not cleared on same-window `IpcCommand::FocusWindow` / `apply_action`): **`plan`** (STEP 2H Contract #1 specified clearing only on workspace or `focused_window()` change).
- **Finding 2** (`zwp_virtual_keyboard_v1.keymap` resets XKB without resyncing `input_router.modifiers()`): **`coder`** (unaddressed side effect of `set_keymap_from_string` in STEP 2I).
- **Finding 3** (`floating_z_order` omits windows promoted via `ToggleFloating` or focused via `apply_action`): **`pre-existing`** (sibling gap alongside STEP 2H's `poll_ipc` update).
- **Finding 4** (Software screencopy drops offsets of bufferless intermediate subsurfaces): **`plan`** (STEP 2F Contract #3 specified reading `view.offset` in both closures).
- **Finding 5** (Virtual keyboard modifier test omits non-zero `group` and `mods_latched`): **`plan`** (STEP 2I Tests section specified `vk.modifiers(logo_mask, 0, caps_lock_mask, 0)`).

### Phase-staging failure root-cause analysis (repo infrastructure)
1. **Missing `scripts/phased-step.sh` (and `scripts/neon-dispatch`) — primary cause:** Step 2 of `adopt.md` was skipped during `STEP 0A` (`scripts/` contains only `measure-baseline.sh`). Step execution (`start`/`check`/`commit`/`defer`) still worked because `.orrery/mcp/servers.toml` invokes the compiled Rust binary `orrery-phased-gate`, masking the missing script — but `phase-plan` relies on `scripts/phased-step.sh new-phase` to rotate `.git/phased/log` and generate `.orrery/phase.toml`. Consequently, `.orrery/phase.toml` has never existed (`git log --all -- .orrery/phase.toml` is empty), `.git/phased/log` has accumulated 35 unrotated entries across Phases 0–2.1, and Orrery always falls back to whole-plan mode (all 26 steps `0A..2I`, omitting per-phase `[[queue]]` boundaries and `[USER]` rows like `[USER] 1G`).
2. **Decimal phase ID regex truncation (`phased-step.sh:256`):** Even once installed from `~/.gemini/config/skills/phased-workflow/scripts/phased-step.sh`, `sed -nE 's/^\*\*Phase goal \(Phase ([A-Za-z0-9]+)\b.*/\1/p'` truncates `Phase 2.1` to `2` instead of capturing `2.1` (`[A-Za-z0-9._-]+`).
3. **Stale `.tracker/project.toml` `[[components.registry]]`:** `.tracker/project.toml` still lists the retired Nov 23 components (`river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`, `osd-notifications`) and omits `tycho-compositor`, `greeter`, `audio-media`, `notifications`, and `osd`. As a result, `neb plan import` fails to match `components/tycho-compositor/...` and files Phase 2.1 step tasks into `inbox` (`TASK-0059`, `TASK-0061`, `TASK-0062`) or `desktop` (`TASK-0060`) instead of `tycho-compositor`.

## Finding Triage Cards (pre-filing — zero `neb` mutations)

> Duplicate check: verified against all open/pending items in `.tracker/phases/production/` and `.tracker/phases/backlog/` — zero duplicates.

### Card 1 — Clear `on_demand_layer_focus` when `FocusWindow` or window-targeting actions target the already-focused window
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:708-714`, `components/tycho-compositor/src/state.rs:1458-1486`
- **Impact:** Runtime: if an `OnDemand` layer holds keyboard focus while `tile1` is already `workspaces.focused_window()`, `IpcCommand::FocusWindow { window_id: tile1.0 }` returns `Ok(Ack)` without restoring keyboard focus or `Activated` state, and `ToggleFullscreen` on `tile1` leaves keyboard input trapped on the obscured layer.
- **Fix sketch:** Have `IpcServer::poll_once` report when `FocusWindow` succeeded (or track an explicit focus-request flag) and clear `self.on_demand_layer_focus = None` + call `refresh_keyboard_focus()` unconditionally on `FocusWindow` and window-mutating `apply_action` calls (`ToggleFullscreen`/`ToggleFloating`). Blast radius: `components/tycho-compositor/src/{ipc,state}.rs`.
- **Recommended disposition:** `[next-phase]` — fold into Phase 2B (which already modifies `state.rs`/`ipc.rs` for session-lock & IPC extensions) rather than spawning a second fix sub-phase.

### Card 2 — Resync `input_router.modifiers()` after `zwp_virtual_keyboard_v1.keymap` replaces seat XKB state
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/virtual_input.rs:203-207`
- **Impact:** Runtime: uploading a valid virtual keymap while `logo`/`caps_lock`/`num_lock` is active resets XKB state to zero while `input_router.modifiers()` stays stale until the next key/modifier event, risking phantom `Meta + BTN_LEFT` floating drags or stale lock events.
- **Fix sketch:** After `keyboard.set_keymap_from_string(...)` succeeds, call `state.input_router.update_modifiers(ModifierState::default())` and broadcast any resulting `IpcEvent`. Blast radius: `components/tycho-compositor/src/virtual_input.rs` (5 lines).
- **Recommended disposition:** `[backlog]` — low-frequency edge case, zero regression; keeps Phase 2B focused per the 1-fix-sub-phase guardrail (or pull into Phase 2B if preferred).

### Card 3 — Update `floating_z_order` when toggling a window to `Floating` or focusing floating windows via `apply_action`
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:671-735`, `components/tycho-compositor/src/state.rs:1466-1476`
- **Impact:** Runtime: toggling a tiled window to floating and then focusing another tiled window drops the newly floated window (`float_rank == None`) beneath older floating windows (`Some(i)`).
- **Fix sketch:** Extract a helper `promote_floating_z_order(tile_id)` and call it whenever a window enters `WindowMode::Floating` or becomes focused in `apply_action`/`poll_ipc`. Blast radius: `components/tycho-compositor/src/state.rs`.
- **Recommended disposition:** `[backlog]` — pre-existing low-severity z-order quirk.

### Card 4 — Preserve `SubsurfaceCachedState::location` for bufferless intermediate subsurfaces in software screencopy
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:566-573`
- **Impact:** Runtime (headless/software screencopy only): grandchild `wl_subsurface`s under a positioned bufferless container subsurface render at `(0, 0)` relative to parent instead of the container's offset. GPU (`GlowRenderer`) capture is unaffected.
- **Fix sketch:** Read `SubsurfaceCachedState::location` as fallback in the pre-order closure when `guard.view()` is `None`. Blast radius: `components/tycho-compositor/src/capture.rs`.
- **Recommended disposition:** `[backlog]` — narrow headless-only edge case.

### Card 5 — Exercise non-zero layout `group` and `mods_latched` in virtual keyboard modifier test
- **Class:** `test defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/virtual_input.rs:564-636`
- **Impact:** `synthetic/test-only` — layout group switching (`"us,de"` layout index `1`) and latched modifiers are untested.
- **Fix sketch:** Add assertions for `group = 1` and non-zero `mods_latched` in `virtual_keyboard_keymap_modifiers_no_keymap_and_pointer_axis_timestamp`. Blast radius: `components/tycho-compositor/src/virtual_input.rs` (tests only).
- **Recommended disposition:** `[backlog]` — test-only coverage gap.

### Card 6 — Repair `Project-Tycho` phase-staging infrastructure (`scripts/phased-step.sh`, `.orrery/phase.toml`, `.tracker/project.toml` component registry)
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `desktop` — `scripts/` (missing `phased-step.sh` & `neon-dispatch`), `.orrery/phase.toml` (missing), `.tracker/project.toml:52-480` (stale `[[components.registry]]`)
- **Impact:** Workflow/tooling: every `phase-plan` omits `.orrery/phase.toml` generation and `.git/phased/log` rotation (forcing Orrery into whole-plan fallback across all 26 steps without `[USER]` queue gates), and `neb plan import` misroutes `tycho-compositor` tasks to `inbox`/`desktop`.
- **Fix sketch:** Install `scripts/phased-step.sh` (with decimal phase regex `[A-Za-z0-9._-]+`) + `scripts/neon-dispatch` from `~/.gemini/config/skills/phased-workflow/scripts/`, and reconcile `.tracker/project.toml` `[[components.registry]]` to the 22 active D1–D6 components. Blast radius: `scripts/phased-step.sh` (NEW), `scripts/neon-dispatch` (NEW), `.tracker/project.toml` (via `neb`).
- **Recommended disposition:** `[next-phase]` — prerequisite before staging Phase 2B (or apply directly upon operator approval).

## Handoff

- **Verdict:** PASS (Phase 2.1, `9b109a9..fd2ed7f`, STEP 2F–2I complete; 35/35 tests, fmt/clippy across `--no-default-features`/`default`/`--all-features`, and `rktb audit --strict` green). Live GPU/KMS execution unchecked in headless CI (`[USER] 1G` remains pending).
- **Nebulous stage:** `production` (unchanged; no transition proposed).
- **Closed items:** `BUG-0028`–`BUG-0036`, `TASK-0058`, `TASK-0063` (`FEAT-0023` open pending `[USER] 1G`; `FEAT-0024` open pending Phase 2B).
- **Next-phase (`production`, pending — fold into Phase 2B; no Phase 2.2 fix sub-phase):**
  - `TASK-0064` (`high`, `desktop`): Repair phase-staging infrastructure — install `scripts/phased-step.sh` (with decimal phase regex `[A-Za-z0-9._-]+`) + `scripts/neon-dispatch`, rotate `.git/phased/log`, and refresh `.tracker/project.toml` `[[components.registry]]` to the 22 D1–D6 components so `neb plan import` routes `tycho-compositor` tasks properly and `new-phase` writes `.orrery/phase.toml`.
  - `BUG-0037` (`medium`, `tycho-compositor`): Clear `on_demand_layer_focus` and call `refresh_keyboard_focus()` when IPC `FocusWindow` or window-targeting `apply_action` targets the already-focused window.
- **Backlog (`backlog`, pending):**
  - `BUG-0038` (`medium`, `tycho-compositor`): Resync `input_router.modifiers()` after `zwp_virtual_keyboard_v1.keymap` replaces seat XKB state.
  - `BUG-0039` (`low`, `tycho-compositor`): Update `floating_z_order` on `ToggleFloating` and `apply_action` focus changes.
  - `BUG-0040` (`low`, `tycho-compositor`): Preserve `SubsurfaceCachedState::location` for bufferless intermediate subsurfaces in software screencopy.
  - `TASK-0065` (`low`, `tycho-compositor`): Exercise non-zero layout `group` and `mods_latched` in virtual keyboard modifier test.
- **Deferred steps to re-split:** None (`STEP 2H`/`2I` restaged and passed).
- **Next action:** Complete `TASK-0064` before/during Phase 2B staging so `scripts/phased-step.sh new-phase` generates `.orrery/phase.toml` cleanly for Phase 2B (`ext-session-lock-v1`, `ext-idle-notify-v1`, data-control, optional XWayland).
