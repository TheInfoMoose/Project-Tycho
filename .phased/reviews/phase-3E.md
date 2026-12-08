# Phase 3E review

**Range:** `1d4e4a676aeb6c61117af21e2d4528d890077bf0..9200505e342282629bb397647c7926380dfb74db`

## Independent pass

### Traced scope & automated checks
- Read every diff hunk in full across all 22 changed non-tracker/non-plan files (`display-wallpaper`, `power-session`, `removable-media`, `screenshot-capture`, `session-entry`, `tycho-compositor`).
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` for `tycho-compositor` (default, `--features drm-kms`, and `--all-features` clippy), `power-session` (default and `--features gtk4-ui`), and `session-entry`: all passed.
- Ran `--self-test` for `tycho-display-wallpaper-verify.sh`, `tycho-removable-media-verify.sh`, and `tycho-capture-verify.sh`: all passed.
- Checked for sensitive data (IPs, hostnames, emails, tokens, credentials, internal paths) across all changed hunks: none found.
- Checked existing tests for loosened or deleted assertions: none found.

### Findings

1. **`components/tycho-compositor/src/drm_backend.rs:1084-1098` (called at `:1543`) — `new defect`**
   - **Trigger:** On the DRM/KMS backend, `resolve_target_vrr_enabled(...)` returns `true` (e.g. `vrr = "on"` or `"fullscreen-only"` with a focused fullscreen window) on a connector where `scanout.gbm_surface.use_vrr(desired_vrr)` returns `Err(...)` (for instance, a kernel driver rejecting the VRR property update or a `VrrSupportState::RequiresModeset` connector failing without modeset).
   - **Effect:** `scanout.gbm_surface.vrr_enabled()` remains `false` while `desired_vrr` remains `true`. Because `sync_vrr_and_tearing()` runs on every iteration of the main `while runtime.bootstrap.state.running` loop (`drm_backend.rs:1543`) without latching or tracking the last attempted `desired_vrr`, the compositor repeatedly issues failing DRM `use_vrr()` calls and emits `tracing::warn!` on every single event-loop tick indefinitely.

2. **`components/tycho-compositor/src/state.rs:2020-2060` (interacting with `state.rs:641-664` and `drm_backend.rs:1541-1543`) — `new defect`**
   - **Trigger:** An IPC subscriber (`SubscribeEvents`) is connected while `allow_tearing = true` and `tearing_supported = true` (with `vrr_enabled` unchanged), and `tearing_active` changes (`false <-> true`) due to a fullscreen surface committing `wp_tearing_control_v1` `PresentationHint::Async`/`Vsync`, fullscreen state toggling (keybind or IPC `ToggleFullscreen`), or session lock/unlock.
   - **Effect:** `poll_ipc()` mutates `self.output_display.tearing_active` directly (`state.rs:2020`, `:2052`) without broadcasting `IpcEvent::OutputsChanged`. On the DRM backend, `sync_vrr_and_tearing()` runs immediately afterward (`drm_backend.rs:1543`) and calls `update_output_hardware_caps()`, whose `prev = self.output_display.clone()` already has the updated `tearing_active`, causing `if self.output_display != prev` (`state.rs:662`) to be `false` and silently suppressing `IpcEvent::OutputsChanged`. Additionally, if `SetOutputTearing` and `GetOutputs` are processed in the same `poll_once()` batch, `GetOutputs` returns the pre-recomputation `tearing_active`.

3. **`components/session-entry/src/ipc.rs:147-172`, `:192`, `:200-205`, `:787-823` — `test defect` / `regression`**
   - **Trigger:** `is_process_alive(pid)` receives `libc::EPERM` from `kill(pid, 0)`.
   - **Effect:**
     - **Test defect (dead production branch):** `is_process_alive` returns `Ok(())` immediately on `Some(libc::EPERM)` at line 192 and always passes `kill_eperm = false` to `evaluate_proc_stat_result` at line 202. The `if kill_eperm { return Ok(()); }` branch at lines 153-155 is dead code in production, and `is_process_alive_eperm_succeeds_under_hidepid2` tests only `evaluate_proc_stat_result(..., true, ...)`, so reverting line 192 to `Some(libc::EPERM) => {}` would break `hidepid=2` while the test still passes.
     - **Regression under default `hidepid=0`:** At `<base>`, `Some(libc::EPERM)` still inspected `/proc/{pid}/stat` and rejected another UID's unreaped zombie (`'Z'`) or dead (`'X'`) process when `/proc/{pid}/stat` was readable. Returning `Ok(())` unconditionally before reading `/proc/{pid}/stat` now treats readable cross-UID zombies as alive instead of only tolerating `ErrorKind::NotFound` on `EPERM`.

4. **`components/tycho-compositor/src/drm_backend.rs:1001-1015`, `:1041-1057`, `:1173-1188`, `:1198-1205` — `new defect`**
   - **Trigger:** Using `outputs.toml` with connector-specific policies (`DP-1` vs `HDMI-A-1`) when hotplugging to another connector in `reconfigure_scanout`, booting on an unlisted connector (e.g. `eDP-1`) when another connector is configured, or disconnecting all outputs.
   - **Effect:** `DrmRuntime` does not retain `config.output_profiles`, so hotplugging to a different connector carries over the old connector's `vrr_mode` and `allow_tearing` policy. At startup, `.or_else(|| config.output_profiles.first())` (`drm_backend.rs:1005`) applies an unrelated connector's VRR/tearing policy to an unlisted connector. When all outputs disconnect (`drm_backend.rs:1198-1205`), `output_display` retains stale `vrr_enabled`/`tearing_active` flags until reconnect.

5. **`components/removable-media/bin/tycho-removable-media-ctl:28` and `components/removable-media/README.md:31` — `new defect`**
   - **Trigger:** Displaying `--help` usage from `tycho-removable-media-ctl` or reading `components/removable-media/README.md`.
   - **Effect:** Both still state `<BLOCK_DEV> must match ^/dev/[A-Za-z0-9._/-]+$` instead of the updated validation regex `^/dev/[A-Za-z0-9._:/+-]+$` at `tycho-removable-media-ctl:110`.

6. **`components/screenshot-capture/bin/tycho-capture:701` — `old bug`**
   - **Trigger:** A recorder process exits immediately within the 0.1s startup delay in `cmd_record_start` and remains an unreaped zombie when line 701 checks liveness.
   - **Effect:** Line 701 uses raw `kill -0 "$rec_pid"` instead of the hardened `pid_is_alive "$rec_pid"` helper used by `cmd_record_stop`, so an unreaped zombie would be mistaken for a running recorder.

### Not checked
- Physical DRM/KMS hardware execution of `use_vrr()`, `vrr_supported()`, `DriverCapability::ASyncPageFlip` / `AtomicASyncPageFlip`, hotplug, and VT-switch paths (no physical DRM master / VRR display in sandbox; verified statically with `--features drm-kms`).
- Live Wayland GTK 4 execution of `power-session` menu close + `MainContext::iteration(false)` + `display.sync()` teardown against `tycho-compositor` (verified statically with `--features gtk4-ui`).
- Live end-to-end `tycho-compositor --outputs-config /etc/tycho/outputs.toml` execution under `systemd` / `session-entry`.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **STEP 3AA (`power-session` — `Advances: BUG-0072, BUG-0075`):** All contract requirements, tests (`dry_run_power_profile_cycle_key_does_not_mutate_sysfs_file`, `action_runner_routes_sysfs_reads_and_writes`), and feature matrices (default `gtk4-ui` + `--no-default-features`) met. Zero unrequested changes.
- **STEP 3AB (`session-entry`, `screenshot-capture`, `removable-media` — `Advances: BUG-0076, BUG-0073, BUG-0074`):** All `Contract & Behavior`, `Must still work`, and test requirements met (`BUG-0076`, `BUG-0073`, `BUG-0074` all verified fixed). Note: Independent Finding #3 reflects a plan-level + coder-level coupling (STEP 3AB required both early `return Ok(())` on `EPERM` and an `evaluate_proc_stat_result(..., kill_eperm, ...)` helper, leaving the `kill_eperm = true` branch dead in production and regressing `hidepid=0` readable cross-UID zombies). Independent Finding #5 notes the usage string in `tycho-removable-media-ctl:28` was not updated alongside line 110 (and `README.md:31` was outside `ALLOWED_FILES`).
- **STEP 3AC (`tycho-compositor` `wp-tearing-control-v1`):** All protocol handlers, double-buffered commit/destroy semantics, `TearingControlExists` protocol error, inert post-surface-destroy handling, fullscreen/session-lock eligibility evaluation, and all 4 Wayland/unit tests met. Zero contract gaps.
- **STEP 3AD (`tycho-compositor` VRR/tearing schema, `outputs.toml` loader, IPC toggles):** All schema enums/fields, `toml = "0.8"` parser + validation, `OutputDisplayState`/`OutputInfo` (`#[serde(default)]`), session-lock-gated `SetOutputVrr`/`SetOutputTearing`, `output_not_found`, and tests met. Zero contract gaps.
- **STEP 3AE (`tycho-compositor` DRM/KMS VRR, async-flip probing, `--outputs-config`, live IPC sync):** All required symbols, CLI flags, DRM probes, and tests met. Contract gap identified in Independent Finding #2: STEP 3AE Contract #1 requires `update_output_hardware_caps()` to broadcast `IpcEvent::OutputsChanged` when observable `OutputDisplayState` changes, but `poll_ipc()` mutating `self.output_display.tearing_active` before `sync_vrr_and_tearing()` silently defeats that broadcast. Independent Finding #1 (infinite `use_vrr` retry/warn loop on error) and Independent Finding #4 (hotplug profile retention / `.first()` fallback / stale disconnect state) also arise here.
- **STEP 3AF (`display-wallpaper` `outputs.toml`, verifier, READMEs):** All 4 files aligned; `tycho-display-wallpaper-verify.sh --self-test` and `tycho-compositor --backend headless --outputs-config ../display-wallpaper/config/outputs.toml --check-init` both pass.
- **Deferrals, amendments, unrequested edits:** None (all 6 steps `3AA`–`3AF` closed cleanly via `TASK-0107`–`TASK-0112`; zero files modified outside step `ALLOWED_FILES`).

### Nebulous lifecycle stage check
- `neb --root . stage --json`: `active_phase = "production"` (`pre_production`: 56/56 closed; `production`: 108/129 closed; `post_production`: 0/0; `backlog`: 2/33 closed).
- `STEPPED_IMPLEMENTATION_PLAN.md`: `**Nebulous stage:** production`, zero git tags (`git tag -l` empty), and `### Future phases` schedules `production -> post_production` at Phase 5B after Phases 4A–5A.
- **Result:** Aligned; no lifecycle stage transition proposed.

### Rocket Bench hierarchy check
- `.rocket/` was not modified in Phase 3E.
- `rktb --path . audit --strict` exited `0` with **zero `[ERROR]`** and **zero `[WARN] HierarchyDrift`** (only 3 expected `[WARN]` notices for Phase 4A/5A scaffolded components `network`, `sharing`, `tycho-files` awaiting feature push).

### Independent finding origins & duplicate check
Checked all 52 non-closed `neb` items (`production` + `backlog`): **zero duplicates**.
- Finding #1 (`drm_backend.rs:1084-1098`, `:1543`): origin = `coder` (underspecified in `plan`)
- Finding #2 (`state.rs:2020-2060`): origin = `coder` (contract gap against STEP 3AE #1)
- Finding #3 (`session-entry/src/ipc.rs:147-172`, `:192`, `:200-205`, `:787-823`): origin = `plan` + `coder`
- Finding #4 (`drm_backend.rs:1001-1015`, `:1041-1057`, `:1173-1188`, `:1198-1205`): origin = `plan`
- Finding #5 (`removable-media/bin/tycho-removable-media-ctl:28`, `README.md:31`): origin = `coder` (usage line) / `plan` (`README.md` outside `ALLOWED_FILES`)
- Finding #6 (`screenshot-capture/bin/tycho-capture:701`): origin = `pre-existing`

## Finding Triage Cards

### Card 1 — DRM `sync_vrr_and_tearing()` infinite `use_vrr` retry & warn spam on error
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:1084-1098`, `:1543`
- **Impact:** Concrete runtime impact — if `gbm_surface.use_vrr(desired_vrr)` returns `Err` on a DRM panel/driver, `sync_vrr_and_tearing()` repeats the failing DRM ioctl and `tracing::warn!` on every single event-loop iteration indefinitely.
- **Fix sketch:** Track `last_attempted_vrr: Option<bool>` on `ActiveScanout` (cleared on scanout rebuild / VT-switch reset) and only call `use_vrr(desired_vrr)` when `desired_vrr != actual_vrr && last_attempted_vrr != Some(desired_vrr)`; add a unit test for the retry-latch helper. Blast radius: `components/tycho-compositor/src/drm_backend.rs`.
- **Recommended disposition:** `[next-phase]` — high-frequency DRM loop bug introduced in Phase 3E with a small 1-file fix.

### Card 2 — `poll_ipc()` swallows `IpcEvent::OutputsChanged` when `tearing_active` changes
- **Class:** `contract gap` / `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:2020-2060` (with `:641-664`, `drm_backend.rs:1541-1543`)
- **Impact:** Concrete runtime impact — IPC event subscribers (`bar`, `tycho-control` in Phase 4B) never receive `IpcEvent::OutputsChanged` when `tearing_active` toggles via `wp_tearing_control_v1` commit, fullscreen toggle, or lock/unlock, because `poll_ipc()` mutates `output_display.tearing_active` silently before `update_output_hardware_caps()` compares `prev`.
- **Fix sketch:** Broadcast `IpcEvent::OutputsChanged` in `poll_ipc()` whenever `self.output_display.tearing_active` changes (without duplicating when `display_policy_changed` already emitted it), and add a subscriber test covering fullscreen + `TearingHint::Async`. Blast radius: `components/tycho-compositor/src/state.rs`.
- **Recommended disposition:** `[next-phase]` — direct contract gap affecting Phase 4B `bar`/`tycho-control` IPC telemetry; 1-file fix.

### Card 3 — `session-entry` dead `kill_eperm` branch & `hidepid=0` cross-UID zombie regression
- **Class:** `regression` / `test defect`
- **Origin:** `plan`
- **Location:** `session-entry` — `components/session-entry/src/ipc.rs:147-172`, `:192`, `:200-205`, `:787-823`
- **Impact:** Concrete test gap + minor runtime regression — `is_process_alive` returns early on `EPERM` and passes `kill_eperm = false` to `evaluate_proc_stat_result`, making the tested `kill_eperm = true` branch dead code in production and skipping readable `/proc/{pid}/stat` zombie (`'Z'`/`'X'`) checks for other-UID processes under default `hidepid=0`.
- **Fix sketch:** Pass `kill_eperm = true` from `Some(libc::EPERM)` into `evaluate_proc_stat_result`, still reject readable `'Z' | 'X'` states, and ignore `ErrorKind::NotFound` only when `kill_eperm` is true; update unit tests. Blast radius: `components/session-entry/src/ipc.rs`.
- **Recommended disposition:** `[backlog]` — low practical impact in single-user desktop sessions (same UID between session and compositor), though operator may promote to `next-phase` if strict regression-zero policy is preferred.

### Card 4 — DRM hotplug policy retention, unmatched-connector `.first()` fallback, and stale disconnect telemetry
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:1001-1015`, `:1041-1057`, `:1173-1188`, `:1198-1205`
- **Impact:** Concrete runtime impact on multi-profile/hotplug setups — hotplugging to another connector keeps the old connector's VRR/tearing policy, booting on an unlisted connector inherits `output_profiles[0]`'s policy, and disconnecting all outputs leaves stale `vrr_enabled`/`tearing_active` flags.
- **Fix sketch:** Store `output_profiles` on `DrmRuntime`, match strictly by connector name (defaulting unlisted connectors to `Off`/`false`), re-apply matching profile on connector switch in `reconfigure_scanout`, and clear active flags on disconnect. Blast radius: `components/tycho-compositor/src/drm_backend.rs`.
- **Recommended disposition:** `[backlog]` — multi-output/hotplug refinement; single-output primary path works as planned.

### Card 5 — `removable-media` usage text and README still advertise old `/dev` regex
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `removable-media` — `components/removable-media/bin/tycho-removable-media-ctl:28`, `components/removable-media/README.md:31`
- **Impact:** Documentation / `--help` drift only — runtime regex at line 110 accepts `:` and `+`, but `--help` and README still print `^/dev/[A-Za-z0-9._/-]+$`.
- **Fix sketch:** Update regex string in `tycho-removable-media-ctl:28` and `README.md:31` to `^/dev/[A-Za-z0-9._:/+-]+$`. Blast radius: 2 files.
- **Recommended disposition:** `[backlog]` — cosmetic help/doc text drift.

### Card 6 — `screenshot-capture` `cmd_record_start` uses raw `kill -0` instead of `pid_is_alive`
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `screenshot-capture` — `components/screenshot-capture/bin/tycho-capture:701`
- **Impact:** Low edge-case runtime impact — if a recorder exits within 0.1s and remains an unreaped zombie across bash's `sleep 0.1`, raw `kill -0` returns 0 whereas `pid_is_alive` inspects `/proc/$pid/stat` for `'Z'`/`'X'`.
- **Fix sketch:** Replace `kill -0 "$rec_pid" 2>/dev/null` with `pid_is_alive "$rec_pid"`. Blast radius: `components/screenshot-capture/bin/tycho-capture`.
- **Recommended disposition:** `[backlog]` — pre-existing low-risk edge case; pairs naturally with existing backlog item `TASK-0106`.

## Handoff

- **Verdict:** PASS with 2 `next-phase` compositor follow-ups (`BUG-0079`, `BUG-0080`) and 4 `backlog` items; all 6 steps (`STEP 3AA`–`STEP 3AF`) completed cleanly with zero deferrals or amendments.
- **Nebulous stage:** `production` (aligned with plan; no stage transition executed; `production -> post_production` remains scheduled at Phase 5B).
- **Closed `Advances:` items:** `BUG-0072`, `BUG-0073`, `BUG-0074`, `BUG-0075`, `BUG-0076`.
- **Filed `next-phase` (`production`, `pending`):**
  - `BUG-0079` (`tycho-compositor`, `medium`): latch `last_attempted_vrr` on `ActiveScanout` in `drm_backend.rs` so failing `use_vrr()` stops retrying/warning on every DRM loop tick.
  - `BUG-0080` (`tycho-compositor`, `medium`): broadcast `IpcEvent::OutputsChanged` in `state.rs` `poll_ipc()` when `tearing_active` transitions so IPC subscribers (`bar`/`tycho-control`) are notified.
- **Filed `backlog` (`backlog`, `pending`):**
  - `BUG-0081` (`session-entry`, `low`): route `EPERM` into `evaluate_proc_stat_result(..., true, ...)` to remove dead production branch and keep `hidepid=0` zombie rejection.
  - `BUG-0082` (`tycho-compositor`, `low`): retain `output_profiles` across DRM hotplug, drop `.first()` fallback for unlisted connectors, and clear display telemetry on disconnect.
  - `BUG-0083` (`removable-media`, `low`): update `/dev` regex in `tycho-removable-media-ctl:28` usage text and `README.md:31`.
  - `BUG-0084` (`screenshot-capture`, `low`): replace raw `kill -0` in `cmd_record_start` (`tycho-capture:701`) with `pid_is_alive`.
- **Deferred steps to re-split:** None.
- **Next-phase planning note:** Ready for **Phase 4A** (`network` + `sharing`), bundling `BUG-0079` + `BUG-0080` into a single 2-file `tycho-compositor` step (`drm_backend.rs`, `state.rs`) ahead of Phase 4B IPC consumers.
