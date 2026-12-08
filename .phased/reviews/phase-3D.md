# Phase 3D review

Range: `110340426edc5a0575ebd5b0d7e04f1db3fcf3d6..ff6a6106831127dd4782a540d6902d6dc36b9297`

## Independent pass

### Traced scope
- Read every diff hunk in full across all changed code, script, config, and `.rocket/` files (`audio-media`, `keyring-secrets`, `power-session`, `removable-media`, `screenshot-capture`, `session-entry`, `network`, `sharing`, `tycho-files`, and `.rocket/`).
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` on `components/power-session` (default and `--no-default-features`) and `components/session-entry`, plus `--self-test` scripts for `audio-media`, `keyring-secrets`, `removable-media`, and `screenshot-capture` (all exited 0).
- Scanned the full diff for sensitive data (IPs, hostnames, emails, personal paths, secrets/tokens): zero findings.

### Findings

1. **`components/power-session/src/main.rs:320-373`, `components/power-session/src/actions.rs:678-705` — `--key power-profile-cycle --dry-run` mutates real `platform_profile` sysfs file when `power_profile_backend = "sysfs"`** (`new defect`)
   - **Trigger:** Configure `power_profile_backend = "sysfs"` (with `platform_profile_sysfs_path` pointing to a writable file or sysfs node) and run `tycho-power-session --config <path> --key power-profile-cycle --dry-run`.
   - **Effect:** `main.rs` only short-circuits `CliMode::Profile(_)` under `opts.dry_run`, letting `CliMode::Key(HardwareKey::PowerProfileCycle)` execute `PowerDispatcher::cycle_power_profile()` with `DryRunActionRunner`. Because `get_power_profile_sysfs()` and `set_power_profile_sysfs()` call `std::fs::read_to_string` and `std::fs::write` directly instead of routing through `ActionRunner`, `--dry-run` actually overwrites `platform_profile_sysfs_path` (reproduced: file changed from `balanced` to `performance` during `--dry-run`) or fails with `ENOENT`/`EACCES` on systems without ACPI `platform_profile`.

2. **`components/screenshot-capture/bin/tycho-capture:736-749` — `record stop` deletes PID file and reports `stopped=1` (exit 0) even when the recorder is still running** (`new defect`)
   - **Trigger:** Run `tycho-capture record stop` while the active recorder process takes >3.0s to flush/mux on `SIGINT` or ignores `SIGINT`.
   - **Effect:** After 30 iterations (`3.0s`), `cmd_record_stop` unconditionally executes `rm -f -- "$PID_FILE"`, prints `stopped=1 output=...`, and exits `0` while `$STATE_PID` is still alive (reproduced: `stop_rc=0`, `pid_still_alive=YES`, `pid_file_exists=NO`). This orphans the running recorder, causes `record status` to falsely report `recording=0`, prevents subsequent `record stop` calls from stopping it, and allows `record start` to launch a duplicate concurrent recorder.

3. **`components/removable-media/bin/tycho-removable-media-ctl:110` — `validate_block_dev` rejects valid `/dev/disk/by-id/` and `/dev/disk/by-path/` paths containing colons** (`new defect`)
   - **Trigger:** Invoke `tycho-removable-media-ctl <mount|unmount|eject> /dev/disk/by-id/usb-SanDisk_Ultra-0:0-part1` (or any `/dev/disk/by-path/pci-0000:00:14.0-...` udev symlink).
   - **Effect:** The regex `^/dev/[A-Za-z0-9._/-]+$` rejects `:`, exiting `2` (`invalid block device path`) on standard stable UDisks2/udev block device paths (reproduced).

4. **`components/power-session/src/ui.rs:416-455` — Deferred GTK 4 menu action runs without flushing Wayland/GDK display teardown** (`new defect`)
   - **Trigger:** Click a blocking or lock action (e.g., `Suspend` via synchronous `systemctl suspend`, or `Lock` via `swaylock`) in `run_power_menu`.
   - **Effect:** `button.connect_clicked` calls `win.close()`, whose `connect_close_request` synchronously calls `main_loop.quit()`. `main_loop.run()` exits without running another `GMainContext` cycle or calling `gdk::Display::default().map(|d| d.flush())` / `sync()`. Because `gdk::Display` remains alive globally, the queued `zwlr_layer_surface_v1.destroy`/`wl_surface.destroy` requests can remain unflushed in `libwayland-client`'s outbound buffer while `run_deferred_menu_action` blocks on `systemctl suspend` or races `swaylock` (`ext-session-lock-v1`) against an apparently still-mapped `KeyboardMode::Exclusive` layer surface.

5. **`components/session-entry/src/ipc.rs:161-189` — `is_process_alive` regresses `EPERM` handling on Linux `/proc` mounted with `hidepid=2`** (`regression`)
   - **Trigger:** Call `is_process_alive(pid)` for an existing process owned by another UID when `/proc` is mounted with `hidepid=2`/`hidepid=invisible`.
   - **Effect:** Previously, `kill(pid, 0)` returning `EPERM` returned `Ok(())` immediately (matching the function's doc comment). Now it falls through to `fs::read_to_string(format!("/proc/{pid}/stat"))`, which returns `ErrorKind::NotFound` under `hidepid=2` while `/proc/self` exists, causing `is_process_alive` to return `Err("process {pid} is no longer running")` instead of `Ok(())`.

6. **`components/screenshot-capture/bin/tycho-capture:304,693-694` — Predictable un-namespaced `/tmp` fallback PID path and check-then-write TOCTOU** (`new defect`)
   - **Trigger:** Run `tycho-capture record start|stop|status` when `XDG_RUNTIME_DIR` is unset on a multi-user host.
   - **Effect:** `PID_FILE` falls back to world-writable `/tmp/tycho-capture-record.pid` without UID scoping (unlike `power-session`), enabling cross-user collisions or symlink/file placement races between `check_pid_file_safe` and `>"$PID_FILE"`.

7. **`components/power-session/src/actions.rs:605-615` — `cycle_power_profile` can pick an unsupported profile when active profile is absent from `available`** (`new defect`)
   - **Trigger:** `get_power_profile` returns a non-empty `status.available` subset that does not contain `status.profile` (for example, `available = [PowerSaver]` while `status.profile = Performance`).
   - **Effect:** The `else` branch returns `status.profile.next()` (`Balanced`) instead of `status.available[0]`, which `set_power_profile_sysfs` then immediately rejects as unsupported.

8. **`components/screenshot-capture/bin/tycho-capture-verify.sh` — Untested live capture/recording branches** (`test defect`)
   - **Trigger:** Inspection of self-test coverage in `tycho-capture-verify.sh`.
   - **Effect:** The verifier never exercises live `--clipboard` (stdout pipe to `wl-copy`), live `--save` (verifying `wl-copy` is skipped), immediate recorder exit failure in `record start`, or stubborn/timeout behavior in `record stop` (allowing Finding 2 to pass undetected).

### Not checked
- Live Wayland / `tycho-compositor` graphical execution of `tycho-power-session --menu` (GTK 4 + `gtk4-layer-shell`), `grim`/`slurp`/`wf-recorder`/`wl-copy`, live `udiskie`/`udisks2` hardware hotplug, live `PipeWire`/`WirePlumber 0.5` daemon config parsing (no live Wayland/PipeWire/UDisks2 session in this sandbox).
- `rktb audit --strict`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.tracker/`, `.phased/`, and `.orrery/` (deferred to post-seal Contract pass per blind-review protocol).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification (`STEP 3U` – `STEP 3Z`)
- **All 6 Phase 3D steps completed with zero deferrals and zero amendments** (`.phased/deferred/` has no `3U`–`3Z` entries; `.phased/amendments/` does not exist).
- **Scope isolation:** All diffs in `11034042..ff6a6106` stay strictly inside each step's `ALLOWED_FILES` plus Orrery/tracker step-closure commits under `.tracker/`.
- **`STEP 3U` (`TASK-0100` — `BUG-0065`, `BUG-0066`):** Met all contract items (`parse_proc_stat_state`, `/proc/{pid}/stat` `'Z'`/`'X'` rejection + zombie test in `session-entry`, `case "$probe_rc"` exit `0|1` / `2` / `*` warning + sub-test `(f)` in `keyring-secrets`). Existing tests and `tycho-keyring-verify.sh --self-test` pass.
- **`STEP 3V` (`TASK-0101` — `BUG-0067`, `BUG-0068`, `D9` Power Profiles):** Met all contract items (`connect_destroy`, `run_deferred_menu_action`, `PowerProfile` + `PowerProfileBackendKind` + `PowerProfileStatus`, `OsdEvent::PowerProfile`, `HardwareKey::PowerProfileCycle`, `--profile` CLI, default and `--no-default-features` clippy/tests green), with coder defects in `--key power-profile-cycle --dry-run` sysfs mutation (Finding 1) and `cycle_power_profile` fallback (Finding 7), plus plan-originated omission of `gdk::Display::flush()` before deferred action execution (Finding 4).
- **`STEP 3W` (`TASK-0102` — `FEAT-0019`, `TASK-0016`):** Met all contract items (`screenshot-capture.conf`, `tycho-capture`, `tycho-capture-verify.sh` 47/47 pass, `README.md`), with plan-originated defects in `record stop` unconditional PID removal on timeout (Finding 2), un-namespaced `/tmp` PID fallback (Finding 6), and missing live-branch coverage in `--self-test` (Finding 8).
- **`STEP 3X` (`TASK-0103` — `FEAT-0018`, `TASK-0021`):** Met all contract items (`removable-media.conf`, `tycho-removable-media.service`, `tycho-removable-media-daemon`, `tycho-removable-media-ctl`, `tycho-removable-media-verify.sh`, `README.md`), with plan-originated regex defect rejecting `:` in `/dev/disk/by-id/` and `/dev/disk/by-path/` paths (Finding 3).
- **`STEP 3Y` (`TASK-0104` — `D9` `audio-media`):** Fully met all contract items (`pipewire-tycho.conf`, `wireplumber-bluetooth-tycho.conf`, `wireplumber-tycho.conf` `"256/48000"`, `tycho-audio-verify.sh --self-test`, `README.md`). Verified `Must still work`: `components/audio-media` Rust crate (`tycho-audio-ctl`) passes `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (3/3 tests).
- **`STEP 3Z` (`TASK-0105` — `D7`, `D8`, `D10`, `D11` `.rocket/` & scaffolds):** Fully met all contract items (`network`, `sharing`, `tycho-files` manifests + READMEs; `parent_id = "desktop"` on all 24 child `.rocket/components/*.toml`; `desktop.toml` untouched with 0 `parent_id`; 24 `kind = "contains"` edges + 8 functional edges in `.rocket/project.toml`).

### Rocket Bench hierarchy check
- `rktb --path . audit --strict` exited `0` with **zero `[ERROR]`** findings and **zero `[WARN] HierarchyDrift`** lines.
- Verified counts: `24` `kind = "contains"` edges in `.rocket/project.toml`, `24` child `.rocket/components/*.toml` files with `parent_id = "desktop"`, `0` `parent_id` on `.rocket/components/desktop.toml`.
- Expected follow-up note: `rktb audit --strict` emits 3 `[WARN]` notices for unpushed local features on `network`, `sharing`, and `tycho-files` (expected per `STEP 3Z` `pushed = false`); run `rktb --path . push` before Phase 4A/5A planning to create their `neb` scopes and `FEAT-*` items.

### Nebulous lifecycle stage check
- `neb --root . stage --json`: `active_phase = "production"` (`pre_production` 56/56 closed; `production` 94/118 closed; `post_production` 0/0; `backlog` 2/30 closed).
- Plan header: `**Nebulous stage:** production`; git tags: none.
- `### Future phases` keeps Phases 3E, 4A, 4B, and 5A in `production`, transitioning `production -> post_production` only at Phase 5B (DE v1.0 feature-complete milestone / RC tag).
- **Stage verdict:** Active stage `production` is aligned; **no lifecycle stage transition is due**.

### Finding origins
- **Finding 1** (`power-session` `--key power-profile-cycle --dry-run` mutates sysfs): **`coder`** (`STEP 3V` required `--dry-run` non-mutation; `main.rs` short-circuited `--profile` only while `actions.rs` wrote sysfs outside `ActionRunner`).
- **Finding 2** (`screenshot-capture` `record stop` unlinks PID file & reports `stopped=1` exit `0` while recorder is still alive): **`plan`** (`STEP 3W` contract line 4173 specified polling up to 3s then unconditionally removing the state file and printing `stopped=1`).
- **Finding 3** (`removable-media` `validate_block_dev` rejects `:` in `/dev/disk/by-id/` and `/dev/disk/by-path/`): **`plan`** (`STEP 3X` contract line 4256 specified `^/dev/[A-Za-z0-9._/-]+$`).
- **Finding 4** (`power-session` `run_power_menu` omits `gdk::Display::flush()` before deferred action execution): **`plan`** (`STEP 3V` contract line 4058 specified dropping `window`/`toggle_guard` then running the deferred action without flushing GDK/Wayland).
- **Finding 5** (`session-entry` `is_process_alive` regresses `EPERM` under Linux `/proc` `hidepid=2`): **`plan`** (`STEP 3U` contract lines 3987–3989 specified reading `/proc/{pid}/stat` after `EPERM` and returning `Err` on `ErrorKind::NotFound`).
- **Finding 6** (`screenshot-capture` un-namespaced `/tmp/tycho-capture-record.pid` fallback + TOCTOU): **`plan`** (`STEP 3W` contract line 4171 specified `${XDG_RUNTIME_DIR:-/tmp}/tycho-capture-record.pid`).
- **Finding 7** (`power-session` `cycle_power_profile` falls back to `status.profile.next()` instead of `status.available[0]`): **`coder`**.
- **Finding 8** (`screenshot-capture` `tycho-capture-verify.sh` untested live branches): **`plan`** (`STEP 3W` contract line 4176 only required live `--both`, selector failure, and happy-path stop).

### Proposed `Advances:` items to close
- `BUG-0065` (`session-entry`, `STEP 3U`) — Linux zombie `'Z'`/`'X'` rejection in `is_process_alive` verified.
- `BUG-0066` (`keyring-secrets`, `STEP 3U`) — `ssh-add` exit `126`/`127` fallback socket preservation verified.
- `BUG-0067` (`power-session`, `STEP 3V`) — GTK 4 `connect_destroy` teardown handler added.
- `BUG-0068` (`power-session`, `STEP 3V`) — post-dismissal `run_deferred_menu_action` dispatch added (Wayland flush follow-up tracked via Finding 4).
- `FEAT-0019` & `TASK-0016` (`screenshot-capture`, `STEP 3W`) — component integrated and self-tested (stop-timeout defect tracked via Finding 2).
- `FEAT-0018` & `TASK-0021` (`removable-media`, `STEP 3X`) — component integrated and self-tested (colon path regex fix tracked via Finding 3).

## Finding Triage Cards

### Card 1 — `power-session`: `--key power-profile-cycle --dry-run` mutates live `platform_profile` sysfs file
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `power-session` (`components/power-session/src/main.rs:320-373`, `components/power-session/src/actions.rs:678-705`)
- **Impact:** Concrete runtime safety defect — passing `--key power-profile-cycle --dry-run` when `power_profile_backend = "sysfs"` actually overwrites `platform_profile_sysfs_path` (reproduced) or fails with `ENOENT`/`EACCES` on systems without ACPI `platform_profile`.
- **Fix sketch:** Either intercept `CliMode::Key(HardwareKey::PowerProfileCycle)` in `main.rs` under `opts.dry_run`, or route sysfs read/write through `ActionRunner` so `DryRunActionRunner` never touches the filesystem; add a regression test. Blast radius: `components/power-session/src/{main,actions}.rs` (1–2 files).
- **Recommended disposition:** **`next-phase`** (`severity: medium`) — breaks `--dry-run` non-mutation invariant before Phase 4B `bar`/`tycho-control` wires power profile keys.

### Card 2 — `screenshot-capture`: `record stop` deletes PID file and exits 0 while recorder is still alive
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `screenshot-capture` (`components/screenshot-capture/bin/tycho-capture:736-749`)
- **Impact:** Concrete runtime defect — if `wf-recorder` takes >3.0s to flush/mux an MP4/MKV or ignores `SIGINT`, `record stop` deletes `$PID_FILE`, prints `stopped=1`, and exits `0` while the recorder stays running (reproduced), orphaning the process and breaking `record status` / double-start protection.
- **Fix sketch:** After the 3s wait loop, re-check `kill -0 "$STATE_PID"`; if still alive, keep `$PID_FILE`, print a diagnostic to stderr, and exit `1` (or support `--force` / `SIGTERM` escalation). Add a stubborn-recorder test in `tycho-capture-verify.sh`. Blast radius: `components/screenshot-capture/bin/{tycho-capture,tycho-capture-verify.sh}` (2 files).
- **Recommended disposition:** **`next-phase`** (`severity: medium`) — prevents orphaned screen recorders and broken PID state on real recordings.

### Card 3 — `removable-media`: `validate_block_dev` rejects valid `/dev/disk/by-id/` and `/dev/disk/by-path/` colon paths
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `removable-media` (`components/removable-media/bin/tycho-removable-media-ctl:110`)
- **Impact:** Concrete runtime defect — standard udev/UDisks2 stable paths such as `/dev/disk/by-id/usb-SanDisk_Ultra-0:0-part1` and `/dev/disk/by-path/pci-0000:00:14.0-...` contain `:` and fail with exit `2` (reproduced).
- **Fix sketch:** Allow `:` (and `+`/`@` if desired, while still rejecting `..` and shell metacharacters) in `validate_block_dev`: `^/dev/[A-Za-z0-9._:/-]+$`, and add a `by-id` dry-run case to `tycho-removable-media-verify.sh`. Blast radius: `components/removable-media/bin/{tycho-removable-media-ctl,tycho-removable-media-verify.sh}` (2 files).
- **Recommended disposition:** **`next-phase`** (`severity: medium`) — ensures `bar` and `tycho-files` can pass stable `/dev/disk/by-id/*` device paths.

### Card 4 — `power-session`: `run_power_menu` omits `gdk::Display::flush()` before deferred action execution
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `power-session` (`components/power-session/src/ui.rs:416-455`)
- **Impact:** Concrete Wayland runtime race — `main_loop.quit()` runs synchronously inside `connect_close_request`, so `zwlr_layer_surface_v1.destroy`/`wl_surface.destroy` can sit unflushed in libwayland's client buffer while `systemctl suspend` blocks synchronously or `swaylock` requests `ext-session-lock-v1`.
- **Fix sketch:** After `drop(window);` and before `run_deferred_menu_action(...)`, call `if let Some(display) = gdk::Display::default() { display.sync(); }` (or `display.flush()`). Blast radius: `components/power-session/src/ui.rs` (1 file).
- **Recommended disposition:** **`next-phase`** (`severity: medium`) — tiny 3-line fix co-located with Card 1 in `power-session` that completes `BUG-0068`'s Wayland teardown guarantee.

### Card 5 — `session-entry`: `is_process_alive` regresses `EPERM` handling under Linux `/proc` `hidepid=2`
- **Class:** `regression`
- **Origin:** `plan`
- **Location:** `session-entry` (`components/session-entry/src/ipc.rs:161-189`)
- **Impact:** Concrete edge-case regression vs. `<base>` and doc comment — under `/proc` `hidepid=2`, cross-UID `kill(pid, 0) == EPERM` followed by `/proc/{pid}/stat` `ENOENT` returns `Err` instead of `Ok(())`. Low practical impact in `tycho-session` because the monitored compositor runs under the same UID (`rc == 0`).
- **Fix sketch:** Return `Ok(())` immediately on `Some(libc::EPERM)` (or only treat `/proc/{pid}/stat` `NotFound` as dead when `rc == 0`). Blast radius: `components/session-entry/src/ipc.rs` (1 file).
- **Recommended disposition:** **`backlog`** (`severity: low`) — does not affect same-UID session startup; promote to `next-phase` if you prefer zero regressions in `backlog`.

### Card 6 — `screenshot-capture`: Predictable un-namespaced `/tmp` fallback PID path and check-then-write TOCTOU
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `screenshot-capture` (`components/screenshot-capture/bin/tycho-capture:304,693-694`)
- **Impact:** Low-probability multi-user hazard — only triggers when `XDG_RUNTIME_DIR` is unset, where `/tmp/tycho-capture-record.pid` is un-namespaced by UID and written via `>"$PID_FILE"` after `check_pid_file_safe`.
- **Fix sketch:** Scope `/tmp` fallback to `/tmp/tycho-capture-${UID:-$(id -u)}-record.pid` (or a `0700` per-UID subdir) and write atomically via `mktemp` + `mv`. Blast radius: `components/screenshot-capture/bin/{tycho-capture,tycho-capture-verify.sh}` (2 files).
- **Recommended disposition:** **`backlog`** (`severity: low`) — matches sibling `BUG-0064` (`lock-idle`) already parked in `backlog`.

### Card 7 — `power-session`: `cycle_power_profile` falls back to `status.profile.next()` when active profile is absent from `available`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `power-session` (`components/power-session/src/actions.rs:605-615`)
- **Impact:** Narrow hardware edge case — if firmware reports a current profile not listed in a restricted non-empty `status.available` list (e.g., `available = [PowerSaver]`, `profile = Performance`), cycling picks `Balanced` instead of `status.available[0]`, failing immediately in `set_power_profile_sysfs`.
- **Fix sketch:** Change the `else` branch in `cycle_power_profile` to `status.available[0]` when `status.available` is non-empty, and add a unit test. Blast radius: `components/power-session/src/actions.rs` (1 file).
- **Recommended disposition:** **`backlog`** (`severity: low`) — trivial edge case; easy to fold in if touching `actions.rs` for Card 1, otherwise safe in `backlog`.

### Card 8 — `screenshot-capture`: `tycho-capture-verify.sh` omits live tests for `--clipboard`, `--save`, and immediate recorder crash
- **Class:** `test defect`
- **Origin:** `plan`
- **Location:** `screenshot-capture` (`components/screenshot-capture/bin/tycho-capture-verify.sh`)
- **Impact:** Test coverage gap — live `--clipboard` stdout piping to `wl-copy`, live `--save` skipping `wl-copy`, immediate recorder exit failure, and stubborn `record stop` timeout are untested.
- **Fix sketch:** Add mock tests for live `--clipboard`, live `--save`, and immediate-exit recorder failure to `tycho-capture-verify.sh` (stubborn stop timeout test covered by Card 2). Blast radius: `components/screenshot-capture/bin/tycho-capture-verify.sh` (1 file).
- **Recommended disposition:** **`backlog`** (`severity: low`) — non-blocking test hardening.

## Handoff

- **Verdict:** PASS WITH FOLLOW-UPS (`STEP 3U`–`3Z` all complete, zero deferrals/amendments; `rktb audit --strict` 0 errors, 0 `HierarchyDrift`).
- **Nebulous stage:** `production` (active, aligned; no stage transition due until Phase 5B).
- **Closed `Advances:` items:** `BUG-0065`, `BUG-0066`, `BUG-0067`, `BUG-0068`, `FEAT-0019`, `TASK-0016`, `FEAT-0018`, `TASK-0021`.
- **Next-phase (`production`, pending — 5 items):**
  - `BUG-0072` [medium] (`power-session`): `--key power-profile-cycle --dry-run` mutates live `platform_profile` sysfs file.
  - `BUG-0073` [medium] (`screenshot-capture`): `record stop` deletes PID file and exits 0 while recorder is still alive.
  - `BUG-0074` [medium] (`removable-media`): `validate_block_dev` rejects colons (`:`) in `/dev/disk/by-id/` and `/dev/disk/by-path/` paths.
  - `BUG-0075` [medium] (`power-session`): `run_power_menu` omits `gdk::Display::flush()`/`sync()` before executing deferred actions.
  - `BUG-0076` [low] (`session-entry`): `is_process_alive` regresses `EPERM` handling under Linux `/proc` `hidepid=2`.
- **Backlog (`backlog`, pending — 3 items):**
  - `BUG-0077` [low] (`screenshot-capture`): un-namespaced `/tmp` PID fallback + TOCTOU.
  - `BUG-0078` [low] (`power-session`): `cycle_power_profile` falls back to `profile.next()` instead of `available[0]`.
  - `TASK-0106` [low] (`screenshot-capture`): add live `--clipboard`, `--save`, and immediate recorder crash self-tests.
- **Deferred steps to re-split:** None.
- **Decisions / pre-Phase 4A action:** Run `rktb --path . push` before Phase 4A/5A planning to register unpushed scaffolds (`network`, `sharing`, `tycho-files`) in `.tracker/`. Next planned phase: **Phase 3E** (`tycho-compositor` VRR + `wp-tearing-control-v1`, `Carbon` escalation candidate) + optional 1-step cleanup for `BUG-0072`–`BUG-0076`.
