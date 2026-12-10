# Phase 5D review

Range: `9dd98971e54928aba7652ebbfba997749d1b2ba6..a45dbaa265e1270a083653cc13672f4b1da61bbb`

## Independent pass

### Verification run (blind)
- `cd components/tycho-compositor && cargo fmt --all -- --check`: passed.
- `cd components/tycho-compositor && XDG_RUNTIME_DIR=/tmp cargo clippy --all-features --all-targets -- -D warnings`: passed (zero warnings).
- `cd components/tycho-compositor && XDG_RUNTIME_DIR=/tmp cargo test --workspace`: 87/87 passed (`85` lib + `2` bin).
- `cd components/tycho-compositor && XDG_RUNTIME_DIR=/tmp cargo test --all-features`: 89/89 passed (`87` lib + `2` bin).
- Sensitive data / internal path scan across the entire diff: clean (zero hits).
- Existing assertion audit across the diff: zero existing test assertions loosened or deleted.

### Findings

1. **`drm_backend.rs:2518` & `drm_backend.rs:2412-2420` — `ext_session_lock_v1.locked` hangs indefinitely when all outputs are DPMS-Off or zero outputs are connected** (`new defect`)
   - **Trigger:** An idle daemon powers off all active outputs via `zwlr_output_power_v1.set_mode(Off)` (e.g., `wlopm --off *`) or all monitors are unplugged (`scanouts.is_empty()`), and a locker subsequently calls `ext_session_lock_manager_v1.lock()`.
   - **Effect:** `render_and_queue_flips()` skips every `OutputPowerMode::Off` scanout at `drm_backend.rs:2412-2420` (and executes zero iterations when `scanouts` is empty), and `confirm_pending_session_lock()` is only invoked inside the successful page-flip branch at `drm_backend.rs:2518`. Consequently `ext_session_lock_v1.locked` is never emitted while outputs are off/absent, stalling lock/suspend handshakes (`swayidle` / `logind` before-sleep). Additionally, on multi-output setups with multiple `On` outputs, `confirm_pending_session_lock()` fires after the first output queues a flip even if a second output still has an unlocked frame awaiting vblank (`can_commit == false`).

2. **`drm_backend.rs:2191-2204`, `drm_backend.rs:2359-2360`, & `wlr_output_management.rs:966-983` — DRM `apply_wlr_output_reconfigure` clobbers `90°`/`270°` rotated output logical dimensions and positions** (`new defect`)
   - **Trigger:** A client applies a `zwlr_output_configuration_v1` with `set_transform(_90 | _270 | Flipped90 | Flipped270)` (e.g., vertical portrait monitor next to a landscape monitor) on the DRM backend.
   - **Effect:** `wlr_output_management.rs:977` first applies the rotated `logical_rect` (e.g. `1080x1920`), then queues `WlrOutputReconfigure` carrying `OutputProfileConfig` (which has no `transform` field). On the next tick, `apply_wlr_output_reconfigure()` -> `reconfigure_scanout()` -> `plan_drm_outputs_for_connectors()` -> `arrange_outputs()` recomputes `logical_rect` without transform (`1920x1080`). `apply_resolved_outputs(&next_resolved)` at `drm_backend.rs:2360` overwrites `managed.logical_rect` and `workspaces` with unrotated dimensions; if a neighbor output was placed flush at the rotated edge (`x = 1080`), `arrange_outputs()` triggers `OverlappingExplicitOutputs` and strips all explicit positions into left-to-right auto-placement.

3. **`capture.rs:256-290` — `compute_capture_geometry` truncates rotated (`90°`/`270°`) screencopy captures against unrotated mode dimensions** (`new defect`)
   - **Trigger:** A client requests `zwlr_screencopy_manager_v1.capture_output` or `capture_output_region` on an output rotated `90°` or `270°` (e.g., `2560x1440` physical mode rotated `_90` -> `1440x2560` logical).
   - **Effect:** `output_logical_dimensions()` returns the rotated logical size `(1440, 2560)`, while `output_physical_dimensions_for()` returns the unrotated `mode.size` `(2560, 1440)`. Lines 280-289 clamp `phys_h` to `out_phys_h = 1440` instead of `2560`, advertising a cropped `1440x1440` capture buffer and cutting off the bottom of the rotated output.

4. **`state.rs:1002-1145`, `state.rs:1808-1858`, & `layout_bridge.rs:221-226,403-413` — Primary output at a non-zero logical origin `(x, y)` places fullscreen windows off-screen at `(0, 0)` and loses origin on resize** (`new defect`)
   - **Trigger:** Multi-output setup where `managed_outputs[0]` has a non-zero `logical_rect` origin (e.g., `DP-1` at `(0, 0)` is disabled via `wlr-output-management` or unplugged while `HDMI-A-1` remains at `(2560, 0)`, or `outputs.toml` puts the primary output at `position = [1920, 0]`).
   - **Effect:** `arrange_layers_and_collect_commits()` (`state.rs:1835-1854`) shifts `workspaces.usable_area` to `(origin_x, origin_y)` so tiled windows land on the primary output, but `WorkspaceSet::full_output_rect()` (`layout_bridge.rs:221-226`) still returns `x: 0, y: 0`, so any fullscreen window is mapped via `apply_window_rect_no_z_order` at `(0, 0)` completely off-screen. Likewise, `set_output_dimensions()` (`layout_bridge.rs:403-413`) clamps `self.usable_x`/`usable_y` into `0..clamped_w`, discarding non-zero origins until a subsequent layer arrange runs.

5. **`drm_backend.rs:2082-2108` & `drm_backend.rs:2294-2308` — DPMS-Off `clear()` failure permanently suppresses retries and VT-resume via `reconfigure_scanout` fails to re-apply DPMS-Off** (`new defect`)
   - **Trigger:** (a) `zwlr_output_power_v1.set_mode(Off)` is processed while a non-blocking page flip is still in flight on that CRTC so `surface().clear()` returns a non-`DeviceInactive` error (e.g. `EBUSY`); or (b) an output is DPMS-Off, user switches VT away and back, and `ActivateSession` takes `ReconfigureScanout` with `UnchangedScanoutAction::ResetAfterVtSwitch`.
   - **Effect:** In (a), `drm_backend.rs:2096-2107` latches `applied_power_mode = OutputPowerMode::Off` anyway and prematurely calls `frame_submitted()` + `tracker.on_vblank()` before the in-flight flip completes, never retrying `clear()` so the panel remains lit with a frozen frame. In (b), `drm_backend.rs:2294-2303` omits `reset_active.applied_power_mode = OutputPowerMode::On` (which `reset_existing_scanouts_after_vt_switch` at line 2001 does perform), so `sync_output_power()` at line 2383 sees `(Off, Off)` and skips re-clearing the CRTC after VT resume.

6. **`session.rs:74-100` & `state.rs:2973-2990` — Secondary-output `LockSurface` gets wrong initial fractional scale and unrotated dimensions** (`new defect`)
   - **Trigger:** Session locks on a multi-output setup where a secondary output has a different scale from primary (e.g., primary `1.0`, secondary `2.0`) or a `90°`/`270°` transform.
   - **Effect:** `SessionLockHandler::new_surface()` calls `self.sync_surface_fractional_scale(surface.wl_surface())` at `session.rs:99` *before* inserting the lock surface into `self.lock_surfaces` at `session.rs:100`. Because `state.rs:2973-2990` (`scale_for_surface`) looks up the surface in `self.lock_surfaces`, it misses and delivers the primary output's scale instead of the target output's scale. Additionally, `session.rs:74-94` computes secondary lock surface size from unrotated `mode.size / scale` rather than `self.output_logical_rect(&output_name)`, ignoring `90°`/`270°` transforms.

7. **`virtual_input.rs:230-282` & `ime.rs:90-96,154-164` — IME virtual-keyboard pass-through misses `intercepted_keycodes` release suppression and `ZwpInputMethodV2::destroyed` clears `active_ime_client_id` on duplicate-object destroy** (`new defect`)
   - **Trigger:** (a) While an IME holds a keyboard grab, a compositor keybind/chord is triggered via IME `zwp_virtual_keyboard_v1.key` pass-through and the modifier is released before the bound key; or (b) the active IME client calls `get_input_method` a second time (receiving `unavailable`) and destroys the second resource.
   - **Effect:** In (a), `virtual_input.rs:265-274` does not insert consumed presses into `state.intercepted_keycodes` or check `state.intercepted_keycodes.remove(&keycode)` on release (unlike `process_seat_key_input` at `state.rs:2219-2233`), leaking the orphan key release to `KeyboardTarget::key`. In (b), `ime.rs:154-164` tracks only `ClientId` (not resource `ObjectId` or live seat input-method presence), so destroying the unavailable duplicate clears `active_ime_client_id` to `None`, breaking the loop-prevention check at `virtual_input.rs:236` and echoing all subsequent virtual-keyboard keys back into the live IME keyboard grab.

8. **`drm_backend.rs:1229-1250`, `drm_backend.rs:2365`, & `state.rs:306-307,353-354,3296-3310` — Disabled DRM heads reject `set_adaptive_sync(Enabled)` on re-enable, `adaptive_sync_enabled` semantics diverge for `FullscreenOnly`, and IPC `SetOutputVrr` skips `wlr_output_manager_state`** (`new defect`)
   - **Trigger:** (a) A VRR-capable monitor is disabled via `zwlr_output_configuration_v1` on DRM and later re-enabled with `set_adaptive_sync(Enabled)` in one configuration; (b) `VrrMode::FullscreenOnly` is active with no fullscreen window during `reconfigure_scanout`; or (c) `IpcCommand::SetOutputVrr` is sent in headless/winit mode (or legacy `set_output_display_policy`/`update_output_hardware_caps` is called).
   - **Effect:** In (a), `select_connected_drm_outputs` hardcodes `vrr_supported: false` on `disabled_heads` (`drm_backend.rs:1248`), causing `wlr_output_management.rs:864` to fail the configuration with `Event::Failed`. In (b), `drm_backend.rs:2365` sets `head.adaptive_sync_enabled = scanout.gbm_surface.vrr_enabled()` (`false`), while `state.rs:353-354` immediately overwrites it to `true` (`vrr_mode != VrrMode::Off`), causing redundant double-broadcasts and inconsistent VRR status reporting. In (c), `poll_ipc` (`state.rs:3296-3310`), `set_output_display_policy` (`state.rs:1215-1235`), and `update_output_hardware_caps` (`state.rs:1255-1275`) do not call `wlr_output_manager_state.update_head_vrr()`, leaving `zwlr_output_head_v1.adaptive_sync` stale until another sync occurs.

9. **`capture.rs:3117` & `wlr_output_management.rs:1745` — Test coverage gaps for secondary-output `capture_output_region`, rotated output configs, and IME candidate popups** (`test defect`)
   - **Trigger:** Inspection of newly added tests in `capture.rs`, `wlr_output_management.rs`, and `ime.rs`.
   - **Effect:** `screencopy_captures_secondary_output_region_in_local_coordinates` actually calls `screencopy.capture_output(...)` rather than `capture_output_region(...)` and only tests `Transform::Normal` at scale `1.0`. `wlr_output_management` tests do not exercise `set_transform` (`_90`/`_270`), `set_mode`/`set_custom_mode`, `set_adaptive_sync`, or `WlrOutputReconfigure` handoff. `ime` tests do not exercise `get_input_popup_surface` (`InputMethodHandler::new_popup`/`dismiss_popup`) or pre-lock active grab teardown.

### What was not checked
- Live DRM/KMS hardware scanout, physical multi-monitor hotplug, actual CRTC DPMS power-state transitions, and VT switching on a physical GPU/VM (sandboxed headless unit/integration tests only).
- Live third-party Wayland client interoperability (`fcitx5`, `ibus`, `kanshi`, `wdisplays`, `wlopm`, `swayidle`, `grim`, `slurp`).
- Multi-output XWayland RandR primary output updates (`xwayland_bridge.rs` was not modified in this range).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **STEP 5AA (`BUG-0198`, `BUG-0199`, `BUG-0200`, `BUG-0201`):** All four Phase 5C review contracts and required unit/integration tests are met (`shell.rs`, `state.rs`, `input.rs`, `ipc.rs`, `drm_backend.rs`). Ready to close `BUG-0198`–`BUG-0201`.
- **STEP 5AB (`TASK-0166`, `BUG-0082`):** Multi-output `ManagedOutput` registry, per-output `IpcServer` table, multi-output layer-shell routing, pointer crossing, and per-output screencopy/`render_named_output_or_lock_glow` are implemented and pass their contract tests for `Transform::Normal` outputs with primary at `(0, 0)`. Gaps surfaced: rotated screencopy truncation (Finding #3), non-zero primary origin fullscreen/resize placement (Finding #4), secondary lock-surface fractional scale/transform ordering in `session.rs` (Finding #6), and `capture_output` vs `capture_output_region` test gap (Finding #9).
- **STEP 5AC (`TASK-0166`, `BUG-0082`):** `/etc/tycho/outputs.toml` auto-load precedence, `plan_drm_outputs_for_connectors` strict connector matching, multi-output `DrmRuntime` scanouts, and all-disconnect telemetry reset are implemented and tested. Ready to close `BUG-0082`.
- **STEP 5AD (`TASK-0166`):** `OutputPowerManagerState` (`zwlr_output_power_manager_v1` v1) protocol semantics, exclusivity, session-lock compatibility, one-shot destroy persistence, and DRM `DrmSurface::clear` + sync restore are implemented. Gaps surfaced: `ext_session_lock_v1.locked` deadlock when all outputs are DPMS-Off or 0 outputs connected (Finding #1), and `clear()` error latching / `ResetAfterVtSwitch` power-state omission (Finding #5).
- **STEP 5AE (`TASK-0166`):** `TychoImeState` (`zwp_text_input_v3` + `zwp_input_method_v2`), `InputMethodHandler`, session-lock isolation, and `zwp_virtual_keyboard_v1` IME grab pass-through are implemented and tested. Minor gaps surfaced: missing `intercepted_keycodes` release suppression on IME virtual-keyboard pass-through and `ClientId`-only tracking in `ZwpInputMethodV2::destroyed` (Finding #7).
- **STEP 5AF (`TASK-0166`):** `WlrOutputManagerState` (`zwlr_output_manager_v1` v4), protocol error enforcement, `test`/`apply`, session-lock rejection, and `components/tycho-compositor/README.md` updates are implemented. Gaps surfaced: DRM `apply_wlr_output_reconfigure` clobbering `90°`/`270°` transforms and neighbor positions (Finding #2), disabled-head `vrr_supported: false` / `FullscreenOnly` `adaptive_sync_enabled` divergence / IPC `SetOutputVrr` not updating `wlr_output_manager_state` (Finding #8), and test coverage gaps (Finding #9).

### Deferrals & amendments
- `.phased/deferred/5AE.md` and `.phased/deferred/5AF.md` record the initial deferral of `STEP 5AE` (due to Smithay's `pub(crate)` `InputMethodHandle::deactivate_input_method`) and cascading `PRE_GATE` deferral of `STEP 5AF`. Commit `951d7b1` (`phase-issue`) removed the private-API requirement and restaged `STEP 5AE`–`5AF`, after which both steps executed and closed cleanly (`5f61c8c`, `4426032`). No active deferrals or unratified amendments remain (`.phased/amendments/` is empty).

### Nebulous lifecycle stage check
- `.tracker/project.toml` `active_phase`: `post_production`.
- `STEPPED_IMPLEMENTATION_PLAN.md` `**Nebulous stage:**`: `post_production`.
- Latest tag: `v1.0.0-rc1`. Per Decision D16, the repo stays in `post_production` through Phases `5C`–`5I` until `v1.0.0-rc2` is cut. **No stage transition proposed.**

### Rocket Bench hierarchy check
- `.rocket/` was not modified in Phase 5D.
- `rktb --path . audit --strict`: exited `0` (`No audit findings.` — zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Origin assignment (Independent pass findings)
- Finding #1 (`drm_backend.rs` DPMS-Off / 0-output session-lock hang): `coder` (unhandled interaction between DPMS-Off/zero-scanout skip and `confirm_pending_session_lock()`).
- Finding #2 (`drm_backend.rs` + `wlr_output_management.rs` DRM `90°`/`270°` transform clobber): `coder` (`WlrOutputReconfigure` omitted `Transform` and reused unrotated `arrange_outputs`).
- Finding #3 (`capture.rs` rotated screencopy truncation): `coder`.
- Finding #4 (`state.rs` + `layout_bridge.rs` non-zero primary origin fullscreen/resize): `plan` (`STEP 5AB` shifted `usable_area` by `(origin_x, origin_y)` without extending `WorkspaceSet` output origin or adding `layout_bridge.rs` to `ALLOWED_FILES`).
- Finding #5 (`drm_backend.rs` DPMS `clear()` error latching & `ResetAfterVtSwitch`): `coder`.
- Finding #6 (`session.rs` + `state.rs` secondary `LockSurface` fractional scale & transform): `plan` (`STEP 5AB` left `session.rs` in `READ_ONLY_REFS` while adding `scale_for_surface` that depends on `lock_surfaces` membership).
- Finding #7 (`virtual_input.rs` + `ime.rs` pass-through `intercepted_keycodes` & `ClientId`-only destroy): `coder`.
- Finding #8 (`drm_backend.rs` + `state.rs` disabled-head VRR, `FullscreenOnly` divergence, IPC VRR sync): `coder`.
- Finding #9 (`capture.rs`, `wlr_output_management.rs`, `ime.rs` test coverage gaps): `coder`.

### Duplicate check (read-only against `.tracker/`)
- Checked all non-closed `tycho-compositor` items across `post_production` and `backlog`.
- None of Findings #1–#9 duplicate existing open/pending items. Note: backlog `BUG-0047` tracks deferring `confirm_pending_session_lock()` until VBlank on an active flip, whereas Finding #1 is an indefinite lock deadlock when zero scanouts are flipping (all outputs DPMS-Off or 0 outputs connected).

## Finding Triage Cards

### Card 1 — DRM `ext_session_lock_v1.locked` hangs indefinitely when all outputs are DPMS-Off or zero outputs are connected
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:2412-2420,2518`
- **Impact:** Concrete runtime deadlock: when `lock-idle`/`swayidle` turns off all displays via `zwlr_output_power_v1` (or all monitors are unplugged) and locks the session, `confirm_pending_session_lock()` never runs, stalling `swaylock` and `before-sleep` suspend hooks indefinitely.
- **Fix sketch:** Confirm pending session lock in `DrmRuntime::render_and_queue_flips()` (or immediately after it) whenever `session_active` and no `OutputPowerMode::On` scanout exists (`scanouts.is_empty()` or all scanouts have `applied_power_mode == OutputPowerMode::Off`), and ensure multi-output `On` scanouts have all queued a locked frame before confirming. Blast radius: `drm_backend.rs` (1 file).
- **Recommended disposition:** `[next-phase]` (`high`) — Directly breaks `lock-idle` DPMS + lock/suspend workflows introduced in Phase 5D.

### Card 2 — DRM `apply_wlr_output_reconfigure` clobbers `90°`/`270°` rotated output dimensions and neighbor positions
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:2191-2204,2359-2360`, `components/tycho-compositor/src/wlr_output_management.rs:966-983`
- **Impact:** Concrete runtime breakage: applying a `90°`/`270°` transform via `wlr-randr`/`kanshi`/`wdisplays` on DRM immediately reverts `managed.logical_rect` and `workspaces` to unrotated landscape dimensions and collapses flush neighbor positions into left-to-right auto-placement.
- **Fix sketch:** Carry per-connector `Transform` in `WlrOutputReconfigure` and `DrmRuntime`, compute rotated logical dimensions during DRM planning (`plan_drm_outputs_for_connectors` / `arrange_outputs`), and pass transforms into `apply_resolved_outputs_with_transforms`. Blast radius: `wlr_output_management.rs`, `drm_backend.rs`, `output_config.rs`, `state.rs` (4 files).
- **Recommended disposition:** `[next-phase]` (`high`) — Core `zwlr_output_manager_v1` rotation contract is broken on the DRM backend.

### Card 3 — `compute_capture_geometry` truncates `90°`/`270°` rotated screencopy captures
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:256-290`
- **Impact:** Concrete runtime defect: `zwlr_screencopy_manager_v1` (`grim`, `xdg-desktop-portal-wlr`) clamps rotated logical dimensions against unrotated `mode.size`, cropping portrait captures to `min(w, h)`.
- **Fix sketch:** Swap `(mode.size.w, mode.size.h)` in `output_physical_dimensions_for` when `output.current_transform()` is `_90`/`_270`/`Flipped90`/`Flipped270`, and add a rotated secondary-output `capture_output_region` test. Blast radius: `capture.rs` (1 file).
- **Recommended disposition:** `[next-phase]` (`medium`) — Directly pairs with Card 2 for rotated multi-output correctness.

### Card 4 — Non-zero primary output logical origin places fullscreen windows off-screen at `(0, 0)` and loses origin on resize
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:1002-1145,1808-1858`, `components/tycho-compositor/src/layout_bridge.rs:221-226,403-413`
- **Impact:** Concrete runtime defect: disabling/unplugging the `(0, 0)` monitor so a secondary monitor at `(2560, 0)` becomes primary (or placing primary at non-zero `position`) maps fullscreen windows at `(0, 0)` off-screen and resets `usable_x`/`usable_y` on resize.
- **Fix sketch:** Track `output_x`/`output_y` origin on `WorkspaceSet` (`set_output_rect(x, y, w, h)`), return `(output_x, output_y, output_width, output_height)` from `full_output_rect()`, and preserve origin in `set_output_dimensions()`. Blast radius: `layout_bridge.rs`, `state.rs` (2 files).
- **Recommended disposition:** `[next-phase]` (`medium`) — Triggered directly by disabling the primary monitor via `zwlr_output_manager_v1` or unplugging it on multi-output setups.

### Card 5 — DRM DPMS-Off `clear()` failure permanently suppresses retries and VT-resume via `reconfigure_scanout` skips DPMS-Off re-apply
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:2082-2108,2294-2308`
- **Impact:** Concrete runtime defect: if `DrmSurface::clear()` fails (e.g. `EBUSY` while a page flip is in flight), the monitor stays lit with a frozen image and never retries `clear()`, and VT resume through `reconfigure_scanout` leaves DPMS-Off panels lit.
- **Fix sketch:** Defer `surface().clear()` while a flip is pending (or retry after VBlank on `EBUSY` without latching `applied_power_mode = Off` or prematurely calling `frame_submitted()`/`on_vblank()`), and reset `reset_active.applied_power_mode = OutputPowerMode::On` in `UnchangedScanoutAction::ResetAfterVtSwitch`. Blast radius: `drm_backend.rs` (1 file).
- **Recommended disposition:** `[next-phase]` (`medium`) — Directly impacts physical DRM DPMS reliability.

### Card 6 — Secondary-output `LockSurface` receives primary fractional scale and unrotated dimensions
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/session.rs:74-100`, `components/tycho-compositor/src/state.rs:2973-2990`
- **Impact:** Concrete runtime UI defect: on mixed-DPI or rotated multi-monitor lock screens, `SessionLockHandler::new_surface` calls `sync_surface_fractional_scale` before `lock_surfaces.insert` (returning primary scale) and ignores `output_logical_rect` transforms.
- **Fix sketch:** Use `self.output_logical_rect(&output_name)` in `SessionLockHandler::new_surface` and move `self.sync_surface_fractional_scale` after `self.lock_surfaces.insert`. Blast radius: `session.rs` (1 file).
- **Recommended disposition:** `[next-phase]` (`medium`) — Minimal 10-line fix closing a multi-output lock-screen regression.

### Card 7 — IME virtual-keyboard pass-through misses `intercepted_keycodes` release tracking and `ZwpInputMethodV2::destroyed` clears by `ClientId`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/virtual_input.rs:230-282`, `components/tycho-compositor/src/ime.rs:90-96,154-164`
- **Impact:** Concrete runtime edge case: orphan key-release leak when a hotkey modifier is released before the bound key via IME pass-through, and infinite virtual-keyboard echo loop if the active IME client destroys an `unavailable` duplicate `ZwpInputMethodV2` resource.
- **Fix sketch:** Mirror `intercepted_keycodes` press/release tracking in `virtual_input.rs:265-274` and store `(ClientId, ObjectId)` in `TychoImeState` so `destroyed()` only clears the active resource. Blast radius: `virtual_input.rs`, `ime.rs` (2 files).
- **Recommended disposition:** `[backlog]` (`low`) — Rare edge case in normal single-instance `fcitx5` usage; safe to park in backlog unless folded into a Phase 5D.1 fix pass.

### Card 8 — Disabled DRM heads reject VRR on re-enable, `FullscreenOnly` `adaptive_sync_enabled` diverges, and IPC `SetOutputVrr` skips `wlr_output_manager_state`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:1229-1250,2365`, `components/tycho-compositor/src/state.rs:306-307,353-354,1215-1275,3296-3310`
- **Impact:** Concrete minor runtime annoyance: re-enabling a previously disabled VRR monitor with `set_adaptive_sync(Enabled)` fails on the first `apply`; `FullscreenOnly` double-broadcasts on hotplug; headless/winit IPC `SetOutputVrr` leaves `zwlr_output_head_v1.adaptive_sync` stale.
- **Fix sketch:** Preserve last-known `vrr_supported` (or probe connector `vrr_capable`) for `disabled_heads`, unify `adaptive_sync_enabled` semantics between `drm_backend.rs` and `state.rs`, and call `wlr_output_manager_state.update_head_vrr` in `poll_ipc` and legacy single-output setters. Blast radius: `drm_backend.rs`, `state.rs` (2 files).
- **Recommended disposition:** `[backlog]` (`low`) — Low-severity polish; workaround exists (enable head then toggle VRR) and DRM `sync_vrr_and_tearing` self-heals on next tick.

### Card 9 — Test coverage gaps for secondary `capture_output_region`, rotated output configs, and IME candidate popups
- **Class:** `test defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:3117`, `components/tycho-compositor/src/wlr_output_management.rs:1745`, `components/tycho-compositor/src/ime.rs:826`
- **Impact:** `synthetic/test-only` — `screencopy_captures_secondary_output_region_in_local_coordinates` calls `capture_output` instead of `capture_output_region`, and rotated `wlr-output-management` / IME popup paths lack dedicated tests.
- **Fix sketch:** Add rotated `capture_output_region` and `set_transform` + `WlrOutputReconfigure` tests alongside Cards 2–3. Blast radius: test modules only.
- **Recommended disposition:** `[drop]` — Covered naturally by the regression tests required for Cards 2, 3, and 6; no standalone tracker item needed.

## Handoff
- **Verdict:** PASS WITH FOLLOW-UP FIXES (`STEP 5AA`–`STEP 5AF` complete; `89/89` `--all-features` tests, `clippy -D warnings`, `fmt --check`, `rktb audit --strict` pass).
- **Nebulous stage:** `post_production` (no stage transition; per D16 stay in `post_production` until `v1.0.0-rc2`).
- **Closed items:** `BUG-0198`, `BUG-0199`, `BUG-0200`, `BUG-0201`, `BUG-0082`, `TASK-0166`.
- **Filed `[next-phase]` (`post_production` / `tycho-compositor`) — schedule short Phase 5D.1 before Phase 5E:**
  - `BUG-0203` (`high`): DRM `ext_session_lock_v1.locked` hangs indefinitely when all outputs are DPMS-Off or 0 outputs connected (`drm_backend.rs:2412-2420,2518`).
  - `BUG-0204` (`high`): DRM `apply_wlr_output_reconfigure` clobbers `90°`/`270°` rotated output dimensions and neighbor positions (`drm_backend.rs:2191-2204,2359-2360`, `wlr_output_management.rs:966-983`).
  - `BUG-0205` (`medium`): `compute_capture_geometry` truncates `90°`/`270°` rotated screencopy captures (`capture.rs:256-290`).
  - `BUG-0206` (`medium`): Non-zero primary output logical origin maps fullscreen windows off-screen at `(0,0)` and loses origin on resize (`state.rs:1002-1145,1808-1858`, `layout_bridge.rs:221-226,403-413`).
  - `BUG-0207` (`medium`): DRM DPMS-Off `clear()` error suppresses retries and VT-resume `reconfigure_scanout` skips DPMS-Off re-apply (`drm_backend.rs:2082-2108,2294-2308`).
  - `BUG-0208` (`medium`): Secondary-output `LockSurface` receives primary fractional scale and unrotated dimensions (`session.rs:74-100`, `state.rs:2973-2990`).
- **Filed `[backlog]` (`backlog` / `tycho-compositor`):**
  - `BUG-0209` (`low`): IME virtual-keyboard pass-through misses `intercepted_keycodes` release tracking and `ZwpInputMethodV2::destroyed` clears by `ClientId`.
  - `BUG-0210` (`low`): Disabled DRM heads reject VRR on re-enable, `FullscreenOnly` `adaptive_sync_enabled` diverges, and IPC `SetOutputVrr` skips `wlr_output_manager_state`.
- **Deferred steps to re-split:** None (`STEP 5AE`–`5AF` were resolved via `951d7b1` and completed).
- **Decisions for next `phase-plan`:** Stage a 2-step **Phase 5D.1** compositor hardening pass for `BUG-0203`–`BUG-0208` (DRM DPMS/lock + transform/origin/capture/lock-surface fixes + rotated regression tests), then proceed to **Phase 5E** (`tui-suite`, `bar`, `launcher`, `session-entry`).
