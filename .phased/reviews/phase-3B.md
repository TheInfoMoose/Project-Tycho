# Phase 3B review

- **Commit range:** `7a9a0de435e6ef906e290fb02a7eb0445eced4d6..f76647ca2ab723682596f2e68e8e4b7219344c04`
- **Changed code/config components:** `audio-media`, `greeter`, `session-entry`, `portals-polkit`, `lock-idle`, `keyring-secrets`, `clipboard`

## Independent pass

### Findings

1. **`components/keyring-secrets/bin/tycho-keyring-init:250-252` (paired test defect: `components/keyring-secrets/bin/tycho-keyring-verify.sh:271-276`) — `new defect` / `test defect`**
   - **Trigger:** Configure `TYCHO_KEYRING_BACKEND="oo7"` and run `tycho-keyring-init` (directly or via `tycho-keyring.service`, which is `Type=oneshot`) on a host with `oo7-daemon` installed, or on a host where `oo7-daemon` is absent.
   - **Effect:** Line 251 runs `"$OO7_BIN" >/dev/null` synchronously in the foreground. Unlike `gnome-keyring-daemon --start` (which forks and exits), real `oo7-daemon` is a long-running foreground D-Bus daemon, so `tycho-keyring-init` hangs indefinitely inside `Type=oneshot`, never reaching `ensure_fallback_ssh_agent`, `systemctl --user import-environment`, or `dbus-update-activation-environment`, until systemd times out the unit. Conversely, if `oo7-daemon` is missing, lines 250-252 silently succeed without error or warning. `tycho-keyring-verify.sh:271-276` masks this because `mock-oo7-daemon` touches a marker file and exits `0` immediately.

2. **`components/greeter/bin/tycho-greeter-session:149-169,201-205` (paired test defect: `components/greeter/bin/tycho-greeter-verify.sh:202-211`) — `new defect` / `test defect`**
   - **Trigger:** A live compositor is already listening on `$GREETER_SOCK`, and `tycho-greeter-session` runs with `tycho-session` available on `PATH` (default production path). Separately, `tycho-compositor` exits immediately on startup (no pre-existing socket) while `tycho-session` is on `PATH`.
   - **Effect:** Because `tycho-greeter-session` leaves a pre-existing Unix socket intact, spawns `$TYCHO_GREETER_COMPOSITOR &`, and immediately runs `tycho-session wait-ready --socket "$GREETER_SOCK"`, `wait-ready` connects to the *pre-existing* listening socket and returns `WAYLAND_DISPLAY` in <1 ms — before the newly spawned compositor finishes startup and exits with `SocketInUse`. `kill -0 "$COMPOSITOR_PID"` at lines 166 and 201 succeeds during that startup window, setting `OWNED_GREETER_SOCK=1` (line 205); `regreet` connects to the wrong compositor and `cleanup()` (line 88) executes `rm -f -- "$GREETER_SOCK"`, **unlinking the pre-existing live compositor's socket**. In the second trigger, `tycho-session wait-ready` does not monitor `COMPOSITOR_PID`, so an immediate compositor crash stalls for the full `TYCHO_GREETER_TIMEOUT_SECS` instead of failing fast. `tycho-greeter-verify.sh:207` masks both paths by forcing `TYCHO_GREETER_SESSION_CLI="/nonexistent/tycho-session"`.

3. **`components/session-entry/src/main.rs:356-387` and `components/session-entry/src/ipc.rs:160-207` (paired test defect: `components/session-entry/src/ipc.rs:343-410`) — `new defect` / `test defect`**
   - **Trigger:** `tycho-session start` is invoked with `--socket` pointing at a path where a live compositor is already listening (sibling of Finding 2).
   - **Effect:** `run_start` spawns `child` and immediately calls `wait_for_compositor_ready_while` without checking whether `opts.socket` was already accepting connections or verifying peer credentials (`SO_PEERCRED` PID == `child.id()`). `send_request_with_timeout(GetState)` succeeds in <1 ms against the pre-existing compositor while `child` is still initializing (before reaching `bind()` / `SocketInUse`), so both `check_alive()` calls return `Ok(())`. `run_start` then runs `propagate_session_env`, `start_session_target`, and the startup profile against the pre-existing compositor, then hits `child.wait()` returning the child's `SocketInUse` error and runs `stop_session_target()`, tearing down the live session's `tycho-session.target`. The unit test at `ipc.rs:343-410` masks this race by using a deterministic 2-call counter closure rather than a real child process.

4. **`components/clipboard/bin/tycho-clipboard-ctl:263-277` — `new defect`**
   - **Trigger:** Configure `TYCHO_CLIPBOARD_PICKER_CMD` to a missing binary (exit `127`), non-executable path (exit `126`), invalid picker flag (exit `2`), or crashing binary (`>128`) that emits empty stdout, and run `tycho-clipboard-ctl pick`.
   - **Effect:** Because `if [[ -z "$selected" ]]; then exit 0; fi` (line 272) runs *before* `if [[ "$picker_rc" -ne 0 ]]` (line 275), any missing/broken/crashed picker with empty stdout is misclassified as a user cancellation and silently exits `0` (verified empirically with `TYCHO_CLIPBOARD_PICKER_CMD="/nonexistent/picker-bin"` -> exit `0`). Only clean cancel statuses (`0` or `1` with empty stdout) should exit `0`; error statuses (`126`, `127`, `2`, signals) must propagate non-zero.

5. **`components/keyring-secrets/bin/tycho-keyring-init:223-227` — `new defect`**
   - **Trigger:** A prior fallback `ssh-agent` dies abnormally (e.g., `SIGKILL`/crash), leaving a stale Unix socket file at `${XDG_RUNTIME_DIR}/${TYCHO_SSH_AGENT_SOCK_NAME}`, and `tycho-keyring-init` runs again.
   - **Effect:** `if [[ ! -S "$fallback_sock" ]]` evaluates to false for a stale socket, so `ssh-agent -a "$fallback_sock"` is skipped and `SSH_AUTH_SOCK` is exported and propagated to `systemd --user` and D-Bus pointing at a dead socket (`ECONNREFUSED`).

6. **`components/keyring-secrets/bin/tycho-keyring-init:230-266` — `new defect`**
   - **Trigger:** Set `TYCHO_KEYRING_BACKEND="gnome-keyring"` and `TYCHO_SSH_AGENT_ENABLE="0"` while leaving `TYCHO_KEYRING_COMPONENTS` at its default (`"secrets,ssh"`).
   - **Effect:** `--dry-run` (line 187) omits `SSH_AUTH_SOCK` from `propagate_keys`, but live execution still passes `--components=secrets,ssh` to `gnome-keyring-daemon` (line 231) and unconditionally parses, exports, and propagates `SSH_AUTH_SOCK` (lines 235-239, 259-262), contradicting `TYCHO_SSH_AGENT_ENABLE=0` and `--dry-run`.

7. **`components/portals-polkit/config/tycho-portals.conf:9-13` — `new defect`**
   - **Trigger:** A sandboxed client (e.g., Flatpak) requests `org.freedesktop.portal.Secret` under `XDG_CURRENT_DESKTOP=Tycho` with `xdg-desktop-portal` 1.18+.
   - **Effect:** `tycho-portals.conf` sets `default=gtk` plus `ScreenCast=wlr`, `Screenshot=wlr`, and `Settings=gtk`, omitting `org.freedesktop.impl.portal.Secret`. Because `gtk.portal` does not implement `Secret` and `gnome-keyring.portal` declares `UseIn=gnome` (not `Tycho`), `xdg-desktop-portal` cannot resolve a `Secret` portal backend.

8. **`components/lock-idle/bin/tycho-lock:123-126,141-147` — `new defect`**
   - **Trigger:** (a) Configure `TYCHO_LOCK_ARGS` with quoted arguments containing whitespace (e.g., `--font "JetBrains Mono"` or `-i "/path/with spaces/bg.png"`). (b) Run `tycho-lock` when `XDG_RUNTIME_DIR` is unset on a multi-user host.
   - **Effect:** (a) `IFS=$' \t' read -r -a LOCK_ARGS` splits inside quotes and leaves literal quote characters in argv tokens, breaking locker invocation (unlike `tycho-clipboard-ctl`'s quote-aware `split_cmd_words`). (b) Falling back to shared `/tmp/tycho-lock.lock` without UID scoping risks cross-user lock contention or `EACCES` under `fs.protected_regular`.

9. **`components/portals-polkit/bin/tycho-portals-verify.sh:92-141` — `test defect`**
   - **Trigger:** Run `tycho-portals-verify.sh --self-test`.
   - **Effect:** Every test sets `TYCHO_POLKIT_AGENT` explicitly; `resolve_standard_agent` (distro/PATH fallback priority order and missing-agent exit-1 diagnostic) has zero automated test coverage.

### What was traced and verified
- Read every diff hunk across all 30 non-tracker changed files in `7a9a0de4..f76647ca` (`audio-media`, `greeter`, `session-entry`, `portals-polkit`, `lock-idle`, `keyring-secrets`, `clipboard`).
- Executed all 5 offline self-test verifiers (`tycho-greeter-verify.sh`, `tycho-portals-verify.sh`, `tycho-lock-idle-verify.sh`, `tycho-keyring-verify.sh`, `tycho-clipboard-verify.sh`) — all exited `0`.
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` in `components/session-entry` and `components/audio-media` — all passed.
- Verified real host binaries/configs for `wl-paste` option parsing (`--type text --watch <cmd> -max-items 200 store`), `swaylock` (`fork` FD inheritance with `flock`), `swayidle` flags, WirePlumber 0.5 Lua scripts (`monitor.v4l2.rules`, `monitor.libcamera.rules`, `stream.rules` with `state.restore-props` / `state.restore-target`), PipeWire `client.conf` `stream.rules`, and `/usr/share/xdg-desktop-portal/portals/*.portal` manifests.
- Scanned the full diff for sensitive data and Python invocations — zero hits.

### What was not checked
- Live Wayland compositor runtime integration (`tycho-compositor` + real `xdg-desktop-portal-wlr`, `swaylock`, `swayidle`, `wl-paste` + `cliphist`, `gnome-keyring-daemon`, `oo7-daemon`) — `cliphist`, `oo7-daemon`, and `xdg-desktop-portal-wlr` are not installed on this host and no live DRM/systemd user session was booted.
- Live `systemd --user` activation of `tycho-session.target` with all four new user units installed.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification (`STEP 3H` – `STEP 3M`, `[USER] 3N`)
- **STEP 3H (`BUG-0053`, `BUG-0054`):**
  - `greeter`: Implemented `OWNED_GREETER_SOCK=0`, symlink/non-socket refusal, pre-launch `rm -f` removal, ownership-gated `cleanup()`, and all 4 requested tests in `tycho-greeter-verify.sh`. However, **Finding 2** leaves a race on the primary `tycho-session wait-ready` path where a pre-existing live socket can still be unlinked.
  - `audio-media`: Completely satisfies `BUG-0054` (`node.rules` removed; valid WirePlumber 0.5 `monitor.v4l2.rules`, `monitor.libcamera.rules`, and `stream.rules` added; PipeWire `pipewire-client-tycho.conf` added and verified against host WirePlumber 0.5 Lua scripts and PipeWire `client.conf`).
- **STEP 3I (`BUG-0055`):**
  - `session-entry`: Implemented `IpcClientError::CompositorExited`, `wait_for_compositor_ready_while`, `run_start` `child.try_wait()` wiring, and all 3 requested tests. However, **Finding 3** leaves a startup-window race against a pre-existing live compositor on `opts.socket` because `wait_for_compositor_ready_while` neither probes for an active listener before `spawn()` nor verifies `SO_PEERCRED` PID == `child.id()`.
- **STEP 3J (`portals-polkit`, `FEAT-0015`, `TASK-0014`):** All 6 files and `POST_GATE` checks match the step contract. **Finding 7** (`org.freedesktop.impl.portal.Secret` omitted from `tycho-portals.conf`) and **Finding 9** (`resolve_standard_agent` untested in verifier) are contract/plan blind spots.
- **STEP 3K (`lock-idle`, `FEAT-0012`, `TASK-0012`):** All 6 files and `POST_GATE` checks match the step contract. **Finding 8** identifies two edge-case defects (unquoted `IFS` arg splitting and un-namespaced `/tmp/tycho-lock.lock` fallback).
- **STEP 3L (`keyring-secrets`, `FEAT-0010`, `TASK-0015`):** All 6 files and `POST_GATE` checks match the step contract. **Finding 1** (`oo7-daemon` foreground hang in `Type=oneshot` + silent no-op if missing), **Finding 5** (stale fallback `ssh-agent` socket), and **Finding 6** (`TYCHO_SSH_AGENT_ENABLE=0` live vs `--dry-run` mismatch) are live runtime defects.
- **STEP 3M (`clipboard`, `FEAT-0003`, `TASK-0010`):** All 6 files and `POST_GATE` checks match the step contract. **Finding 4** (`tycho-clipboard-ctl pick` silently exits `0` on missing/broken picker binaries) stems from overly broad empty-stdout cancellation handling.
- **`[USER] 3N` (`FEAT-0016` prerequisite):** Host `pkg-config --modversion gtk4-layer-shell-0` returns `1.0.4` (present on host); container image (`trixie`) + offline `~/.cargo/registry` pre-fetch were not inspectable from sandbox and `[USER] 3N` has not yet been moved to `### Completed` in `STEPPED_IMPLEMENTATION_PLAN.md`.
- **Deferrals, Amendments & Scope Compliance:** Zero Phase 3B deferrals, zero amendments, zero edits outside `ALLOWED_FILES`.

### Nebulous lifecycle stage check
- `neb --root . stage --json`: `active_phase = "production"` (`pre_production`: 56/56 closed; `production`: 52/96 closed; `post_production`: 0/0; `backlog`: 24 items, 1 closed).
- `STEPPED_IMPLEMENTATION_PLAN.md` declares `**Nebulous stage:** production`; zero git release tags exist.
- Phase 3C (GTK 4 `power-session` UI + 5 remaining plumbing components) and Phase 4 (modular shell chrome + `tycho-control` + `NovOS` packaging) remain in active feature build-out.
- **Stage verdict:** Remain in `production` (no stage transition).

### Rocket Bench hierarchy check
- `.rocket/` was not modified during Phase 3B.
- `rktb --path . audit --strict` exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Independent finding origins & duplicate check
| # | Origin | Duplicate check (`neb list --json`) |
|---|---|---|
| F1 | `plan` + `coder` (contract specified invoking `oo7-daemon` inside `Type=oneshot` without daemon/D-Bus activation semantics; coder ran it synchronously) | No duplicate |
| F2 | `plan` (contract specified `wait-ready` + `kill -0` without pre-probe or PID binding) | Runtime race: no duplicate (verifier `wait-ready` gap overlaps `TASK-0086` in `backlog`) |
| F3 | `plan` (contract specified pre/post `check_alive()` without pre-spawn probe or `SO_PEERCRED` PID verification) | No duplicate |
| F4 | `plan` + `coder` (contract wording `"picker exit status with empty stdout"` was too broad; coder exited `0` before inspecting `picker_rc`) | No duplicate |
| F5 | `coder` | No duplicate |
| F6 | `coder` | No duplicate |
| F7 | `plan` (contract omitted `Secret` interface in `tycho-portals.conf`) | No duplicate |
| F8 | `coder` (arg splitting) / `plan` (`/tmp/tycho-lock.lock` fallback path) | No duplicate |
| F9 | `plan` (verifier contract only specified `TYCHO_POLKIT_AGENT` override cases) | No duplicate |

---

## Finding Triage Cards (Pre-filing — Pending Operator Approval)

### F1 — `oo7-daemon` invoked synchronously in `Type=oneshot` `tycho-keyring-init` (hangs unit; silent no-op if missing)
- **Class:** `new defect` + `test defect`
- **Origin:** `plan` + `coder`
- **Location:** `keyring-secrets` — `components/keyring-secrets/bin/tycho-keyring-init:250-252`, `components/keyring-secrets/bin/tycho-keyring-verify.sh:271-276`
- **Impact:** Runtime (`high`) — blocks `tycho-keyring.service` (`Type=oneshot`) indefinitely when `TYCHO_KEYRING_BACKEND="oo7"` on a host with real `oo7-daemon`, preventing fallback `ssh-agent` and systemd/D-Bus env propagation; silently succeeds without warning if `oo7-daemon` is absent.
- **Fix sketch:** Replace foreground `"$OO7_BIN"` invocation with non-blocking readiness/D-Bus activation check (or `systemd --user` service activation / backgrounded check with missing-binary error), and test against a mock foreground-blocking `oo7-daemon` in `tycho-keyring-verify.sh`. Blast radius: `components/keyring-secrets/bin/{tycho-keyring-init,tycho-keyring-verify.sh}` (+ optionally `systemd/` or `README.md`).
- **Recommended disposition:** `[next-phase]` — breaks the documented `oo7` backend slot at runtime under `systemd --user`.

### F2 — `tycho-greeter-session` races pre-existing live socket on `tycho-session wait-ready` path and can unlink it
- **Class:** `new defect` + `test defect`
- **Origin:** `plan`
- **Location:** `greeter` — `components/greeter/bin/tycho-greeter-session:149-169,201-205`, `components/greeter/bin/tycho-greeter-verify.sh:202-211`
- **Impact:** Runtime (`high`) — on the default production path (`tycho-session` on `PATH`), `wait-ready` connects to a pre-existing live socket in <1 ms before the spawned compositor exits with `SocketInUse`, sets `OWNED_GREETER_SOCK=1`, runs `regreet` against the wrong compositor, and unlinks the live compositor's socket in `cleanup()`. Also stalls for full `TYCHO_GREETER_TIMEOUT_SECS` on immediate compositor crash when using `wait-ready`.
- **Fix sketch:** Reject an already-listening `$GREETER_SOCK` (or pass `--pid "$COMPOSITOR_PID"` to `tycho-session wait-ready` with `SO_PEERCRED` PID verification) before setting `OWNED_GREETER_SOCK=1`, and exercise the `tycho-session wait-ready` path in `tycho-greeter-verify.sh` (also resolving `TASK-0086`). Blast radius: `components/greeter/bin/{tycho-greeter-session,tycho-greeter-verify.sh}` + `components/session-entry/src/{ipc,main}.rs`.
- **Recommended disposition:** `[next-phase]` — violates `BUG-0053`'s live-socket preservation guarantee on the primary production codepath.

### F3 — `tycho-session start` races pre-existing live socket in `wait_for_compositor_ready_while`
- **Class:** `new defect` + `test defect`
- **Origin:** `plan`
- **Location:** `session-entry` — `components/session-entry/src/main.rs:356-387`, `components/session-entry/src/ipc.rs:160-207,343-410`
- **Impact:** Runtime (`high`) — when a live compositor already listens on `--socket`, `GetState` succeeds against it before the newly spawned `child` exits with `SocketInUse`, causing `run_start` to attach to the wrong compositor, execute startup profile entries against it, and then invoke `stop_session_target()` when `child.wait()` returns the `SocketInUse` exit.
- **Fix sketch:** Probe/reject an already-accepting Unix socket before `Command::spawn()` and/or verify `SO_PEERCRED` peer PID == `child.id()` on the `UnixStream` in `wait_for_compositor_ready_while`, with a real delayed-exit child test in `main.rs`. Blast radius: `components/session-entry/src/{ipc,main}.rs`.
- **Recommended disposition:** `[next-phase]` — sibling of F2; can tear down a live desktop session's `tycho-session.target` if invoked twice on the same socket.

### F4 — `tycho-clipboard-ctl pick` silently exits `0` when configured picker binary is missing or crashes
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `clipboard` — `components/clipboard/bin/tycho-clipboard-ctl:263-277`
- **Impact:** Runtime (`medium`) — missing (`127`), non-executable (`126`), invalid-flag (`2`), or crashing (`>128`) `TYCHO_CLIPBOARD_PICKER_CMD` values emit empty stdout and are misclassified as clean user cancellation (`exit 0`).
- **Fix sketch:** Distinguish clean cancel (`picker_rc` `0` or `1` with empty stdout -> `exit 0`) from execution/crash errors (`picker_rc > 1` -> `exit "$picker_rc"`), and add a nonexistent-picker check in `tycho-clipboard-verify.sh`. Blast radius: `components/clipboard/bin/{tycho-clipboard-ctl,tycho-clipboard-verify.sh}`.
- **Recommended disposition:** `[next-phase]` — trivial 2-file fix preventing silent breakage of the picker slot contract.

### F5 — `tycho-keyring-init` exports dead `SSH_AUTH_SOCK` if a stale fallback socket file exists
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `keyring-secrets` — `components/keyring-secrets/bin/tycho-keyring-init:223-227`
- **Impact:** Runtime (`medium`) — after a crashed/killed fallback `ssh-agent`, `-S "$fallback_sock"` remains true, skipping `ssh-agent -a` and propagating a dead `SSH_AUTH_SOCK` (`ECONNREFUSED`) into `systemd --user` and D-Bus.
- **Fix sketch:** Probe `$fallback_sock` liveness (e.g., `SSH_AUTH_SOCK="$fallback_sock" ssh-add -l` checking for exit `2` vs `0`/`1`, or Unix connect probe) and unlink stale non-listening sockets (refusing symlinks/non-sockets) before launching `ssh-agent -a`. Blast radius: `components/keyring-secrets/bin/{tycho-keyring-init,tycho-keyring-verify.sh}`.
- **Recommended disposition:** `[next-phase]` — clean 1-file hardening bundled directly with F1 in `tycho-keyring-init`.

### F6 — `tycho-keyring-init` ignores `TYCHO_SSH_AGENT_ENABLE=0` in live `gnome-keyring` mode
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `keyring-secrets` — `components/keyring-secrets/bin/tycho-keyring-init:230-266`
- **Impact:** Runtime (`low`) — contradicts `--dry-run` (line 187) by still exporting and propagating `SSH_AUTH_SOCK` emitted by `gnome-keyring-daemon --components=secrets,ssh` when `TYCHO_SSH_AGENT_ENABLE=0`.
- **Fix sketch:** Skip parsing/exporting/propagating `SSH_AUTH_SOCK` (or strip `ssh` component) when `TYCHO_SSH_AGENT_ENABLE=0` and `SSH_AUTH_SOCK` was not inherited. Blast radius: `components/keyring-secrets/bin/{tycho-keyring-init,tycho-keyring-verify.sh}`.
- **Recommended disposition:** `[backlog]` — low-severity config edge case (optional 3-line piggyback if editing `tycho-keyring-init` for F1/F5).

### F7 — `tycho-portals.conf` omits `org.freedesktop.impl.portal.Secret` routing under `XDG_CURRENT_DESKTOP=Tycho`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `portals-polkit` — `components/portals-polkit/config/tycho-portals.conf:9-13`
- **Impact:** Runtime (`medium`) — sandboxed Flatpak/portal apps requesting `org.freedesktop.portal.Secret` receive no backend because `default=gtk` does not implement `Secret` and `gnome-keyring.portal` only declares `UseIn=gnome`.
- **Fix sketch:** Add `org.freedesktop.impl.portal.Secret=gnome-keyring;oo7-portal` (or `gnome-keyring`) to `tycho-portals.conf` and assert it in `tycho-portals-verify.sh`. Blast radius: `components/portals-polkit/{config/tycho-portals.conf,bin/tycho-portals-verify.sh,README.md}`.
- **Recommended disposition:** `[next-phase]` — 1-line config fix completing portal integration with `keyring-secrets`.

### F8 — `tycho-lock` uses naive whitespace arg splitting for `TYCHO_LOCK_ARGS` and un-namespaced `/tmp/tycho-lock.lock` fallback
- **Class:** `new defect`
- **Origin:** `coder` / `plan`
- **Location:** `lock-idle` — `components/lock-idle/bin/tycho-lock:123-126,141-147`
- **Impact:** Runtime (`low`) — breaks only if user sets quoted `TYCHO_LOCK_ARGS` containing spaces (e.g. font/image paths with spaces) or invokes `tycho-lock` with `XDG_RUNTIME_DIR` unset on a multi-user system.
- **Fix sketch:** Reuse quote-aware word splitting (matching `tycho-clipboard-ctl`'s `split_cmd_words`) and scope the `/tmp` fallback lock path by UID (`/tmp/tycho-lock-${UID:-$(id -u)}.lock`). Blast radius: `components/lock-idle/bin/{tycho-lock,tycho-lock-idle-verify.sh}`.
- **Recommended disposition:** `[backlog]` — low-severity edge cases; default `swaylock -f` and standard Wayland `$XDG_RUNTIME_DIR` sessions are unaffected.

### F9 — `tycho-portals-verify.sh` does not test `resolve_standard_agent` auto-discovery
- **Class:** `test defect`
- **Origin:** `plan`
- **Location:** `portals-polkit` — `components/portals-polkit/bin/tycho-portals-verify.sh:92-141`
- **Impact:** `synthetic/test-only` (`low`) — distro/PATH discovery order and missing-agent exit-1 diagnostic in `tycho-polkit-agent` are untested.
- **Fix sketch:** Add mock-`PATH` test cases with `TYCHO_POLKIT_AGENT` unset verifying priority order and exit `1` when no agent exists. Blast radius: `components/portals-polkit/bin/tycho-portals-verify.sh`.
- **Recommended disposition:** `[backlog]` — test-only coverage gap.

---

## Handoff

- **Verdict:** PASS WITH FINDINGS (`STEP 3H`–`STEP 3M` complete, zero deferrals/amendments, `rktb audit --strict` clean).
- **Nebulous stage:** `production` (no transition; Phase 3C and Phase 4 remain in active implementation).
- **Next-phase (`production`, `pending`):**
  - High: `BUG-0057` (`keyring-secrets`: foreground `oo7-daemon` hangs `Type=oneshot` / silent no-op if missing), `BUG-0058` (`greeter`: `tycho-session wait-ready` races pre-existing live socket and can unlink it), `BUG-0059` (`session-entry`: `run_start` races pre-existing live socket without pre-probe/`SO_PEERCRED` PID check).
  - Medium: `BUG-0060` (`clipboard`: `pick` exits `0` on missing/crashed picker binary), `BUG-0061` (`keyring-secrets`: stale fallback `ssh-agent` socket exported dead), `BUG-0062` (`portals-polkit`: `tycho-portals.conf` omits `org.freedesktop.impl.portal.Secret`).
- **Backlog (`backlog`, `pending`):**
  - Low: `BUG-0063` (`keyring-secrets`: `TYCHO_SSH_AGENT_ENABLE=0` ignored in live `gnome-keyring` mode), `BUG-0064` (`lock-idle`: naive `TYCHO_LOCK_ARGS` splitting + un-namespaced `/tmp` lock fallback), `TASK-0093` (`portals-polkit`: `resolve_standard_agent` verifier coverage).
- **Closed in Phase 3B review:** `BUG-0053`, `BUG-0054`, `BUG-0055`, `FEAT-0001`, `FEAT-0012`, `TASK-0012`, `TASK-0014`, `FEAT-0015`, `TASK-0015`, `TASK-0010`.
- **Held open pending next-phase fixes:** `FEAT-0008` (`BUG-0058`), `FEAT-0020`/`TASK-0007` (`BUG-0059`), `FEAT-0010` (`BUG-0057`, `BUG-0061`), `FEAT-0003` (`BUG-0060`).
- **Deferred steps to re-split:** None.
- **Operator/Phase 3C check:** Host `gtk4-layer-shell-0` is `1.0.4`; confirm `[USER] 3N` Orrery `trixie` container + offline `~/.cargo/registry` pre-fetch before staging Phase 3C `power-session` GTK 4 UI (`FEAT-0016`), and bundle `BUG-0057`–`BUG-0062` into 2 compact hardening steps at the start of Phase 3C.

