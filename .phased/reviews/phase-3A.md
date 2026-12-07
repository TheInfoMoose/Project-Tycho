# Phase 3A review

Range: `0e43f0ceb73e86ccb9cb5b6113540f35c166bad8..46f3c2ec7ac2978a6a4c18e369e1c51cda644b44`

## Independent pass

### Summary of traced changes
- Inspected full diffs across all 29 changed files under `components/tycho-compositor/`, `components/greeter/`, `components/session-entry/`, `components/power-session/`, and `components/audio-media/`.
- Verified `CARGO_NET_OFFLINE=true cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass on `tycho-compositor` (50 tests), `audio-media` (3 tests), `power-session` (6 tests), and `session-entry` (2 tests), and `components/greeter/bin/tycho-greeter-verify.sh --self-test` exits 0.
- Verified cross-component wire contracts (`tycho-compositor` JSON v1 IPC vs. `tycho-session` and `tycho-power-session`; `tycho-power-session` CLI flags/JSON parsing vs. `tycho-audio-ctl`; `tycho-greeter-session` vs. `tycho-session wait-ready` and `tycho-compositor`).
- Verified zero regressions in `tycho-compositor` (`wayland_display` populated in headless, DRM via `init_headless_compositor`, and winit; `ClickGrab` properly unset in `clear_session_lock_interrupted_state`; zero loosened or deleted assertions) and zero sensitive data or internal paths in the diff.

### Findings

1. **`components/greeter/bin/tycho-greeter-session:86-88,115-123,137-139` — `new defect`**
   - **Trigger:** (a) Running `tycho-greeter-session --dry-run` when `XDG_RUNTIME_DIR` is already set and `$XDG_RUNTIME_DIR/tycho-greeter-compositor.sock` already exists; or (b) running `tycho-greeter-session` when `$XDG_RUNTIME_DIR/tycho-greeter-compositor.sock` is a pre-existing regular file/symlink or an already-active greeter socket.
   - **Effect:** `trap 'cleanup' EXIT` is registered at line 95 before `--dry-run`, `GREETER_SOCK` is set at line 115 before `--dry-run` exits at line 122, and `cleanup()` runs `rm -f -- "$GREETER_SOCK"` unconditionally without checking whether this invocation owns the socket or whether the path is a non-symlink Unix socket. Reproduced directly: running `XDG_RUNTIME_DIR="$TMPD" tycho-greeter-session --dry-run` deletes a pre-existing file at `$TMPD/tycho-greeter-compositor.sock`. In normal mode, if a non-socket file exists at `$GREETER_SOCK`, the compositor rejects it with `NotASocket`, the script exits 1, and `cleanup()` deletes the regular file anyway; if a live compositor already listens on `$GREETER_SOCK`, line 137 (`if [[ -S "$GREETER_SOCK" ]]; then rm -f -- "$GREETER_SOCK"; fi`) unlinks the live socket before `tycho-compositor` can reject it with `SocketInUse`.

2. **`components/audio-media/config/wireplumber-tycho.conf:49-65` — `new defect`**
   - **Trigger:** Installing `wireplumber-tycho.conf` into `/etc/wireplumber/wireplumber.conf.d/50-tycho.conf` (as documented at lines 2–3) under WirePlumber 0.5.
   - **Effect:** The `node.rules = [ ... ]` section intended to set `node.pause-on-idle = false` for `Video/Source` and `Stream/Input/Video` screencast/video nodes is silently ignored by WirePlumber 0.5. Verified against `/usr/share/wireplumber/scripts/`: WirePlumber 0.5 reads `monitor.alsa.rules`, `monitor.v4l2.rules`, `monitor.libcamera.rules`, `stream.rules`, etc., whereas `node.rules` is a PipeWire daemon (`pipewire.conf`) section.

3. **`components/session-entry/src/main.rs:355-374` — `new defect`**
   - **Trigger:** Running `tycho-session start` when the spawned `tycho-compositor` process exits immediately (e.g., DRM/backend startup failure, or another live compositor already holds `--socket`).
   - **Effect:** `wait_for_compositor_ready` polls `--socket` without calling `child.try_wait()`. On an immediate compositor crash, `tycho-session start` stalls for the full `--timeout-ms` (default 10 s) and reports a generic timeout instead of the compositor's exit status. If another live compositor is already listening on `--socket`, the newly spawned child exits with `SocketInUse`, yet `wait_for_compositor_ready` succeeds against the pre-existing compositor, propagates that other compositor's `WAYLAND_DISPLAY`, starts `tycho-session.target`, runs the startup profile against the wrong compositor, and then immediately tears down `tycho-session.target` when `child.wait()` returns the failed child status.

4. **`components/session-entry/src/lib.rs:183-200` (sibling: `components/power-session/src/actions.rs:294-306`) — `new defect`**
   - **Trigger:** `tycho-session start` spawns startup-profile processes via `SystemProcessRunner::spawn_detached` and blocks in `child.wait()` (`main.rs:403`) for the full desktop session lifetime; any spawned startup app or helper exits.
   - **Effect:** `spawn_detached` drops the `std::process::Child` handle without double-forking or reaping on a background thread. Because `tycho-session` remains alive as parent until logout, exited startup-profile children accumulate as unreaped zombie (`<defunct>`) processes for the duration of the session. The sibling `SystemActionRunner::spawn_detached` in `power-session/src/actions.rs:294-306` uses the same pattern (benign in the one-shot CLI today, but will leak zombies if reused inside a long-lived GUI daemon).

5. **`components/session-entry/src/main.rs:122-533` & `components/greeter/bin/tycho-greeter-verify.sh:84,152` — `test defect`**
   - **Trigger:** Executing the test suites for `session-entry` and `greeter`.
   - **Effect:** (a) `components/session-entry/src/main.rs` has zero unit tests (`0 passed` for the binary crate), leaving `parse_args_from`, `run_start`, `run_apply_profile`, and `run_exit` unverified; (b) `components/greeter/bin/tycho-greeter-verify.sh:152` forces `TYCHO_GREETER_SESSION_CLI="/nonexistent/tycho-session"`, so the primary `tycho-session wait-ready` IPC discovery path (`tycho-greeter-session:146-161`) is never exercised by `--self-test`, and line 84 runs `--dry-run` only under `env -u XDG_RUNTIME_DIR` (which masked Finding #1).

### Not checked
- Live boot / VT handoff under real `greetd`, `ReGreet`, PAM (`pam_securetty.so`, `pam_systemd.so`, `pam_gnome_keyring.so`), and `systemd --user` (`tycho-session.target` / `tycho-audio.target`).
- Runtime validation of `components/greeter/config/regreet.toml` against a real `regreet` binary.
- Live `wpctl`, `brightnessctl`, `playerctl`, `swaylock`, and PipeWire/WirePlumber hardware audio/screencast sessions.
- `tycho-compositor` compilation under non-default Cargo feature flags (`--features drm-kms`, `--features xwayland`) because `drm_backend.rs` and `xwayland_bridge.rs` were unchanged in this phase.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract check (`STEP 3A`–`STEP 3F`)
- **STEP 3A (`BUG-0048`, `FEAT-0024`):** Met. `pointer.unset_grab` is called before clearing pointer focus in `clear_session_lock_interrupted_state()`, all three callers route through it, and `session_lock_unsets_active_click_grab_and_blocks_leaks` satisfies every contracted assertion.
- **STEP 3B (`FEAT-0020`):** Met. Backwards-compatible `#[serde(default)] pub wayland_display: Option<String>` is exposed on `CompositorStateSnapshot`, populated across `headless`, `drm-kms` (via `init_headless_compositor`), and `winit`, with both contracted unit tests passing.
- **STEP 3C (`FEAT-0008`):** Partially met — `greetd.toml`, `regreet.toml`, `pam/greetd`, `tycho-greeter-session`, and `tycho-greeter-verify.sh` are in place and `--self-test` passes, **but** Finding #1 is a contract gap: `--dry-run` violates "without executing them" by unlinking an existing `$XDG_RUNTIME_DIR/tycho-greeter-compositor.sock` in the `EXIT` trap, error-exit cleanup deletes non-socket files, and pre-launch `rm -f` unlinks live sockets. Finding #5(b) notes `--self-test` skips the primary `tycho-session wait-ready` IPC branch.
- **STEP 3D (`FEAT-0020`, `FEAT-0021`, `TASK-0007`):** Met on contracted API/tests (`tycho-session` crate, `tycho.desktop`, `tycho-session.target`, offline `Cargo.lock`, zero path deps, both unit tests pass). Validator let through Finding #3 (`run_start` does not check `child.try_wait()` during readiness polling), Finding #4 (`spawn_detached` leaks zombie children for session lifetime), and Finding #5(a) (`src/main.rs` has zero unit tests).
- **STEP 3E (`FEAT-0001`):** Partially met — `tycho-audio.target` and `tycho-audio-ctl` satisfy all contracted APIs and tests, **but** Finding #2 is a contract gap: `wireplumber-tycho.conf:49-65` uses PipeWire's `node.rules` section, which WirePlumber 0.5 silently ignores instead of applying screencast/video rules.
- **STEP 3F (`FEAT-0017`, advances `FEAT-0016`, `TASK-0017`):** Met. Standalone `tycho-power-session` crate satisfies all contracted types, hardened `0o600` toggle socket invariants, `ExitSession` IPC, hardware key dispatching, `OsdEvent` JSON contract, and zero GTK/Sway/COSMIC coupling (sibling zombie-reaping note in Finding #4 is latent until Phase 3B GUI).
- **Deferrals & Amendments:** Zero deferrals and zero amendments in Phase 3A.
- **Unrequested changes:** None; every modified/added file stayed strictly inside its step's `ALLOWED_FILES`.

### Nebulous lifecycle stage check
- `neb --root . stage --json`: `active_phase = "production"` (`pre_production`: 56/56 closed; `production`: 42/87 closed; `post_production`: 0/0; `backlog`: 1/22 closed).
- Plan header: `**Nebulous stage:** production`; git tags: none.
- Remaining roadmap Phases 3B, 3C, and 4 are active core/plumbing/shell implementation work. **No stage transition is due.**

### Rocket Bench hierarchy & audit check
- `.rocket/` was not modified in Phase 3A.
- `rktb --path . audit --strict` exited `0` (`No audit findings.` — zero `[ERROR]` and zero `[WARN] HierarchyDrift`).

### Origin assignment for independent findings
- **Finding #1** (`tycho-greeter-session` destructive `--dry-run` / unguarded socket unlink): **`coder`**
- **Finding #2** (`wireplumber-tycho.conf` unsupported `node.rules` section): **`coder`**
- **Finding #3** (`tycho-session start` missing `child.try_wait()` during readiness wait): **`coder`**
- **Finding #4** (`spawn_detached` dropping `Child` without reaping): **`coder`**
- **Finding #5** (Missing `session-entry/src/main.rs` CLI tests & `tycho-greeter-verify.sh` skipping `wait-ready` IPC path): **`coder`** (with partial `plan` gap — `Tests:` omitted them)

## Finding Triage Cards

### Card 1 — `tycho-greeter-session` deletes pre-existing files/sockets on `--dry-run` and error exits
- **Class:** `new defect` / `contract gap`
- **Origin:** `coder`
- **Location:** `greeter` — `components/greeter/bin/tycho-greeter-session:86-88,115-123,137-139`
- **Impact:** Concrete runtime/safety defect (reproduced): `--dry-run` with `XDG_RUNTIME_DIR` set deletes `$XDG_RUNTIME_DIR/tycho-greeter-compositor.sock`; error exits delete pre-existing regular files/symlinks; pre-launch `rm -f` unlinks live sockets before `IpcServer::bind` can return `SocketInUse`.
- **Fix sketch:** Exit `--dry-run` before arming `cleanup()` or track `OWNED_GREETER_SOCK=0`; remove pre-launch `rm -f` (delegate stale-socket cleanup to `IpcServer::bind`) and guard `cleanup()` unlink with `OWNED_GREETER_SOCK -eq 1 && -S "$GREETER_SOCK" && ! -L "$GREETER_SOCK"`. Add regression checks in `tycho-greeter-verify.sh`. Blast radius: 2 files (`components/greeter/bin/{tycho-greeter-session,tycho-greeter-verify.sh}`).
- **Recommended disposition:** **`[next-phase]`** (`severity: medium`, scope `greeter`) — concrete destructive `--dry-run` bug and socket-safety gap with a small 2-file fix.

### Card 2 — `wireplumber-tycho.conf` uses PipeWire `node.rules` section ignored by WirePlumber 0.5
- **Class:** `new defect` / `contract gap`
- **Origin:** `coder`
- **Location:** `audio-media` — `components/audio-media/config/wireplumber-tycho.conf:49-65`
- **Impact:** Concrete runtime config defect: WirePlumber 0.5 ignores `node.rules` (a `pipewire.conf` section), so `node.pause-on-idle = false` is never applied to `Video/Source` / `Stream/Input/Video` screencast nodes when installed to `wireplumber.conf.d/`.
- **Fix sketch:** Replace `node.rules` with valid WirePlumber 0.5 rule sections (`monitor.v4l2.rules`/`monitor.libcamera.rules`/`stream.rules`) or move PipeWire `node.rules` into a dedicated `pipewire.conf.d` drop-in. Blast radius: 1–2 files under `components/audio-media/config/`.
- **Recommended disposition:** **`[next-phase]`** (`severity: medium`, scope `audio-media`) — directly affects Phase 3B `portals-polkit` PipeWire screencast capture.

### Card 3 — `tycho-session start` polls readiness without checking `child.try_wait()`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `session-entry` — `components/session-entry/src/main.rs:355-374` (and `components/session-entry/src/ipc.rs:156-192`)
- **Impact:** Concrete runtime defect: immediate compositor startup crash stalls `tycho-session start` for the full 10 s timeout instead of failing fast; if another compositor already holds `--socket`, the new child fails with `SocketInUse` while `tycho-session` attaches to the wrong compositor, runs startup profile against it, and tears down `tycho-session.target`.
- **Fix sketch:** Poll `child.try_wait()` inside the readiness loop (or pass a liveness predicate to `wait_for_compositor_ready_while`) and verify the child is still running immediately after readiness succeeds. Blast radius: 1–2 files (`components/session-entry/src/{main,ipc}.rs`).
- **Recommended disposition:** **`[next-phase]`** (`severity: medium`, scope `session-entry`) — real session-launch reliability bug in the core login-to-session path, 1–2 file fix.

### Card 4 — `spawn_detached` drops `Child` without reaping, leaking zombie processes in long-lived sessions
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `session-entry` (`components/session-entry/src/lib.rs:183-200`) & sibling `power-session` (`components/power-session/src/actions.rs:294-306`)
- **Impact:** Concrete runtime defect (low severity): exited startup-profile children accumulate as `<defunct>` zombies for the lifetime of `tycho-session`; latent in `power-session` if `SystemActionRunner` is reused in a resident GUI process.
- **Fix sketch:** Reap detached `Child` handles on a lightweight waiter thread (`thread::spawn(move || { let _ = child.wait(); })`) or double-fork in both `spawn_detached` implementations. Blast radius: 2 files.
- **Recommended disposition:** **`[backlog]`** (`severity: low`, scope `session-entry`, noting `power-session` sibling) — low-impact non-regression; easy to address during hardening or Phase 3B `power-session` work.

### Card 5 — Untested `tycho-session` CLI (`main.rs`) and unexercised `tycho-session wait-ready` branch in `tycho-greeter-verify.sh`
- **Class:** `test defect`
- **Origin:** `coder` / `plan`
- **Location:** `session-entry` (`components/session-entry/src/main.rs:122-533`) & `greeter` (`components/greeter/bin/tycho-greeter-verify.sh:84,152`)
- **Impact:** `synthetic/test-only` — `parse_args_from` and CLI subcommands have 0 tests; `tycho-greeter-verify.sh` hardcodes `TYCHO_GREETER_SESSION_CLI="/nonexistent/tycho-session"`, leaving the primary IPC wait-ready path untested.
- **Fix sketch:** Add `parse_args_from` unit tests in `components/session-entry/src/main.rs` and add a mock `tycho-session wait-ready` test case to `components/greeter/bin/tycho-greeter-verify.sh`. Blast radius: 2 files.
- **Recommended disposition:** **`[backlog]`** (`severity: low`, scope `session-entry`, noting `greeter` verifier) — test-coverage hardening; Card 1 already covers the `--dry-run` regression test.

## Handoff

- **Verdict:** PASS WITH FINDINGS (zero regressions; `STEP 3A`–`3F` complete; `[USER] 3G` host GTK 4 + `gtk4-layer-shell` ready).
- **Active Nebulous stage:** `production` (no stage transition executed).
- **Closed in review (Option A):** `BUG-0048`, `FEAT-0024` (`tycho-compositor`), `FEAT-0017` (`power-session`), `FEAT-0021` (`session-entry`). Held open: `FEAT-0008` (`greeter`), `FEAT-0001` (`audio-media`), `FEAT-0020`/`TASK-0007` (`session-entry`), `FEAT-0016`/`TASK-0017` (`power-session`).
- **Next-phase (`production`, `pending`, medium):**
  - `BUG-0053` (`greeter`): Guard `tycho-greeter-session` `--dry-run` / `cleanup()` / pre-launch unlink against deleting pre-existing files or live sockets + add regression test in `tycho-greeter-verify.sh` (blocks closing `FEAT-0008`).
  - `BUG-0054` (`audio-media`): Replace ignored PipeWire `node.rules` block in `wireplumber-tycho.conf` with valid WirePlumber 0.5 rules or dedicated `pipewire.conf.d` drop-in (blocks closing `FEAT-0001`; needed for Phase 3B `portals-polkit` screencast).
  - `BUG-0055` (`session-entry`): Check `child.try_wait()` inside `tycho-session start` readiness wait and post-ready check to prevent 10 s crash stalls and attaching to wrong compositor on `SocketInUse`.
- **Backlog (`backlog`, `pending`, low):**
  - `BUG-0056` (`session-entry`): Reap `spawn_detached` children (and sibling `power-session/src/actions.rs:294-306`).
  - `TASK-0086` (`session-entry`): Add `tycho-session` `main.rs` CLI unit tests + exercise `tycho-session wait-ready` IPC path in `tycho-greeter-verify.sh`.
- **Deferred steps to re-split:** None.
- **Decisions for next `phase-plan` (Phase 3B):** Fold `BUG-0053`, `BUG-0054`, and `BUG-0055` into Phase 3B alongside `power-session` GTK 4 `gtk4-layer-shell` popup UI (`FEAT-0016`), `portals-polkit`, `lock-idle`, `keyring-secrets`, and `clipboard`.
