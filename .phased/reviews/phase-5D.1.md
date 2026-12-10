# Phase 5D.1 review

Range: `21ae4861e422bdae3f01bdf75b94b73487d7da4f..6a0a7b9eac59eae4eb85498605c3a8f747623817`

## Independent pass

### Findings

1. **`drm_backend.rs`: stale `last_render_failed` causes continuous 16 ms polling while DPMS-Off (and delays DPMS-On wake)** — `regression`
   - **Location:** `components/tycho-compositor/src/drm_backend.rs:894-916`, `drm_backend.rs:1034-1057`, `drm_backend.rs:2269-2312`
   - **Trigger:** A scanout encounters a render or flip failure (`scanout.tracker.on_flip_failed()` sets `last_render_failed = true` while `pending_vblank == false`), and then transitions to `OutputPowerMode::Off` via `sync_output_power()` -> `try_apply_dpms_off_clear()`.
   - **Effect:** Prior to this phase, `DrmSurface::clear()` `Ok(())` called `scanout.tracker.on_vblank()`, which reset `last_render_failed = false`. Now `try_apply_dpms_off_clear` takes `&DrmScanoutTracker` (immutable) and omits clearing `last_render_failed`. Because `next_dispatch_timeout_for_power()` unconditionally delegates to `next_dispatch_timeout_opt(scanout_needs_redraw, has_active_ipc_clients || dpms_retry, backoff_poll)`, `drm_backend.rs:883` (`else if self.last_render_failed || has_active_ipc_clients`) returns `Some(backoff_poll)` (16 ms) on every event-loop iteration for the entire duration of DPMS-Off instead of sleeping (`None`), since `render_and_queue_flips()` skips DPMS-Off scanouts and never calls `on_flip_queued()` / `on_vblank()`. On subsequent DPMS-Off -> DPMS-On restore (`drm_backend.rs:2304-2312`), stale `last_render_failed == true` also delays the first wake frame by `backoff_poll` instead of `Duration::ZERO`.

2. **`drm_backend.rs`: `locked_frame_queued` can remain stale across same-turn unlock + re-lock** — `new defect`
   - **Location:** `components/tycho-compositor/src/drm_backend.rs:2604-2608`, `drm_backend.rs:2738-2740`, `drm_backend.rs:2846-2855`
   - **Trigger:** While locked (`locked_frame_queued == true` on active scanouts), the locker unlocks and a new `ext_session_lock_manager_v1.lock()` is dispatched within the same Wayland event-loop turn before `render_and_queue_flips()` executes.
   - **Effect:** `self.bootstrap.state.is_session_locked()` is already `true` again (`SessionLockStatus::Locking(_)`) when `render_and_queue_flips()` starts, so `drm_backend.rs:2604-2608` never clears `locked_frame_queued`. If any DPMS-On output skips queueing during that turn (e.g., `pending_vblank == true` or transient render/flip error), `drm_can_confirm_session_lock()` at `drm_backend.rs:2852` observes stale `locked_frame_queued == true` and calls `confirm_pending_session_lock()` before a fresh blackout frame has been queued for the new lock.

3. **`wlr_output_management.rs` / `drm_backend.rs`: position-only or scale-only `wlr-output-management` edits are not synced to `DrmRuntime.output_profiles`** — `old bug`
   - **Location:** `components/tycho-compositor/src/wlr_output_management.rs:914-923`, `components/tycho-compositor/src/drm_backend.rs:2390-2407`
   - **Trigger:** Under the DRM backend, a client changes only output `position` or `scale` via `zwlr_output_configuration_v1` (leaving `enabled`, `current_mode`, `transform`, and `adaptive_sync_enabled` unchanged), followed later by a DRM hotplug or `reconfigure_scanout()`.
   - **Effect:** `needs_drm_reconfigure` is `false`, so `WlrOutputReconfigure` is not queued and `DrmRuntime.output_profiles` never records the updated position/scale; the next `reconfigure_scanout()` reverts positions/scales to the previous `output_profiles` snapshot.

4. **`capture.rs`: modified secondary-output sub-region screencopy test uses uniform solid fill** — `test defect`
   - **Location:** `components/tycho-compositor/src/capture.rs:3416-3498` (`screencopy_captures_secondary_output_region_in_local_coordinates`)
   - **Trigger:** The test fills the entire `64x48` `HDMI-A-1` output with uniform `magenta_bgra` and captures local region `(8, 6, 32, 24)`.
   - **Effect:** While it verifies that local coordinates `(8, 6, 32, 24)` are accepted on an output at `x = 1920` and advertise `32x24` pixels, a defect that dropped the `(8, 6)` sub-region offset and copied `(0, 0, 32, 24)` would still pass the pixel check. (The new rotated test `screencopy_captures_rotated_90_output_full_and_subregion_without_truncation` uses distinct upper/lower regions and does verify sub-region offset accuracy.)

### What was traced

- Full diffs across all 6 changed files in `components/tycho-compositor/src/`: `capture.rs`, `drm_backend.rs`, `layout_bridge.rs`, `session.rs`, `state.rs`, and `wlr_output_management.rs`.
- `WorkspaceSet::set_output_rect` / `set_output_dimensions` / `set_usable_area` origin translation, negative-origin safety, floating/fullscreen-restore clamping, and `state.rs` primary output promotion (`apply_resolved_outputs_with_transforms`, `arrange_layers_and_collect_commits`, `resize_output`).
- `output_physical_dimensions_for`, `compute_capture_geometry`, `fulfill_pending_screencopies_software_impl`, and `fulfill_pending_screencopies_glow_impl` for 90°/270° rotated outputs and sub-regions.
- `SessionLockHandler::new_surface` rotated logical sizing and `lock_surfaces.insert` ordering before `sync_surface_fractional_scale`, plus sibling `WlrLayerShellHandler::new_layer_surface`.
- `WlrOutputReconfigure` transform propagation into `plan_drm_outputs_for_connectors_with_transforms` and `reconfigure_scanout`.
- DPMS-Off `try_apply_dpms_off_clear`, `reset_dpms_state_after_vt_switch`, `next_dispatch_timeout_for_power`, and `drm_can_confirm_session_lock` state transitions.
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, and `XDG_RUNTIME_DIR=/tmp cargo test --workspace --all-features` inside `components/tycho-compositor/` (all 95 lib tests + 2 bin tests passed).
- Scanned the diff for sensitive data (none found).

### What was not checked

- Live GPU/EGL execution of `fulfill_pending_screencopies_glow_impl` on rotated outputs (headless environment; verified by static trace and software screencopy tests only).
- Live KMS/DRM hardware execution of `DrmSurface::clear()`, VT-switch reset, VBlank deferral, and multi-output session lock confirmation (verified by static trace and pure state-machine unit tests only).
- Other repository components outside `components/tycho-compositor/` (unchanged in this phase).

<!-- SEALED: Independent pass locked -->


## Contract pass

### Step & Contract Verification

- **STEP 5AG (`TASK-0192`, closed — `BUG-0203`, `BUG-0207`):** All contract items met in `components/tycho-compositor/src/drm_backend.rs` (`try_apply_dpms_off_clear`, `DpmsOffOutcome`, `DrmScanoutTracker::has_pending_vblank`, `next_dispatch_timeout_for_power`, `reset_dpms_state_after_vt_switch`, `ActiveScanout.locked_frame_queued`, `drm_can_confirm_session_lock`, and both required tests). Scope strictly within `ALLOWED_FILES`.
- **STEP 5AH (`TASK-0193`, closed — `BUG-0204`, `BUG-0205`):** All contract items met in `wlr_output_management.rs`, `drm_backend.rs`, and `capture.rs` (`WlrOutputReconfigure.transforms`, `plan_drm_outputs_for_connectors_with_transforms`, `DrmRuntime.output_transforms`, `output_physical_dimensions_for` 90°/270° swap, `OutputDamageTracker::new(..., Transform::Normal)` in `fulfill_pending_screencopies_glow_impl`, and all 3 required tests). Scope strictly within `ALLOWED_FILES`.
- **STEP 5AI (`TASK-0194`, closed — `BUG-0206`, `BUG-0208`):** All contract items met in `layout_bridge.rs`, `state.rs`, and `session.rs` (`output_x`/`output_y`, `output_origin`, `full_output_rect`, `set_output_rect`, `set_output_dimensions` delegation, `state.rs` primary rect + fallback origin, `session.rs` rotated logical dims + insert-before-scale-sync, and all 3 required tests). Scope strictly within `ALLOWED_FILES`.
- **Deferrals / Amendments / Unrequested changes:** None. All 3 steps completed cleanly with zero deferrals, zero amendments, and zero scope violations.

### Independent Finding Origins

1. **Finding 1 (`drm_backend.rs` stale `last_render_failed` while DPMS-Off)** — Origin: `coder` (removing `tracker.on_vblank()` per STEP 5AG's "do not fabricate VBlank" contract also removed its side effect of clearing `last_render_failed = false`, while `next_dispatch_timeout_for_power` still delegated unconditionally to `next_dispatch_timeout_opt`).
2. **Finding 2 (`drm_backend.rs` stale `locked_frame_queued` on same-turn unlock + re-lock)** — Origin: `plan` (STEP 5AG specified resetting `locked_frame_queued = false` when `!self.bootstrap.state.is_session_locked()` in `render_and_queue_flips()`, which misses an unlock + re-lock dispatched within the same Wayland turn).
3. **Finding 3 (`wlr_output_management.rs` / `drm_backend.rs` position/scale-only edits not synced to `DrmRuntime.output_profiles`)** — Origin: `pre-existing` (`needs_drm_reconfigure` predated Phase 5D.1).
4. **Finding 4 (`capture.rs` uniform magenta fill in `screencopy_captures_secondary_output_region_in_local_coordinates`)** — Origin: `coder` (switched the test from `capture_output` to `capture_output_region` per STEP 5AH without replacing the uniform surface fill; non-uniform sub-region offset accuracy is verified by the new rotated test in the same file).

### Nebulous Lifecycle Stage Check

- `neb stage --json` reports `active_phase = "post_production"` (`56/102` completed in `post_production`; `pre_production` `56/56`, `production` `203/203`; `backlog` `2/74`).
- Matches `STEPPED_IMPLEMENTATION_PLAN.md` header (`**Nebulous stage:** post_production`), **D16**, and `### Future phases` (stay in `post_production` through Phases `5E`–`5I` until `v1.0.0-rc2` / `v1.0.0` GA; `v1.0.0-rc1` currently tagged). **No stage transition due.**

### Rocket Bench Hierarchy Check

- `.rocket/` was not modified in Phase 5D.1.
- `rktb --path . audit --strict` exited `0` (`No audit findings.` — zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Duplicate Check (Read-Only)

- Checked `neb list --scope tycho-compositor --json`: none of Findings 1–4 duplicate any existing open/pending `post_production` or `backlog` item (`BUG-0047` tracks deferring lock confirmation until VBlank *after* a blackout flip, distinct from Finding 2).
- `Advances:` items verified complete and proposed to close: `BUG-0203`, `BUG-0204`, `BUG-0205`, `BUG-0206`, `BUG-0207`, `BUG-0208`.

## Finding Triage Cards

### Card 1 — Stale `last_render_failed` polls DRM loop every 16 ms while DPMS-Off (and delays DPMS-On wake)
- **Class:** `regression` (medium)
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:894-916`, `drm_backend.rs:1034-1057`, `drm_backend.rs:2269-2312`
- **Impact:** Concrete runtime power/wakeup regression: if a render/flip failure precedes DPMS-Off, `next_dispatch_timeout_for_power()` returns `Some(backoff_poll)` (16 ms) indefinitely while the display is off instead of sleeping (`None`), and delays the first DPMS-On wake frame by 16 ms.
- **Fix sketch:** Add `DrmScanoutTracker::clear_render_failure(&mut self)` (called on `DpmsOffOutcome::Applied` and `Off -> On` restore) and ignore `self.last_render_failed` in `next_dispatch_timeout_for_power()` when `applied_power_mode == OutputPowerMode::Off && target_power_mode == OutputPowerMode::Off`. Blast radius: `components/tycho-compositor/src/drm_backend.rs` (~15 lines + unit test).
- **Recommended disposition:** `[next-phase]` — concrete regression introduced in Phase 5D.1 with a trivial 1-file fix (alternatively `[backlog]` if you prefer advancing straight to Phase 5E without a `5D.2` micro-phase; see Decision Brief).

### Card 2 — Stale `locked_frame_queued` across same-turn unlock + re-lock
- **Class:** `new defect` (low)
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:2604-2608`, `drm_backend.rs:2738-2740`, `drm_backend.rs:2846-2855`
- **Impact:** Concrete runtime edge case (narrow trigger): unlocking and starting a brand-new `ext_session_lock_v1.lock()` inside the same Wayland event-loop turn before `render_and_queue_flips()` runs leaves `locked_frame_queued == true`, allowing `confirm_pending_session_lock()` to fire before every DPMS-On output queues a fresh blackout frame if an output skips queueing that turn.
- **Fix sketch:** Track a monotonic `lock_generation: u64` on `TychoCompositorState` (incremented on each `lock()`) and store `locked_frame_generation: Option<u64>` on `ActiveScanout` instead of a boolean. Blast radius: `components/tycho-compositor/src/{state,session,drm_backend}.rs`.
- **Recommended disposition:** `[backlog]` — narrow race, low-severity non-regression; parking in `backlog` honors the sub-phase drift guardrail after fix sub-phase `5D.1`.

### Card 3 — Position-only or scale-only `wlr-output-management` edits are lost on subsequent DRM hotplug
- **Class:** `old bug` (low)
- **Origin:** `pre-existing`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/wlr_output_management.rs:914-923`, `drm_backend.rs:2390-2407`
- **Impact:** Concrete runtime UX defect: changing only output `position` or `scale` via `zwlr_output_configuration_v1` does not update `DrmRuntime.output_profiles`, so a later DRM hotplug/reconfigure reverts those positions/scales to the earlier profile snapshot.
- **Fix sketch:** Sync updated positions/scales into `DrmRuntime.output_profiles` (either via a lightweight profile-sync queue without triggering `reconfigure_scanout`, or by updating `output_profiles` whenever `position`/`scale` changes). Blast radius: `components/tycho-compositor/src/{wlr_output_management,state,drm_backend}.rs`.
- **Recommended disposition:** `[backlog]` — pre-existing low-severity sibling outside Phase 5D.1's scope.

### Card 4 — Uniform solid fill in `screencopy_captures_secondary_output_region_in_local_coordinates`
- **Class:** `test defect` (low)
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:3416-3498`
- **Impact:** `synthetic/test-only` — uniform `magenta_bgra` across the `64x48` secondary output cannot distinguish `(8, 6, 32, 24)` pixel offset from `(0, 0, 32, 24)`, though non-uniform sub-region offset accuracy on a secondary output is already proven by the new rotated test `screencopy_captures_rotated_90_output_full_and_subregion_without_truncation`.
- **Fix sketch:** Paint a non-uniform pattern or smaller positioned layer surface on `HDMI-A-1` inside the test. Blast radius: `components/tycho-compositor/src/capture.rs` (test-only).
- **Recommended disposition:** `[drop]` — synthetic/test-only redundancy; sub-region offset accuracy on a secondary output is already covered by the sibling rotated test.


## Handoff

- **Verdict:** PASS WITH 1 MEDIUM REGRESSION (`STEP 5AG` / `5AH` / `5AI` contracts met; 95 lib + 2 bin tests + `rktb audit --strict` green).
- **Nebulous stage:** `post_production` (no stage transition; stay in `post_production` through Phases `5E`–`5I` per D16).
- **Closed `Advances:` items:** `BUG-0203`, `BUG-0204`, `BUG-0205`, `BUG-0206`, `BUG-0207`, `BUG-0208`.
- **Filed `next-phase` (`post_production`, `tycho-compositor`):**
  - `BUG-0211` (`medium`, regression): Clear `DrmScanoutTracker::last_render_failed` on DPMS-Off `Applied` / `Off -> On` restore and ignore it while DPMS-Off in `next_dispatch_timeout_for_power()` (`drm_backend.rs:894-916, 1034-1057, 2269-2312`).
- **Filed `backlog` (`tycho-compositor`):**
  - `BUG-0212` (`low`): Replace boolean `ActiveScanout.locked_frame_queued` with monotonic `lock_generation: u64` to prevent stale lock confirmation on same-turn unlock + re-lock (`drm_backend.rs:2604-2855`).
  - `BUG-0213` (`low`, pre-existing): Persist position-only/scale-only `wlr-output-management` updates into `DrmRuntime.output_profiles` so later DRM hotplugs do not revert them (`wlr_output_management.rs:914-923`, `drm_backend.rs:2390-2407`).
- **Deferred steps to re-split:** None.
- **Next action:** Open a fresh `Neon High` session with `phase-plan` for Phase 5E (folding `BUG-0211` into an upcoming pre-`v1.0.0-rc2` step or Phase 5I hardening).
