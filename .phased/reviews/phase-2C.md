# Phase 2C review

**Range:** `6cd87af98e288f69752a5f26b81c2123194dd3bb..ea55817702adabbc9b79f4158a18ac45d94ad045`

## Independent pass

### Traced scope
- Read every diff hunk in full across all 9 changed files in `components/tycho-compositor/`:
  - `Cargo.toml`, `Cargo.lock`
  - `src/drm_backend.rs`, `src/main.rs`
  - `src/input.rs`, `src/layout_bridge.rs`
  - `src/session.rs`, `src/state.rs`, `src/xwayland_bridge.rs`
- Verified `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, and `cargo test --workspace --all-features` (47/48 passed in sandbox; `xwayland_managed_floating_override_redirect_and_disconnect_lifecycle` failed inside sandbox because XWayland could not bind an X11 socket).
- Traced Smithay 0.7.0 internals (`DefaultGrab`, `ClickGrab`, `PointerHandle::unset_grab`, `TouchInternal::cancel`/`frame`/`down`, `Window::PartialEq`/`new_x11_window`/`on_commit`) against every changed code path.
- Confirmed zero sensitive data (real hosts, IPs, emails, tokens, client names, internal paths) introduced and zero existing test assertions weakened or removed.

### Findings

1. **Active pointer `ClickGrab` is not cancelled on session lock/unlock/dead-locker cleanup — unlocked desktop app continues receiving pointer events while locked**
   - **Location:** `components/tycho-compositor/src/state.rs:449-472` (`clear_session_lock_interrupted_state`); test gap in `components/tycho-compositor/src/session.rs:1342-1391`
   - **Class:** `new defect`
   - **Trigger:** User presses and holds a normal (non-`Meta`) pointer button over an unlocked desktop client — which causes Smithay's `DefaultGrab::button` to install `ClickGrab { start_data: { focus: Some(app_surface), .. } }` — and `ext-session-lock-v1` locks the session before the button is released (or similarly on `unlock()` while a button is held on a live lock surface).
   - **Effect:** `clear_session_lock_interrupted_state()` calls `pointer.motion(self, None, ...)` without first calling `pointer.unset_grab(self, serial, 0)`. Smithay's `ClickGrab::motion` ignores the supplied `focus: None` argument and re-forwards `self.start_data.focus.clone()`, so `pointer.current_focus()` remains pinned to the unlocked app, `wl_pointer.leave` is never sent, and pointer motion, button presses/releases, and axis events while locked continue leaking to the unlocked desktop client behind the lock screen (and cannot enter the `LockSurface` until all buttons are released). The new test in `session.rs:1342-1365` only pressed `Meta + BTN_LEFT` (which was suppressed prior to `pointer.button(...)`, so `ClickGrab` was never installed).

2. **`ActiveTouchCancelGrab::cancel` emits duplicate `wl_touch.cancel` events on multi-touch or pre-frame cancellation**
   - **Location:** `components/tycho-compositor/src/state.rs:154-176` (`ActiveTouchCancelGrab::cancel`) and `components/tycho-compositor/src/state.rs:474-494` (`cancel_active_touch_contacts`)
   - **Class:** `new defect`
   - **Trigger:** (a) Two or more active touch slots are held on the same surface (or two surfaces belonging to the same Wayland client) when session lock or `handle_touch_cancel()` runs; OR (b) even a single touch contact is cancelled before `handle_touch_frame()` has been dispatched for its latest `down`/`motion` event.
   - **Effect:** In (a), the loop calls `<WlSurface as TouchTarget>::cancel(&surface, &seat, data, seq)` once per slot, emitting `N` `wl_touch.cancel` events to the same client instead of a single cancellation per client touch session. In (b), Smithay's `TouchInternal::cancel` sees `state.current < state.pending` and emits `wl_touch.cancel` inside `handle.cancel(data, seq)`, and then the loop unconditionally calls `<WlSurface as TouchTarget>::cancel(...)` again — emitting `2` (or up to `2 * N`) `wl_touch.cancel` events for one cancelled gesture.

3. **`cleanup_xwayland_state()` (and sibling `unmap_x11_window()` / `unmap_toplevel()`) discards `WorkspaceSet::unmap_window` layout commits, leaving surviving tiled windows stuck at stale dimensions**
   - **Location:** `components/tycho-compositor/src/xwayland_bridge.rs:325-328` (`cleanup_xwayland_state`); pre-existing siblings at `components/tycho-compositor/src/xwayland_bridge.rs:285` (`unmap_x11_window`) and `components/tycho-compositor/src/state.rs:755` (`unmap_toplevel`)
   - **Class:** `new defect` (with `old bug` siblings)
   - **Trigger:** A Wayland `xdg_toplevel` and an X11 window are tiled side-by-side on the same workspace; XWayland disconnects or crashes (`XwmHandler::disconnected` / `XWaylandEvent::Error`), triggering `cleanup_xwayland_state()`.
   - **Effect:** `self.workspaces.unmap_window(tile_id)` expands the surviving Wayland window's rect in `WorkspaceSet` and returns layout commits, which `cleanup_xwayland_state()` discards (`let _ = ...`). The subsequent `sync_active_workspace_space()` only repositions `Space` element origins `(x, y)` without calling `apply_window_rect()` / `toplevel.send_configure()`, so surviving Wayland clients never receive their expanded size configure and remain rendered at their pre-disconnect half-width (potentially shifted to `(0, 0)` leaving blank dead space). The E2E test in `xwayland_bridge.rs:1066-1086` only mapped an X11 window with no co-tiled Wayland window present.

4. **Re-mapping an already-tracked X11 window (managed or override-redirect) leaks an orphaned `Window` in `Space`**
   - **Location:** `components/tycho-compositor/src/xwayland_bridge.rs:184-186` (`map_managed_x11_window`) and `components/tycho-compositor/src/xwayland_bridge.rs:383-388` (`mapped_override_redirect_window`)
   - **Class:** `new defect`
   - **Trigger:** `map_window_request` arrives for an `x11_id` already present in `self.x11_window_to_tile`, or `mapped_override_redirect_window` arrives for an `x11_id` already present in `self.xwayland_runtime.override_redirect_windows`.
   - **Effect:** Smithay's `Window::new_x11_window(x11)` assigns a fresh monotonic `window_id` and `PartialEq for Window` compares `self.0.id == other.0.id`. Overwriting `self.tile_to_window.insert(existing_tile_id, window)` or `self.xwayland_runtime.override_redirect_windows.insert(x11_id, desktop_window)` drops the previous `Window` without calling `self.space.unmap_elem(&old_window)`. Because the underlying `X11Surface` remains alive, `space.refresh()` does not remove the orphaned `Window`, leaving a permanent duplicate element in `Space` that persists across workspace switches and even after `unmap_x11_window` / `cleanup_xwayland_state`. (In the managed remap branch, stale `surface_to_tile` entries for an older `WlSurface` are also not pruned before re-inserting.)

5. **`map_managed_x11_window` omits `window.on_commit()` when `x11.wl_surface()` is already associated prior to `map_window_request`**
   - **Location:** `components/tycho-compositor/src/xwayland_bridge.rs:184-186, 235-242` (`map_managed_x11_window`)
   - **Class:** `new defect`
   - **Trigger:** `XWaylandShellHandler::surface_associated` arrives before `XwmHandler::map_window_request` for a managed X11 window (so `x11_window_to_tile` does not yet contain `x11_id` during `surface_associated`, and `x11.wl_surface()` is already `Some` during `map_managed_x11_window`).
   - **Effect:** `Window::new_x11_window(x11)` initializes `bbox` to `Rectangle::zero()`, and `map_managed_x11_window` never calls `window.on_commit()` (unlike `mapped_override_redirect_window` at line 384). Until the X11 client submits another Wayland surface commit, `window.bbox()` stays `0x0`, preventing `space.element_under()` pointer/touch hit-testing on the mapped window.

### What was not checked
- Live runtime execution of `xwayland_managed_floating_override_redirect_and_disconnect_lifecycle` outside the sandbox (sandbox blocks XWayland X11 socket creation).
- Live DRM/KMS hardware scanout, live `winit` window rendering, and live multi-client graphical lock-screen visual verification.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **STEP 2O (`TASK-0074`, `BUG-0042`, `FEAT-0024`):**
  - `InputRouter::clear_chords()` implemented as specified; `clear_session_lock_interrupted_state()` clears `floating_drag`, `on_demand_layer_focus`, `suppressed_pointer_buttons`, `intercepted_keycodes`, `InputRouter` chords, pointer focus (when ungrabbed), and active touch contacts (single-slot post-frame), and is invoked from both `SessionLockHandler::lock` and `SessionLockHandler::unlock`.
  - **Contract gap (`Finding 1`):** `BUG-0042`'s isolation goal ("so no pointer, touch, or stale suppressed input leaks across lock boundaries") is not met when a normal pointer button is held at lock time because `pointer.unset_grab` is omitted before `pointer.motion(self, None, ...)`.
  - **Origin assignments:** `Finding 1` → `plan` (STEP 2O contract specified `pointer.motion(self, None, ...)` without `unset_grab`, and the specified test only pressed suppressed `Meta + BTN_LEFT`); `Finding 2` → `coder` (`ActiveTouchCancelGrab::cancel` duplicates `wl_touch.cancel` on multi-touch or pre-frame cancellation).
- **STEP 2P (`TASK-0075`, `BUG-0043`, `FEAT-0024`):**
  - Fully meets all `Contract & Behavior`, `Must still work`, and `Tests` requirements across `state.rs`, `main.rs` (`run_headless`, `run_winit`), and `drm_backend.rs` (`run_drm_compositor`). Zero contract gaps.
- **STEP 2Q (`TASK-0076`, `BUG-0041`, `BUG-0044`, `BUG-0045`, `FEAT-0024`):**
  - `set_floating_rect`, `clamp_x11_dimension`, `window_for_wl_surface` OR fallback, `reapply_active_workspace_z_order` OR stacking, `map_window_request` immediate `set_mapped(true)`, `surface_associated`, `mapped_override_redirect_window`, `configure_notify`, floating `configure_request` sync, and `cleanup_xwayland_state` all match the written contract items.
  - **Origin assignments:** `Finding 3` → `plan` (for `cleanup_xwayland_state`, where STEP 2Q specified `workspaces.unmap_window` + `sync_active_workspace_space` without applying returned layout commits) + `pre-existing` (for sibling `unmap_x11_window` and `unmap_toplevel`); `Finding 4` → `coder` (overwriting `tile_to_window` / `override_redirect_windows` without `space.unmap_elem` on the replaced `Window`); `Finding 5` → `coder` (omitting `window.on_commit()` in `map_managed_x11_window`).
- **STEP 2R (`TASK-0077`, `TASK-0072`, `FEAT-0024`):**
  - Added `x11rb` strictly under `[dev-dependencies]` and implemented `xwayland_managed_floating_override_redirect_and_disconnect_lifecycle` covering all 4 specified assertions.
  - **Deferrals/amendments:** `STEP 2R` was deferred twice during execution for test-container `Xwayland` availability/version (`TASK-0078`, `TASK-0079`), resolved via `phase-issue` commits `4c0dc0f` and `e7fc9af`, then completed and closed cleanly in `4cad91c` / `ea55817`. No open deferrals or amendments remain.

### Nebulous lifecycle stage check
- `neb --root . stage --json`: `active_phase = "production"` (`pre_production`: 56/56 closed, `production`: 30/80 closed, `post_production`: 0/0, `backlog`: 1/18 closed).
- Plan header: `**Nebulous stage:** production`. No git tags/releases cut; Phases 3 and 4 remain active feature implementation.
- **Stage status:** Correctly in `production`; no stage transition needed.

### Rocket Bench hierarchy check
- `.rocket/` was not modified in Phase 2C.
- `rktb --path . audit --strict` exited `0` (`No audit findings.`, zero `[ERROR]` and zero `[WARN] HierarchyDrift`).

### Duplicate check (`neb list --json`)
- Checked all 154 tracker items across `pre_production`, `production`, `post_production`, and `backlog`: zero duplicates for Findings 1–5.

## Finding Triage Cards

### Card 1 — Unset active pointer `ClickGrab` before clearing pointer focus on session lock/unlock
- **Class:** `new defect` (and `contract gap` on `BUG-0042` lock isolation)
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:449-472`, `components/tycho-compositor/src/session.rs:1342-1391`
- **Impact:** **Runtime security/isolation defect (high):** holding any normal (non-`Meta`) pointer button on an unlocked desktop client when `ext-session-lock-v1` locks leaves Smithay's `ClickGrab` attached, so `wl_pointer.leave` is never sent and pointer motion/buttons/axis while locked leak to the unlocked app behind the lock screen (and cannot enter `LockSurface` until all buttons are released).
- **Fix sketch:** Call `pointer.unset_grab(self, serial, 0)` immediately before `pointer.motion(self, None, ...)` + `pointer.frame(self)` in `clear_session_lock_interrupted_state()`, and extend the `session.rs` test to lock while a normal (unsuppressed) `BTN_LEFT` press is held on `app`. Blast radius: 2 files (`state.rs`, `session.rs`).
- **Recommended disposition:** `[next-phase]` — security/lock-isolation gap in `ext-session-lock-v1`; should be fixed before closing `FEAT-0024` (or as the first step of Phase 3).

### Card 2 — Apply `WorkspaceSet::unmap_window` layout commits in `cleanup_xwayland_state`, `unmap_x11_window`, and `unmap_toplevel`
- **Class:** `new defect` (with `old bug` siblings)
- **Origin:** `plan` (`cleanup_xwayland_state`) / `pre-existing` (`unmap_x11_window`, `unmap_toplevel`)
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/xwayland_bridge.rs:285,325-328`, `components/tycho-compositor/src/state.rs:755`
- **Impact:** **Runtime layout/rendering defect (medium):** closing any tiled window (Wayland or X11) or losing `Xwayland` while a Wayland window is co-tiled on the same workspace updates `WorkspaceSet` rects but drops the returned commits, so surviving tiled clients never receive `xdg_toplevel.configure` / `x11.configure` for their expanded dimensions and stay rendered at stale half-screen sizes.
- **Fix sketch:** Collect `Ok(commits)` from `self.workspaces.unmap_window(tile_id)`, deduplicate via `deduplicate_commits`, and call `self.apply_window_rect(id, rect)` for each remaining moved tile in `cleanup_xwayland_state`, `unmap_x11_window`, and `unmap_toplevel`. Blast radius: 2 files (`xwayland_bridge.rs`, `state.rs`).
- **Recommended disposition:** `[backlog]` (or `[next-phase]` if bundling a 1-step Phase 2D fix pass with Card 1) — non-regression (`unmap_toplevel` and `unmap_x11_window` already had this behavior prior to Phase 2C), though high user-visible value when tiling multiple windows.

### Card 3 — Deduplicate `wl_touch.cancel` emission in `ActiveTouchCancelGrab::cancel` across multi-touch slots and pre-frame cancellations
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:154-176,474-494`
- **Impact:** **Runtime Wayland protocol defect (medium):** cancelling 2+ active touch slots on the same surface/client emits `N` `wl_touch.cancel` events, and cancelling before `handle_touch_frame()` triggers both `handle.cancel()` and the per-slot loop (`2` to `2 * N` `wl_touch.cancel` events for one gesture).
- **Fix sketch:** Clear slot focuses via `handle.down(data, None, ...)` before `handle.cancel(data, seq)` (or skip `handle.cancel` for slots already in `self.slots`) and deduplicate `<WlSurface as TouchTarget>::cancel` by Wayland client ID (`surface.client().map(|c| c.id())`). Blast radius: 1–2 files (`state.rs`, optional unit test in `session.rs`).
- **Recommended disposition:** `[backlog]` — non-regression edge case (post-Phase 2C fix sub-phase guardrail), cleanly fixable alongside Card 1 if the operator opts for a 1-step polish pass.

### Card 4 — Unmap replaced `Window` from `Space` when re-mapping an already-tracked managed or override-redirect X11 window
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/xwayland_bridge.rs:184-186,383-388`
- **Impact:** **Runtime memory/hit-test leak on duplicate X11 map (low/medium):** if an already-tracked X11 window receives a duplicate `map_window_request` or `mapped_override_redirect_window`, replacing the `Window` without `space.unmap_elem(&old_window)` leaks an orphaned live `Window` in `Space` that persists across workspace switches and disconnect cleanup.
- **Fix sketch:** Capture `if let Some(old) = map.insert(...) { self.space.unmap_elem(&old); }` in both `map_managed_x11_window` and `mapped_override_redirect_window`, and prune stale `surface_to_tile` entries for `existing_tile_id` before re-inserting. Blast radius: 1 file (`xwayland_bridge.rs`).
- **Recommended disposition:** `[backlog]` — low-frequency edge case, non-regression.

### Card 5 — Call `window.on_commit()` in `map_managed_x11_window` when `x11.wl_surface()` is already associated
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/xwayland_bridge.rs:184-186,235-242`
- **Impact:** **Runtime hit-test race (low):** if `surface_associated` fires before `map_window_request`, `Window::new_x11_window` starts with `bbox == 0x0` until the X11 client's next Wayland commit, causing initial pointer/touch hit-tests to miss.
- **Fix sketch:** Call `window.on_commit()` right after `Window::new_x11_window(x11)` in both branches of `map_managed_x11_window`. Blast radius: 1 file (`xwayland_bridge.rs`).
- **Recommended disposition:** `[backlog]` — minor race, non-regression.

## Handoff

- **Verdict:** Conditional pass — Phase 2C steps (`STEP 2O`–`STEP 2R`) resolved `BUG-0041`, `BUG-0043`, `BUG-0044`, `BUG-0045`, `TASK-0072`, and the bulk of `BUG-0042` with zero regressions, leaving 1 high-severity lock-screen `ClickGrab` isolation gap (`BUG-0048`) blocking `FEAT-0024` closure.
- **Nebulous stage:** `production` (no transition executed; Phases 3–4 remain active implementation).
- **Closed items:** `BUG-0041`, `BUG-0042`, `BUG-0043`, `BUG-0044`, `BUG-0045`, `TASK-0072`. (`FEAT-0024` remains open pending `BUG-0048`.)
- **Filed `[next-phase]` (`production` / `tycho-compositor`):**
  - `BUG-0048` (`high`): Unset active pointer `ClickGrab` (`pointer.unset_grab`) before `pointer.motion(None)` in `clear_session_lock_interrupted_state()` (`state.rs:449-472`) and test held unsuppressed `BTN_LEFT` across session lock (`session.rs`).
- **Filed `[backlog]` (`backlog` / `tycho-compositor`):**
  - `BUG-0049` (`medium`): Apply `WorkspaceSet::unmap_window` layout commits in `cleanup_xwayland_state`, `unmap_x11_window`, and `unmap_toplevel`.
  - `BUG-0050` (`medium`): Deduplicate `wl_touch.cancel` in `ActiveTouchCancelGrab::cancel` on multi-touch and pre-frame cancellations.
  - `BUG-0051` (`low`): Unmap replaced `Window` from `Space` on duplicate managed/OR X11 map requests.
  - `BUG-0052` (`low`): Call `window.on_commit()` in `map_managed_x11_window` when `x11.wl_surface()` is already associated.
- **Deferred steps to re-split:** None (`STEP 2R` deferrals were resolved and closed in `4cad91c`).
- **Next-phase decision for operator:** Decide in `phase-plan` whether `BUG-0048` lands as the first step of Phase 3 (alongside `lock-idle`/plumbing) before closing `FEAT-0024`, or as a standalone 1-step Phase 2D.


