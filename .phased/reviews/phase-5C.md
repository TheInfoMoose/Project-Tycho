# Phase 5C review

Range: `65959d5d018bd02cc3cec083259ea3f365455c11..3d48a5f2862249f10d71e4d8c49ee2f7104c1e45`

## Independent pass

### Findings

1. **Session-lock isolation breach via `xdg_popup.grab` and un-cleared keyboard popup grab (`new defect`)**
   - **Location:** `components/tycho-compositor/src/shell.rs:225-262`, `components/tycho-compositor/src/state.rs:766-791`
   - **Trigger:** (a) While the session is locked (`ext-session-lock-v1`, `self.is_session_locked() == true`), an already-connected background Wayland client creates an `xdg_popup` on one of its toplevels and issues `xdg_popup.grab(seat, serial)`; or (b) a client already holds an active `xdg_popup.grab` (`PopupKeyboardGrab` + `PopupPointerGrab`) at the moment `SessionLockHandler::lock()` triggers.
   - **Effect:**
     - `XdgShellHandler::grab()` does not check `self.is_session_locked()`, so a background client can call `keyboard.set_focus(self, grab.current_grab(), serial)`, install `PopupKeyboardGrab`, and install `PopupPointerGrab` while locked—hijacking keyboard and pointer input away from the active `LockSurface` and leaking lock-screen input to the background client.
     - `clear_session_lock_interrupted_state()` (`state.rs:766-791`) calls `pointer.unset_grab(...)` on lock, but never calls `keyboard.unset_grab(self)` or dismisses active popups, leaving any pre-existing `PopupKeyboardGrab` active across session lock.
     - Additionally, `shell.rs:240-261` mutates keyboard focus and installs `PopupKeyboardGrab` before checking whether the pointer is already grabbed with an incompatible serial; if the pointer check fails and calls `grab.ungrab(PopupUngrabStrategy::All)`, keyboard focus was already moved off its prior surface.

2. **Non-Meta `W`/`A`/`S`/`D` user keybinds are silently shadowed when `wasd_resize_chords = true` (`new defect`)**
   - **Location:** `components/tycho-compositor/src/input.rs:930-955` (vs. `components/tycho-compositor/src/input.rs:299-308`)
   - **Trigger:** With default `wasd_resize_chords = true`, a user defines a valid binding in `keybinds.toml` on `W`, `A`, `S`, or `D` with modifiers outside the reserved Meta-only chord prefix (e.g., `Ctrl+W`, `Alt+D`, `Meta+Ctrl+S`, `Meta+Alt+A`). `KeybindConfig::apply_overlay_from_str()` accepts these because its conflict guard only rejects `combo.logo && !combo.ctrl && !combo.alt`.
   - **Effect:** `InputRouter::handle_key_with_raw()` unconditionally returns early (`InputOutcome { action: None, ipc_event, consumed }`) whenever `keysym_to_edge_mod` matches `W`/`A`/`S`/`D` while `wasd_resize_chords == true`, even when `!(self.modifiers.logo && !self.modifiers.ctrl && !self.modifiers.alt)`. Those valid user keybinds never reach `self.keybinds.lookup(...)` and silently do nothing.

3. **Pipelined IPC requests stall and spin the event loop after `ReloadInputConfig` (`new defect`)**
   - **Location:** `components/tycho-compositor/src/ipc.rs:507-583`
   - **Trigger:** An IPC client sends two newline-delimited commands in a single write/packet where the first is `ReloadInputConfig` (e.g., `ReloadInputConfig\nPing\n`) on a compositor using `poll_once_deferred_reload` (`state.rs:2542`).
   - **Effect:** `poll_once_inner` breaks out of the line-parsing loop on `LineOutcome::DeferInputReload` with the second command still sitting in `client.buf`. On subsequent polls, the `while let Some(nl_pos)` loop executes only inside the `Ok(n)` branch of `client.stream.read(&mut chunk)`; when the client waits for replies and sends no more bytes, `read()` returns `WouldBlock` and exits immediately. The buffered second command never executes (deadlocking the pipelined client) and `IpcServer::has_active_clients()` permanently returns `true` (`!client.buf.is_empty()`), forcing a 16 ms wake-up loop until the client disconnects.

4. **Transient DRM async-flip errors (`EBUSY` / `EACCES`) permanently latch tearing off (`new defect`)**
   - **Location:** `components/tycho-compositor/src/drm_backend.rs:621-646`, `components/tycho-compositor/src/drm_backend.rs:1273-1275`
   - **Trigger:** `DrmFlipSubmitter::submit_async` fails with a transient `std::io::Error` such as `EBUSY` or a VT-pause race `EACCES`/`EPERM`, rather than a driver capability rejection (`EINVAL`/`EOPNOTSUPP`).
   - **Effect:** `DrmFlipSubmitter::is_device_inactive()` only matches `SubmitIoOrDrmError::SyncDrm(DrmError::DeviceInactive)` and returns `false` for all `SubmitIoOrDrmError::AsyncIo` errors. `AsyncFlipBufferLifecycle::submit_next_buffer` unconditionally latches `async_flip_rejected_for_config = true`, causing `drm_backend.rs:1986-1993` to report `OutputInfo.tearing_supported = false` and permanently disable async tearing flips for the current scanout config until a modeset/reconfigure occurs.

5. **Software screencopy `overlay_cursor` omits `CursorImageStatus::Named(_)` default cursor (`new defect`)**
   - **Location:** `components/tycho-compositor/src/capture.rs:839-859` (vs. `components/tycho-compositor/src/capture.rs:890-958`)
   - **Trigger:** A client captures an output/region via `zwlr_screencopy_manager_v1` with `overlay_cursor = 1` on the headless/software compositing path while `state.cursor_status()` is `CursorImageStatus::Named(_)` (initial default cursor, post-dead-surface fallback, or clients without a custom cursor `wl_surface`).
   - **Effect:** Unlike the GPU/Glow path (`build_cursor_elements_glow`), which renders `state.default_cursor_buffer` for `CursorImageStatus::Named(_)`, `fulfill_pending_screencopies_software_impl` only composites `CursorImageStatus::Surface(_)` and silently omits the cursor when status is `Named(_)`.

### What was traced & verified
- Read every diff hunk in full across all 16 changed files (`components/tycho-tiler/src/{grid,lib,slippery,sticky}.rs`, `components/tycho-compositor/src/{capture,drm_backend,input,ipc,layout_bridge,lib,main,output_config,shell,state,xwayland_bridge}.rs`, `components/tycho-compositor/README.md`).
- Cross-checked Smithay 0.7 internals (`DrmSurface` atomic/legacy `commit()`/`page_flip()`/`commit_pending()`, `GbmBufferedSurface`, `wl_pointer::axis` zero-value suppression) and `tycho-tiler` `bond_touching` group-merging behavior.
- Verified zero sensitive data leaks in diffs.
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` for `components/tycho-tiler` (27/27 passed) and `components/tycho-compositor` (`--all-features`, 73 lib + 2 bin tests passed with `XDG_RUNTIME_DIR=/tmp`).

### What was not checked
- Live physical TTY DRM/KMS scanout, real driver `DRM_MODE_PAGE_FLIP_ASYNC` / VRR ioctls, live `libinput` device property application, live `winit` desktop window rendering, and live `Xwayland` subprocess spawn (host `/tmp/.X11-unix` and GPU/KMS device nodes are outside the sandbox).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **STEP 5U (`TASK-0179`, `BUG-0167`, `TASK-0164`):** All contract items and all 4 required tests met; `tycho-tiler` retains zero Wayland/Smithay/Cosmic dependencies (27/27 tests pass).
- **STEP 5V (`TASK-0180`, `BUG-0171`, `BUG-0172`):** Physical `PointerAxis` (DRM + `winit`), `winit` relative `PointerMotion`, `CursorImageStatus` tracking, `24x24` `default_cursor_buffer`, `GlowRenderer` cursor compositing, cursor surface frame callbacks, and both required tests met. Software screencopy `overlay_cursor` omits `CursorImageStatus::Named(_)` (Finding 5).
- **STEP 5W (`TASK-0181`, `TASK-0165`, `BUG-0018`, `BUG-0167`):** `BridgeError::WindowFullscreen` guards, `16:9` `apply_zone_preset` + fullscreen overflow restore handling, `focus_next`/`focus_direction`/`move_window_to_workspace`, built-in WM/desktop/XF86 bindings (`XF86PowerOff` mapped to `tycho-power-session --menu`, matching `power-session` CLI), `KeybindConfig` parser, IPC commands, detached spawn, and all 3 required tests met. `handle_key_with_raw` early-returns on `W`/`A`/`S`/`D` when `wasd_resize_chords = true`, shadowing valid non-Meta user bindings (Finding 2).
- **STEP 5X (`TASK-0182`, `BUG-0173`):** `CompositorInputConfig` parser/precedence, startup seat XKB + repeat init, `apply_input_config`, `IpcCommand::ReloadInputConfig`, `apply_libinput_device_config` on `DeviceAdded`/reload, and both required tests met. Deferred `ReloadInputConfig` leaves trailing pipelined bytes stranded in `client.buf` on `WouldBlock` (Finding 3).
- **STEP 5Y (`TASK-0183`, `BUG-0174`):** `FramePacer::frame_callback_interval`, `FlipMode`, `select_drm_flip_mode`, `AsyncFlipBufferLifecycle`, `AsyncGbmScanoutSurface` (legacy `PageFlipFlags::ASYNC` + atomic `FB_ID`-only `AtomicCommitFlags::PAGE_FLIP_ASYNC | NONBLOCK`, cached `GbmFramebuffer`, immediate sync retry), `README.md` update, and both required tests met. `DrmFlipSubmitter::is_device_inactive` ignores `AsyncIo` errors so transient `EBUSY`/`EACCES` permanently latch tearing off (Finding 4).
- **STEP 5Z (`TASK-0184`, `BUG-0175`, `TASK-0167`):** Stale `floating_drag` cleanup, live `EdgeBond` floating seam resize/auto-bond/unbond, `XdgShellHandler::grab`, headless frame callbacks, `dmabuf_imported` GPU validator, XWayland sandbox test guard, event-driven `calloop` FD IPC + idle `dispatch(None, ...)`, hoisted z-order, and both required tests met. `XdgShellHandler::grab` omits `self.is_session_locked()` guard and `clear_session_lock_interrupted_state()` does not unset active keyboard popup grabs (Finding 1).

### Deferrals & amendments
- `.phased/deferred/5Z.md` (`TASK-0184`, scope lapse `L2`: `layout_bridge.rs` needed for `unbond_floating`) was cleanly resolved by `phase-issue` commit `2493f59` (`TASK-0185`, `Restaged: 1`) adding `components/tycho-compositor/src/layout_bridge.rs` to `STEP 5Z` `ALLOWED_FILES`, and `STEP 5Z` subsequently passed and closed (`3d48a5f`). **Recommendation:** ratify (no remaining open deferral).

### Nebulous lifecycle stage check
- `.tracker/project.toml` `active_phase`: `post_production`.
- `STEPPED_IMPLEMENTATION_PLAN.md` header: `**Nebulous stage:** post_production` (D16: stay in `post_production` through Phases `5C`–`5I` until `v1.0.0-rc2` / `v1.0.0` GA).
- **Status:** Aligned; no stage transition due.

### Rocket Bench hierarchy check
- `.rocket/` was not modified in Phase 5C.
- `rktb --path . audit --strict`: `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Finding origins
- Finding 1 (`shell.rs:225-262`, `state.rs:766-791`): `coder`
- Finding 2 (`input.rs:930-955`): `coder`
- Finding 3 (`ipc.rs:507-583`): `coder`
- Finding 4 (`drm_backend.rs:621-646`, `1273-1275`): `coder`
- Finding 5 (`capture.rs:839-859`): `coder`

## Finding Triage Cards (Pre-Filing)

### Card 1 — Session-lock isolation breach via `xdg_popup.grab` and un-cleared keyboard popup grab
- **Class:** `new defect` | **Severity:** `high`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/shell.rs:225-262`, `components/tycho-compositor/src/state.rs:766-791`
- **Impact:** Concrete runtime security breach (`ext-session-lock-v1`). A background client can call `xdg_popup.grab` while locked to hijack keyboard focus and pointer/keyboard grabs from `LockSurface`, or retain an active `PopupKeyboardGrab` across lock.
- **Fix sketch:** Reject `XdgShellHandler::grab` when `self.is_session_locked()`, validate both keyboard and pointer grab eligibility before mutating either, and call `keyboard.unset_grab(self)` (+ dismiss popups) in `clear_session_lock_interrupted_state()`. Blast radius: `shell.rs`, `state.rs`, `session.rs` (test).
- **Recommended disposition:** `[next-phase]` — High-severity session-lock security regression/gap; must be fixed before `v1.0.0-rc2` and fits directly alongside Phase 5D `tycho-compositor` work.

### Card 2 — Non-Meta `W`/`A`/`S`/`D` user keybinds shadowed when `wasd_resize_chords = true`
- **Class:** `new defect` | **Severity:** `medium`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/input.rs:930-955`
- **Impact:** Concrete runtime config bug. Valid `keybinds.toml` entries (`Ctrl+W`, `Alt+D`, `Meta+Ctrl+S`) accepted by `apply_overlay_from_str()` silently never fire because `handle_key_with_raw()` returns early on any `W`/`A`/`S`/`D` press.
- **Fix sketch:** Only early-return on `keysym_to_edge_mod` press when `self.modifiers.logo && !self.modifiers.ctrl && !self.modifiers.alt`; otherwise fall through to `self.keybinds.lookup(...)`. Blast radius: `input.rs` + unit test.
- **Recommended disposition:** `[next-phase]` — Small, isolated fix for `keybinds.toml` correctness easily folded into the next `tycho-compositor` phase (Phase 5D).

### Card 3 — Pipelined IPC requests stall and spin event loop after `ReloadInputConfig`
- **Class:** `new defect` | **Severity:** `medium`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/ipc.rs:507-583`
- **Impact:** Concrete runtime deadlock + 62.5 Hz spin when an IPC client pipelines a request after `ReloadInputConfig` in one write: trailing buffered bytes are never parsed on `WouldBlock`, keeping `has_active_clients() == true` indefinitely.
- **Fix sketch:** Drain complete `\n`-delimited lines already buffered in `client.buf` before/outside the `Ok(n)` arm of `client.stream.read()` in `poll_once_inner`. Blast radius: `ipc.rs` + unit test.
- **Recommended disposition:** `[next-phase]` — Preserves Phase 5C's pipelined-IPC and zero-idle-polling guarantees; small 1-file fix in `tycho-compositor` alongside Phase 5D.

### Card 4 — Transient DRM async-flip errors (`EBUSY` / `EACCES`) permanently latch tearing off
- **Class:** `new defect` | **Severity:** `medium`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:621-646`, `components/tycho-compositor/src/drm_backend.rs:1273-1275`
- **Impact:** Concrete runtime degradation on DRM/KMS: a transient `EBUSY` or VT-pause `EACCES`/`EPERM` on `submit_async` permanently latches `async_flip_rejected_for_config = true` (`tearing_supported = false`) until a modeset/reconfigure.
- **Fix sketch:** Treat `EACCES`/`EPERM` on `AsyncIo` as device-inactive and retry `EBUSY` synchronously for that frame without latching capability rejection; latch only on driver capability errors (`EINVAL`/`EOPNOTSUPP`/`ENOSYS`). Blast radius: `drm_backend.rs` + unit test.
- **Recommended disposition:** `[next-phase]` — Phase 5D already edits `drm_backend.rs` for multi-output KMS; folding this in avoids a second pass.

### Card 5 — Software screencopy `overlay_cursor` omits `CursorImageStatus::Named(_)` default cursor
- **Class:** `new defect` | **Severity:** `low`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:839-859`
- **Impact:** Headless/software-only parity gap: `overlay_cursor = 1` omits the default arrow cursor for `CursorImageStatus::Named(_)` (GPU/Glow path composites `default_cursor_buffer` properly).
- **Fix sketch:** Composite the `24x24` default arrow bitmap onto `SoftwareCanvas` when `cursor_status()` is `CursorImageStatus::Named(_)`. Blast radius: `capture.rs`, `state.rs`.
- **Recommended disposition:** `[backlog]` — Low-severity headless-only parity gap; does not affect live DRM/KMS or `winit` GPU screencopy.

## Handoff

- **Verdict:** Pass with 4 `next-phase` compositor defects (`BUG-0198`–`BUG-0201`) and 1 `backlog` parity gap (`BUG-0202`); 0 regressions. All 10 Phase 5C target items closed (`BUG-0018`, `BUG-0167`, `BUG-0171`–`BUG-0175`, `TASK-0164`, `TASK-0165`, `TASK-0167`).
- **Nebulous stage:** `post_production` (no transition; aligned with D16 toward `v1.0.0-rc2`).
- **Filed `next-phase` (`post_production`, `tycho-compositor`):**
  - `BUG-0198` (`high`): Guard `XdgShellHandler::grab` against `is_session_locked()`, validate keyboard+pointer grab eligibility atomically, and unset keyboard popup grabs on lock (`shell.rs`, `state.rs`).
  - `BUG-0199` (`medium`): Stop early-returning on non-Meta `W`/`A`/`S`/`D` presses in `InputRouter::handle_key_with_raw` when `wasd_resize_chords = true` (`input.rs`).
  - `BUG-0200` (`medium`): Drain buffered complete lines in `IpcServer::poll_once_inner` outside `Ok(n)` so pipelined commands after `ReloadInputConfig` do not stall/spin on `WouldBlock` (`ipc.rs`).
  - `BUG-0201` (`medium`): Classify `AsyncIo` `EACCES`/`EPERM` as device-inactive and retry transient `EBUSY` sync without permanently latching DRM async tearing off (`drm_backend.rs`).
- **Filed `backlog` (`backlog`, `tycho-compositor`):**
  - `BUG-0202` (`low`): Composite default `Named` cursor bitmap in software screencopy when `overlay_cursor` is set (`capture.rs`).
- **Deferred steps:** None remaining (`.phased/deferred/5Z.md` ratified via `2493f59` / `TASK-0185`; `STEP 5Z` closed).
- **Next action:** Fold `BUG-0198`–`BUG-0201` into an initial hardening step at the start of Phase 5D (`tycho-compositor` `Carbon` multi-output/DPMS/IME/output-management phase) per D18.
