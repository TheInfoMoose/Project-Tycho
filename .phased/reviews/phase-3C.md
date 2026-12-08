# Phase 3C review

Range: `7399a5de3cb848c82654b5266f902261ae169313..03f77c0088eb25f1cbaa9e789ab360812cfba3a2`

## Independent pass

### Findings

1. **`components/session-entry/src/ipc.rs:138-157` (`is_process_alive`) & `components/session-entry/src/ipc.rs:711-721` (test)** — **`new defect` / `test defect`**
   - **Trigger:** A parent process without an asynchronous `SIGCHLD` reaper (e.g., POSIX `sh`/`dash`, Rust `Command::spawn`, C, or systemd) spawns a compositor and runs `tycho-session wait-ready --socket <PATH> --pid <PID> --timeout-ms <T>`, and the compositor exits while `wait-ready` is polling.
   - **Effect:** The exited child becomes a Linux zombie (`State: Z`) until reaped by the parent after `wait-ready` returns. Because `is_process_alive` only invokes `libc::kill(raw_pid, 0)`, which returns `0` for zombie processes, `wait-ready --pid` treats the dead compositor as alive and hangs for the full `--timeout-ms` before returning `Timeout` instead of failing fast with `CompositorExited` (reproduced via `sh`: 150ms crash blocked for 1501ms on `--timeout-ms 1500`). The unit test at `ipc.rs:711-721` masks this because it calls `child.wait()` before probing `is_process_alive(pid)`.

2. **`components/keyring-secrets/bin/tycho-keyring-init:233-240` (`ensure_fallback_ssh_agent`)** — **`new defect`**
   - **Trigger:** A live fallback `ssh-agent` socket already exists at `${XDG_RUNTIME_DIR}/${TYCHO_SSH_AGENT_SOCK_NAME}`, and `$SSH_ADD_BIN` (`ssh-add`) is missing (`probe_rc=127`) or non-executable (`probe_rc=126`).
   - **Effect:** The condition `[[ "$probe_rc" -ne 0 && "$probe_rc" -ne 1 ]]` treats `127`/`126` the same as `ssh-add` exit `2` (unable to contact agent), unlinking the live socket (`rm -f -- "$fallback_sock"`) and spawning a duplicate `ssh-agent`, breaking existing shells bound to the live socket. Only exit `2` denotes a stale/unreachable agent socket.

3. **`components/power-session/src/ui.rs:408-414` (`run_power_menu` lifecycle)** — **`new defect`**
   - **Trigger:** While `tycho-power-session --menu` is open, the Wayland compositor sends `zwlr_layer_surface_v1.closed` (e.g., output disconnect or compositor-initiated layer teardown).
   - **Effect:** `gtk4-layer-shell` handles `closed` by calling `gtk_window_destroy()`, which emits `destroy` without emitting `close-request`. Because `main_loop.quit()` and `clear_active_window()` are only attached to `connect_close_request` and not `connect_destroy`, `main_loop.run()` never terminates and the process lingers holding the toggle socket.

4. **`components/power-session/src/ui.rs:105-116` (`default_toggle_socket_path`)** — **`new defect`**
   - **Trigger:** `tycho-power-session --menu` is invoked without `--toggle-socket` when `XDG_RUNTIME_DIR` is unset and `UID` is not exported (the default on Linux, where `UID` is an unexported bash shell variable).
   - **Effect:** Falls back to `std::process::id()`, generating a distinct socket path (`tycho-power-session-<pid>.sock`) on every invocation, so a second `--menu` invocation never contacts the running instance and single-instance toggling fails.

5. **`components/power-session/src/ui.rs:349-370` (`button.connect_clicked`)** — **`new defect`**
   - **Trigger:** User clicks `Suspend`, `Reboot`, `Shutdown`, or `Lock` in the GTK 4 popup menu.
   - **Effect:** `dispatcher.execute_action(...)` runs synchronously on the GTK main thread before `win.close()`. For `Suspend` (`systemctl suspend` via `run_output`), the exclusive-keyboard `Layer::Top` popup remains open and frozen until `systemctl` returns (and briefly on resume); for `Lock`, `swaylock` launches before the exclusive-keyboard popup surface is dismissed.

6. **`components/power-session/src/ui.rs:15,303,332` (`MAX_MENU_WIDTH_PX`)** — **`new defect`**
   - **Trigger:** Rendering `tycho-power-session --menu` under large accessibility font/DPI settings.
   - **Effect:** `MIN_MENU_WIDTH_PX` (230) is applied via `width_request`, but `MAX_MENU_WIDTH_PX` (360) is only emitted in `format_menu_dry_run_summary` and never enforced on the GTK container/window (`label.set_max_width_chars(28)` scales with glyph width rather than clamping at 360 logical px).

7. **`components/keyring-secrets/bin/tycho-keyring-init:266`, `components/input-config/bin/tycho-input-apply:341`, `components/desktop-compat/bin/tycho-desktop-compat-init:287-294`** — **`new defect`**
   - **Trigger:** (a) In `tycho-keyring-init` and `tycho-input-apply`, a bare command name (no `/`) for `OO7_BIN` / `FCITX5_BIN` absent from `PATH` when an executable file with the same name exists in `$PWD`. (b) In `tycho-desktop-compat-init`, a directory path containing `/` (e.g., `/tmp`) passed via `TYCHO_GSETTINGS_BIN`, `TYCHO_SYSTEMCTL_BIN`, or `TYCHO_DBUS_UPDATE_BIN`.
   - **Effect:** (a) Passes the `-f && -x` pre-check and then fails execution with exit `127` (not on `PATH`). (b) Passes `[[ -x "$bin" ]]` and fails execution with exit `126` (directory is not executable). Compare `components/display-wallpaper/bin/tycho-wallpaper-daemon:220-230`, which checks both `== */*` and `! -d`.

### What was checked
- Read all diff hunks across all 35 changed code files in `components/{clipboard,desktop-compat,display-wallpaper,greeter,input-config,keyring-secrets,portals-polkit,power-session,session-entry}`.
- Cross-checked `components/display-wallpaper/config/outputs.toml` field-for-field against `components/tycho-compositor/src/output_config.rs::OutputProfileConfig`.
- Cross-checked systemd unit directives (`PartOf=`, `After=`, `WantedBy=`, `Type=`, `RemainAfterExit=`) across all `components/*/systemd/` units.
- Verified offline self-tests pass for all 7 script components (`clipboard`, `greeter`, `keyring-secrets`, `portals-polkit`, `desktop-compat`, `display-wallpaper`, `input-config`).
- Verified `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass for `components/session-entry` and `components/power-session` (both default `gtk4-ui` and `--no-default-features`).
- Scanned all non-lockfile diffs for sensitive data (zero hits) and verified no existing test assertions were weakened or removed.

### What was not checked
- Live Wayland compositor rendering and interactive GTK 4 / `gtk4-layer-shell` popup behavior of `tycho-power-session --menu` (keyboard navigation, `Escape`, focus-out grace window, monitor unplug `closed` event, HiDPI/font scaling).
- Live execution against host `systemd --user`, `dbus-update-activation-environment`, `gsettings` (`org.gnome.desktop.interface`), `fcitx5`, `swaybg`, `oo7-daemon`, or `greetd`/`ReGreet`.
- `tycho-compositor` runtime parsing of `components/display-wallpaper/config/outputs.toml` (only static schema alignment was checked).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract compliance
- **STEP 3O (`session-entry` + `greeter`):** All `Contract & Behavior` and `Must still work` items satisfied (`libc = "0.2"` offline, `ensure_socket_not_in_use`, `SO_PEERCRED` peer-PID check in `wait_for_compositor_ready_for_pid`, `wait-ready --pid <u32>`, `tycho-greeter-session` `dev:ino` + `--pid` ownership guard, mock & real `tycho-session` tests in `tycho-greeter-verify.sh`).
- **STEP 3P (`keyring-secrets`, `clipboard`, `portals-polkit`):** All `Contract & Behavior` and `Must still work` items satisfied (non-blocking `oo7-daemon` launch + missing/crash checks, `ssh-add -l` fallback socket probe + symlink/file refusal, `tycho-clipboard-ctl pick` exit propagation, `org.freedesktop.impl.portal.Secret=gnome-keyring;oo7-portal`, and verifier updates).
- **STEP 3Q (`power-session` GTK 4 `--menu`):** All `Contract & Behavior` and `Must still work` items satisfied (`gtk4-ui` default feature + `--no-default-features`, pure-Rust layout/key/grace helpers, `gtk4-layer-shell` top-right `Layer::Top` / `KeyboardMode::Exclusive`, zero-animation settings & CSS, `acquire_or_toggle`, `--menu` / `--toggle-socket` / `--menu --dry-run`, README, and unit tests).
- **STEP 3R (`display-wallpaper`):** All `Contract & Behavior` items satisfied (`display-wallpaper.conf`, `outputs.toml` aligned with `OutputProfileConfig`, `tycho-wallpaper-daemon`, `tycho-wallpaper.service`, README, and `--self-test`). Zero defects found.
- **STEP 3S (`input-config`):** All `Contract & Behavior` items satisfied (`input.conf`, `tycho-input-apply`, `tycho-input.service`, README, and `--self-test`).
- **STEP 3T (`desktop-compat`):** All `Contract & Behavior` items satisfied (`desktop-compat.conf`, `tycho-mimeapps.list`, `60-tycho-fonts.conf`, `tycho-desktop-compat-init`, `tycho-desktop-compat.service`, README, and `--self-test`).
- **Scope locks, deferrals & amendments:** Zero out-of-scope edits across all 6 steps (35 files total); zero Phase 3C deferrals or amendments.

### Independent finding origins
- **Finding #1 (`ipc.rs` zombie `kill(pid, 0)`):** `plan` — STEP 3O Contract item 2 explicitly specified `libc::kill(pid as libc::pid_t, 0)` without `/proc/<pid>/stat` zombie inspection.
- **Finding #2 (`tycho-keyring-init` `ssh-add` `127`/`126` unlink):** `plan` — STEP 3P Contract item 2 specified unlinking on "Any other non-zero exit (including 2)".
- **Finding #3 (`ui.rs` missing `connect_destroy`):** `coder` — `glib::MainLoop::quit` was wired only to `close-request`, omitting `destroy` (emitted directly by `gtk4-layer-shell` on `closed`).
- **Finding #4 (`ui.rs` `default_toggle_socket_path` PID fallback):** `plan` — STEP 3Q Contract item 2 explicitly specified `uid_or_pid` fallback.
- **Finding #5 (`ui.rs` blocking action before `win.close()`):** `coder` — `button.connect_clicked` runs synchronous `PowerDispatcher::execute_action` before closing the exclusive-keyboard popup window.
- **Finding #6 (`ui.rs` unenforced `MAX_MENU_WIDTH_PX`):** `plan` — STEP 3Q Contract item 2 specified `width_request = MIN_MENU_WIDTH_PX` and `max_width_chars = 28` without a pixel upper clamp.
- **Finding #7 (binary resolution edge cases):** `plan` (`tycho-keyring-init:266`) and `coder` (`tycho-input-apply:341`, `tycho-desktop-compat-init:287-294`).

### Nebulous lifecycle stage check
- `neb --root . stage --json` reports `active_phase = "production"` (`68/108` completed items), matching `STEPPED_IMPLEMENTATION_PLAN.md` (`**Nebulous stage:** production`).
- No release tags exist; Phase 3D (`screenshot-capture`, `removable-media`) and Phase 4 (shell chrome & `tycho-control`) remain in active implementation. **No stage transition proposed.**

### Rocket Bench hierarchy check
- `.rocket/` was untouched in Phase 3C.
- `rktb --path . audit --strict` exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Duplicate check (read-only `neb list --json`)
- Verified zero existing duplicates in `production` or `backlog` for Findings #1–#7.
- Observed that existing `backlog` item `TASK-0086` (`session-entry`: *"Add tycho-session CLI unit tests and exercise tycho-session wait-ready IPC branch in tycho-greeter-verify.sh"*) is now satisfied by STEP 3O.

## Finding Triage Cards

### F1 — `is_process_alive` treats Linux zombies as alive (`wait-ready --pid` hangs until timeout)
- **Class:** `new defect` (`test defect`)
- **Origin:** `plan`
- **Location:** `session-entry` — `components/session-entry/src/ipc.rs:138-157`, `components/session-entry/src/ipc.rs:711-721`
- **Impact:** Concrete runtime impact — non-bash callers (`sh`/`dash`, Rust `Command::spawn`, C, systemd) running `tycho-session wait-ready --pid` hang for the full `--timeout-ms` and report `Timeout` instead of failing fast with `CompositorExited` when the spawned compositor exits before readiness; unit test reaps child before probing.
- **Fix sketch:** On Linux, after `kill(pid, 0) == 0`, inspect `/proc/{pid}/stat` state byte and treat `'Z'`/`'X'` as exited; add an unreaped-child zombie test in `ipc.rs`. Blast radius: 1 file (`components/session-entry/src/ipc.rs`).
- **Recommended disposition:** `[next-phase]` (`medium`) — directly affects the fail-fast guarantee of the newly shipped `wait-ready --pid` CLI contract.

### F2 — `ensure_fallback_ssh_agent` unlinks live socket if `ssh-add` is missing (`rc=127`/`126`)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `keyring-secrets` — `components/keyring-secrets/bin/tycho-keyring-init:233-240`
- **Impact:** Concrete runtime impact — if `ssh-add` is absent or non-executable when a live fallback `ssh-agent` socket exists, `tycho-keyring-init` unlinks the live socket and spawns a duplicate agent, breaking existing shells bound to `SSH_AUTH_SOCK`.
- **Fix sketch:** Only unlink/respawn when `probe_rc == 2` (agent unreachable/stale); on `126`/`127`, fail or warn without deleting the socket, and add a verifier test with a missing `TYCHO_SSH_ADD_BIN`. Blast radius: 2 files (`components/keyring-secrets/bin/{tycho-keyring-init,tycho-keyring-verify.sh}`).
- **Recommended disposition:** `[next-phase]` (`medium`) — destructive unlink of a live socket on minimal systems lacking `ssh-add`.

### F3 — `run_power_menu` never exits `glib::MainLoop` on compositor `zwlr_layer_surface_v1.closed`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `power-session` — `components/power-session/src/ui.rs:408-414`
- **Impact:** Concrete runtime impact — monitor disconnect or compositor layer teardown triggers `gtk_window_destroy()` (`destroy` signal, bypassing `close-request`), leaving `tycho-power-session --menu` running indefinitely and holding its toggle socket.
- **Fix sketch:** Also wire `window.connect_destroy` to `clear_active_window()` + `main_loop.quit()` idempotently. Blast radius: 1 file (`components/power-session/src/ui.rs`).
- **Recommended disposition:** `[next-phase]` (`medium`) — lingering headless process holding the single-instance socket; trivial fix alongside F4.

### F4 — `button.connect_clicked` executes blocking power action before dismissing popup window
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `power-session` — `components/power-session/src/ui.rs:349-370`
- **Impact:** Concrete runtime impact — clicking `Suspend` (`systemctl suspend`) or `Lock` executes synchronously on the GTK main thread before `win.close()`, leaving the exclusive-keyboard `Layer::Top` popup open during suspend/resume and while `swaylock` starts.
- **Fix sketch:** Capture the clicked `PowerAction` in a `Cell<Option<PowerAction>>`, call `win.close()` immediately to dismiss the popup and exit `main_loop.run()`, then dispatch the selected action after `main_loop.run()` returns. Blast radius: 1 file (`components/power-session/src/ui.rs`).
- **Recommended disposition:** `[next-phase]` (`medium`) — visible live-Wayland UX bug on Suspend/Lock; clean fix in the same file as F3.

### F5 — `default_toggle_socket_path` falls back to PID when `XDG_RUNTIME_DIR` and `UID` are unset
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `power-session` — `components/power-session/src/ui.rs:105-116`
- **Impact:** Concrete runtime impact (degraded env only) — on Linux `UID` is not exported to child processes, so with `XDG_RUNTIME_DIR` unset every `--menu` invocation gets a unique `<pid>` socket path, breaking single-instance toggling.
- **Fix sketch:** Read `Uid:` from `/proc/self/status` (or `USER`) before falling back to PID, with a unit test when `XDG_RUNTIME_DIR`/`UID` are unset. Blast radius: 1 file (`components/power-session/src/ui.rs`).
- **Recommended disposition:** `[backlog]` (`low`) — Wayland sessions always require `XDG_RUNTIME_DIR` (optional to fold into Phase 3D if editing `ui.rs` for F3/F4).

### F6 — `MAX_MENU_WIDTH_PX` (360) is unenforced in GTK 4 widget layout
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `power-session` — `components/power-session/src/ui.rs:15,303,332`
- **Impact:** Concrete runtime impact (large-font accessibility edge case) — `label.set_max_width_chars(28)` scales with font metrics and can exceed 360 logical px under very large fonts because `MAX_MENU_WIDTH_PX` is only emitted in `--dry-run`.
- **Fix sketch:** Clamp popup width at `MAX_MENU_WIDTH_PX` in the GTK 4 widget tree (e.g., `set_default_size` / size clamp). Blast radius: 1 file (`components/power-session/src/ui.rs`).
- **Recommended disposition:** `[backlog]` (`low`) — default labels stay well below 360px at normal font scales.

### F7 — Binary pre-checks accept bare `$PWD` filenames or directory paths
- **Class:** `new defect`
- **Origin:** `plan` / `coder`
- **Location:** `keyring-secrets` (`components/keyring-secrets/bin/tycho-keyring-init:266`), `input-config` (`components/input-config/bin/tycho-input-apply:341`), `desktop-compat` (`components/desktop-compat/bin/tycho-desktop-compat-init:287-294`)
- **Impact:** Concrete runtime impact (edge case) — bare `OO7_BIN`/`FCITX5_BIN` matching an executable in `$PWD` (not in `PATH`) passes pre-check then exits `127`; directory path containing `/` in `TYCHO_{GSETTINGS,SYSTEMCTL,DBUS_UPDATE}_BIN` passes `-x` then exits `126`.
- **Fix sketch:** Unify all three on the `tycho-wallpaper-daemon` helper: if `[[ "$bin" == */* ]]`, require `[[ -f "$bin" && -x "$bin" ]]`; else require `command -v "$bin" >/dev/null 2>&1`. Blast radius: 3 files.
- **Recommended disposition:** `[backlog]` (`low`) — narrow edge case; non-blocking.

## Handoff

- **Verdict:** PASS WITH FOLLOW-UPS (`STEP 3O`–`3T` complete, zero regressions, `rktb audit --strict` clean).
- **Nebulous stage:** `production` (no transition; Phase 3D plumbing & Phase 4 shell chrome remain).
- **Closed (21):** `BUG-0057`–`BUG-0062`, `FEAT-0003`, `FEAT-0004`, `FEAT-0005`, `FEAT-0007`, `FEAT-0008`, `FEAT-0009`, `FEAT-0010`, `FEAT-0016`, `FEAT-0020`, `TASK-0007`, `TASK-0011`, `TASK-0017`, `TASK-0018`, `TASK-0019`, `TASK-0086`.
- **Next-phase (`production`, `pending`, `medium`):**
  - `BUG-0065` (`session-entry`): `is_process_alive` must reject Linux zombie (`Z`/`X`) processes via `/proc/{pid}/stat` + unreaped-child test.
  - `BUG-0066` (`keyring-secrets`): `ensure_fallback_ssh_agent` must only unlink/respawn on `ssh-add` exit `2` (preserve live socket on `126`/`127`).
  - `BUG-0067` (`power-session`): wire `window.connect_destroy` to `clear_active_window` + `main_loop.quit()` for compositor `zwlr_layer_surface_v1.closed`.
  - `BUG-0068` (`power-session`): close/dismiss popup window before executing blocking `PowerDispatcher::execute_action` (`Suspend`/`Lock`).
- **Backlog (`backlog`, `pending`, `low`):**
  - `BUG-0069` (`power-session`): `default_toggle_socket_path` PID fallback when `XDG_RUNTIME_DIR`/`UID` unset.
  - `BUG-0070` (`power-session`): enforce `MAX_MENU_WIDTH_PX` (360) in GTK 4 layout.
  - `BUG-0071` (`keyring-secrets`): unify binary pre-checks (`== */*` + `-f && -x`) across `keyring-secrets`, `input-config`, `desktop-compat`.
- **Deferred steps:** None.
- **Decisions for Phase 3D `phase-plan`:** Pair fixes for `BUG-0065`–`BUG-0068` with final Phase 3 plumbing (`screenshot-capture` `FEAT-0019`/`TASK-0016`, `removable-media` `FEAT-0018`/`TASK-0021`).
