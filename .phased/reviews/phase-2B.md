# Phase 2B review

Range: `c4b0b65d6d21a6810b024c78b59393e36dc88989..b6b8f4119f9550c08d1f1a3bd0ad7ca9a953791f`

## Independent pass

### Findings

1. **[HIGH | new defect] Managed X11 windows deadlock and never map under `--xwayland`**
   - **Location:** `components/tycho-compositor/src/xwayland_bridge.rs:242-284` (and `132-199`)
   - **Trigger:** Any managed (non-override-redirect) X11 client requests mapping (`XMapWindow`) while `--xwayland` is active.
   - **Effect:** On `Event::MapRequest`, Smithay (`smithay-0.7.0/src/xwayland/xwm/mod.rs:1475-1532`) creates an unmapped reparenting frame window `frame_win`, maps the client window inside it, and invokes `XwmHandler::map_window_request`. XWayland does not realize `frame_win` or create/associate a `wl_surface` (`WL_SURFACE_SERIAL` → `XWaylandShellHandler::surface_associated`) until `frame_win` itself is mapped via `X11Surface::set_mapped(true)` (`conn.map_window(frame)`). However, `map_window_request` (`xwayland_bridge.rs:270-284`) checks `window.wl_surface()` (which is `None`), inserts `window` into `pending_map_requests`, and returns without calling `window.set_mapped(true)` or `window.configure(...)`, deferring `set_mapped(true)` into `map_managed_x11_window` (`xwayland_bridge.rs:182`) which only runs after `surface_associated`. This creates a circular deadlock: no managed X11 window is ever mapped, associated with a `wl_surface`, tiled, focused, or rendered.

2. **[HIGH | new defect] Session lock leaves seat pointer focus, active touch contacts, and suppressed input tracking intact — input leaks to unlocked desktop clients**
   - **Location:** `components/tycho-compositor/src/session.rs:49-58`, `components/tycho-compositor/src/state.rs:345-348, 969-974, 1219-1234, 1326-1418`, `components/tycho-compositor/src/virtual_input.rs:395-402`
   - **Trigger:**
     - Pointer is hovering over an unlocked window/layer surface when `ext_session_lock_manager_v1.lock()` fires, and the user clicks a mouse button or sends a scroll axis frame before moving the pointer.
     - A touch contact is down on a normal client surface when `lock()` fires, then moves or releases.
     - A `Meta`-drag (`suppressed_pointer_buttons`) or intercepted key (`intercepted_keycodes`) is held when `lock()` fires and released while locked.
   - **Effect:** `SessionLockHandler::lock` clears `floating_drag`, `on_demand_layer_focus`, keyboard focus, and selection focus, but never clears seat pointer focus (`pointer.motion(self, None, ...)` + `pointer.frame(self)`), never cancels active touch contacts (`touch.cancel(self)`), and never clears `suppressed_pointer_buttons` or `intercepted_keycodes`. While locked, `handle_pointer_button` (`state.rs:1219-1234`) and virtual-pointer `Frame` (`virtual_input.rs:395-402`) deliver clicks/scrolls straight to the stale pre-lock pointer focus (an unlocked desktop client behind the lock screen), and active touch slots continue delivering motion/up events to the pre-lock client. Stale entries in `suppressed_pointer_buttons` and `intercepted_keycodes` also bypass cleanup while locked and swallow subsequent unlocked releases.

3. **[MEDIUM | new defect] `IpcCommand::InjectTouch` bypasses the locked-session IPC gate**
   - **Location:** `components/tycho-compositor/src/ipc.rs:439-463, 712-739`, `components/tycho-compositor/src/state.rs:1730-1750`
   - **Trigger:** Session is locked via `ext-session-lock-v1`, and an IPC client sends `IpcCommand::InjectTouch`.
   - **Effect:** `IpcServer::handle_line` rejects all other mutating commands with `"session_locked"`, but omits `IpcCommand::InjectTouch { .. }`. `poll_ipc()` subsequently drains and dispatches those touch events through `handle_touch_down`/`motion`/`up`, allowing any local IPC caller to inject synthetic touch input onto the active `LockSurface` and repeatedly call `notify_idle_activity()` while locked.

4. **[MEDIUM | new defect] Locker crash/disconnect while locked does not trigger a blackout redraw or evict dead `LockSurface` entries**
   - **Location:** `components/tycho-compositor/src/session.rs:44-103`, `components/tycho-compositor/src/state.rs:351-358`, `components/tycho-compositor/src/main.rs:437-449`, `components/tycho-compositor/src/drm_backend.rs:1420-1457`
   - **Trigger:** The active `ext-session-lock-v1` locker client crashes or disconnects without calling `unlock_and_destroy()`.
   - **Effect:** Although `active_lock_surface()` filters out dead surfaces via `surface.alive()`, neither the compositor state nor the `winit`/`drm` loops detect the liveness transition to evict the dead `LockSurface` and call `request_redraw()`. Because both backends redraw on demand (`needs_redraw`), the crashed locker's last rendered frame stays frozen on screen instead of immediately repainting solid black until an unrelated event requests a redraw.

5. **[MEDIUM | new defect] Override-redirect X11 windows never receive `Window::on_commit()` and are buried behind managed windows by z-order reapplication**
   - **Location:** `components/tycho-compositor/src/shell.rs:86-94`, `components/tycho-compositor/src/xwayland_bridge.rs:242-246, 286-295, 385-403`, `components/tycho-compositor/src/state.rs:617-621, 672-694`
   - **Trigger:** An X11 application opens an override-redirect popup/menu/tooltip, commits buffers, or any focus/click/action runs `reapply_active_workspace_z_order()`.
   - **Effect:**
     - `CompositorHandler::commit` (`shell.rs:91`) only calls `window.on_commit()` via `window_for_wl_surface(&root)`, which searches `surface_to_tile` → `tile_to_window` and misses `xwayland_runtime.override_redirect_windows`. Because `Window::on_commit()` refreshes `Window`'s cached bounding box (`smithay-0.7.0/src/desktop/wayland/window.rs:324-328`), override-redirect X11 windows retain an empty `0x0` bbox in `Space` and fail pointer/touch `element_under` hit-testing.
     - `reapply_active_workspace_z_order()` raises all managed `Tiled`/`Floating`/`Fullscreen` windows without re-raising override-redirect windows above them, burying X11 menus/popups behind normal windows.

6. **[MEDIUM | new defect] Floating X11 `configure_request` desynchronizes `WorkspaceSet` (without dimension clamping), and `XwmHandler::disconnected` leaks tracked X11 windows**
   - **Location:** `components/tycho-compositor/src/xwayland_bridge.rs:333-366, 459-462`
   - **Trigger:**
     - A floating managed X11 window sends `ConfigureRequest` with updated geometry.
     - The `Xwayland` server disconnects or crashes (`XwmHandler::disconnected`).
   - **Effect:**
     - `configure_request` updates the X11 surface and `Space` directly without updating `WorkspaceSet` (`WindowMode::Floating`), so the next workspace switch, drag, or `sync_active_workspace_space()` snaps the window back to its stale rect. Requested `w`/`h` (`u32`) are cast to `i32` without clamping to `>= 1`.
     - `disconnected` only clears `wm` and `display_number`, leaving orphaned entries in `x11_window_to_tile`, `pending_map_requests`, `override_redirect_windows`, `tile_to_window`, `surface_to_tile`, `workspaces`, and `space`.

7. **[MEDIUM | test defect] `xwayland_bridge.rs` tests do not exercise X11 window lifecycle handlers**
   - **Location:** `components/tycho-compositor/src/xwayland_bridge.rs:471-623`
   - **Trigger:** Running `cargo test --workspace --all-features`.
   - **Effect:** Tests cover only `xft_dpi_for_scale` arithmetic and hiding `xwayland_shell_v1` from regular clients; none exercise `map_window_request`, `surface_associated`, `configure_request`, `fullscreen_request`, or override-redirect handling, allowing Finding 1's complete mapping deadlock and Findings 5–6 to pass CI undetected.

8. **[LOW | new defect] XWayland `DISPLAY` number is never logged or exposed, `spawn_xwayland` lacks a double-spawn guard, and X11↔Wayland selection bridge methods are empty stubs**
   - **Location:** `components/tycho-compositor/src/xwayland_bridge.rs:59-113, 442-458`, `components/tycho-compositor/src/shell.rs:189-191`
   - **Trigger:** Launching `tycho-compositor --xwayland` (with `--features xwayland`) and attempting to discover `DISPLAY` or copy/paste between Wayland and X11 clients.
   - **Effect:** `XWaylandEvent::Ready` stores `display_number` without logging `DISPLAY=:{display_number}` or exposing it via IPC/env, so external launchers/users cannot discover the X11 display. `spawn_xwayland` does not guard against duplicate invocation. `XwmHandler::new_selection`/`send_selection` and `SelectionHandler` do not bridge clipboard/primary selections between Wayland and X11.

9. **[LOW | new defect] Virtual pointer axis/scroll frames do not report `ext-idle-notify-v1` activity**
   - **Location:** `components/tycho-compositor/src/virtual_input.rs:395-402`
   - **Trigger:** A `zwlr_virtual_pointer_v1` client sends axis scroll events + `frame` while an `ext-idle-notify-v1` listener is idled.
   - **Effect:** Unlike keyboard, pointer motion/button, and touch handlers, `Request::Frame` delivers `pointer.axis(...)` without calling `state.notify_idle_activity()`, so scroll-only virtual pointer input does not resume idle notifications.

10. **[LOW | new defect] DRM backend emits `ext_session_lock_v1.locked` on `queue_buffer` rather than after VBlank**
    - **Location:** `components/tycho-compositor/src/drm_backend.rs:1156-1164, 1240-1253`
    - **Trigger:** Locking the session on the DRM/KMS backend.
    - **Effect:** `confirm_pending_session_lock()` runs as soon as `gbm_surface.queue_buffer(...)` succeeds rather than waiting for the queued blackout frame's `DrmEvent::VBlank`, creating up to one refresh period where the pre-lock framebuffer is still scanning out after `locked` is emitted.

### What was traced and not checked
- **Traced:** Every diff hunk across all 11 modified/added files in `components/tycho-compositor/` (`Cargo.toml`, `Cargo.lock`, `lib.rs`, `main.rs`, `drm_backend.rs`, `capture.rs`, `ipc.rs`, `shell.rs`, `state.rs`, `session.rs`, `xwayland_bridge.rs`), sibling callers in `virtual_input.rs` and `layout_bridge.rs`, Smithay 0.7.0 internals for `X11Wm`/`X11Surface`, `Window::on_commit`, and `SessionLock`, sensitive-data scan (clean), and removed-assertion scan (none removed).
- **Not checked:** Live runtime execution on a physical/VM DRM-KMS TTY (`--backend drm`), live `Xwayland` binary launch + real X11 client connection, and interactive winit GUI smoke testing beyond the operator-provided `cargo test --all-features` and `winit` startup logs (note: the `[EGL] 0x300d (BAD_SURFACE) eglQuerySurface` log line in the operator's winit run originates from pre-existing `backend.buffer_age().unwrap_or(0)` in `main.rs:301`).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Contract & Deferral Assessment
- **STEP 2J (`TASK-0066`, `closed`):** Advertises and handles `ext-session-lock-v1`, `ext-idle-notify-v1`, `zwlr_data_control_manager_v1`, `ext-data-control-v1`, and `zwp_primary_selection_device_manager_v1`, wires keyboard/selection focus isolation and idle notifications across `state.rs`, and passes all 3 new protocol tests. However, real session-lock input isolation is incomplete due to **Finding 2** (seat pointer focus, active touch contacts, and suppressed input state are not cleared on lock) and **Finding 9** (virtual pointer axis frames in `virtual_input.rs`, which was outside `STEP 2J`'s `ALLOWED_FILES`, skip `notify_idle_activity()`).
- **STEP 2K (`TASK-0067`, `closed`):** Enforces software and GPU `LockSurface`-only rendering + blackout across `capture.rs`, `main.rs`, and `drm_backend.rs`, attaches `IdleNotifierState` to `winit`, confirms pending lock after cleared frames, and passes `software_screencopy_blackout_hides_windows_and_layers_while_locked`. Residual issues: **Finding 4** (crashed locker does not trigger a blackout redraw) and **Finding 10** (DRM confirms `locked` at `queue_buffer` before VBlank).
- **STEP 2L (`TASK-0068`, `closed`):** Fully meets contract — resolves `BUG-0037` (`on_demand_layer_focus` clears on same-window `FocusWindow` and window-targeting `apply_action`), exposes `caps_lock`/`num_lock`/`locked` in `CompositorStateSnapshot`, gates mutating IPC commands while locked, and adds `IpcCommand::InjectTouch` (explicitly left ungated while locked by the plan; surfaced in **Finding 3** for operator confirmation).
- **STEP 2M (`TASK-0069`, `closed` after `Restaged: 1` via `TASK-0071`) & STEP 2N (`TASK-0070`, `closed` after `Restaged: 1`):** Feature gate (`--features xwayland`), CLI `--xwayland` wiring across `headless`/`winit`/`drm-kms`, `XWaylandClientData` handling, `xft_dpi_for_scale`, and software screencopy X11 extraction match the literal contract text, **but** the contract's own sequencing instruction in `STEP 2M` ("once a managed `X11Surface` has both a map request and an associated `WlSurface`, ... call `x11.set_mapped(true)`") caused **Finding 1** (total mapping deadlock for all managed X11 windows). Additional gaps: **Findings 5, 6, 7, 8**.
- **`[USER] 1G`:** Operator verified `cargo fmt`, `cargo clippy --all-features`, `cargo test --all-features` (43 lib + 1 bin passing), and nested `winit` launch (`--backend winit --width 1920 --height 1080`, without `--xwayland`).
- **Deferrals & Amendments:** `.phased/deferred/2M.md` and `.phased/deferred/2N.md` (offline crate cache block) were resolved via `TASK-0071`, restaged, and completed. No unresolved deferrals or amendments remain.

### Nebulous Stage & Rocket Bench Audit
- **Nebulous stage:** `active_phase = "production"` (`pre_production`: 56/56 closed; `production`: 22/68 closed; `post_production`: 0/0; `backlog`: 15 items, 1 closed). Matches `**Nebulous stage:** production` in `STEPPED_IMPLEMENTATION_PLAN.md`; Phases 3–4 remain in `production` with zero release tags. **No stage transition needed.**
- **Rocket Bench audit:** `.rocket/` unchanged in Phase 2B; `rktb --path . audit --strict` exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`).
- **Duplicate check (`neb list --json`):** Zero existing `production` or `backlog` items duplicate Findings 1–10.

### Independent Finding Origins
| Finding | Class | Severity | Origin |
|---|---|---|---|
| 1. Managed X11 window `map_window_request` ↔ `surface_associated` deadlock | `new defect` | HIGH | `plan` (compounded by `coder`) |
| 2. Session lock leaves pointer focus, active touch slots & suppressed input state uncleared | `new defect` | HIGH | `plan` |
| 3. `IpcCommand::InjectTouch` not gated by `session_locked` | `new defect` | MEDIUM | `plan` |
| 4. Locker crash/disconnect does not evict dead `LockSurface` or trigger blackout redraw | `new defect` | MEDIUM | `coder` |
| 5. Override-redirect X11 windows skip `Window::on_commit()` and lose z-order | `new defect` | MEDIUM | `coder` |
| 6. Floating X11 `configure_request` desyncs `WorkspaceSet` & `disconnected` leaks state | `new defect` | MEDIUM | `coder` |
| 7. `xwayland_bridge.rs` tests omit X11 window mapping/configure/OR lifecycle coverage | `test defect` | MEDIUM | `plan` |
| 8. XWayland `DISPLAY` never logged/exposed, missing double-spawn guard, stub selection bridge | `new defect` | LOW | `plan` / `coder` |
| 9. Virtual pointer axis frames skip `notify_idle_activity()` | `new defect` | LOW | `plan` |
| 10. DRM backend confirms `ext_session_lock_v1.locked` at `queue_buffer` before VBlank | `new defect` | LOW | `plan` |

### Proposed `Advances:` Item Closures
- **Close `BUG-0037`:** Fixed in `STEP 2L` and verified by `ipc_same_window_focus_and_action_clear_on_demand_layer_focus`.
- **Close `FEAT-0023`:** Core compositor (`smithay` DRM/KMS + `winit`, `xdg-shell`, `wlr-layer-shell`, `tycho-tiler` instant snaps, IPC) complete and verified through `[USER] 1G`.
- **Keep `FEAT-0024` open:** Blocked by HIGH Findings 1 (XWayland managed windows cannot map) and 2 (session-lock pointer/touch isolation breach).

## Finding Triage Cards

### Card 1 — Managed X11 windows deadlock and never map under `--xwayland`
- **Class:** `new defect`
- **Origin:** `plan` (compounded by `coder`)
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/xwayland_bridge.rs:242-284`
- **Impact:** Runtime blocker — zero managed X11 windows can map, associate a `wl_surface`, tile, focus, or render when running `--xwayland`.
- **Fix sketch:** In `map_window_request`, allocate/map the `TileId` in `WorkspaceSet`, configure instant-snap geometry via `window.configure(rect)`, and call `window.set_mapped(true)` immediately so XWayland realizes `frame_win` and emits `WL_SURFACE_SERIAL`; attach `wl_surface` to `surface_to_tile` and refresh focus/redraw in `surface_associated`. Blast radius: `xwayland_bridge.rs` (1 file).
- **Recommended disposition:** `[next-phase]` (HIGH — directly blocks `FEAT-0024`).

### Card 2 — Session lock leaks pointer clicks/scrolls and active touch contacts to unlocked desktop clients
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/session.rs:49-58`, `components/tycho-compositor/src/state.rs:345-348, 969-974, 1219-1234`
- **Impact:** Runtime security/isolation defect — pointer clicks/axis scrolls before pointer movement and pre-lock touch drags continue delivering events to desktop applications behind the lock screen; stuck `suppressed_pointer_buttons`/`intercepted_keycodes` swallow input after unlock.
- **Fix sketch:** On `SessionLockHandler::lock`, clear `suppressed_pointer_buttons` and `intercepted_keycodes`, clear seat pointer focus (`pointer.motion(self, None, ...)` + `pointer.frame(self)`), and cancel active touch contacts (`touch.cancel(self)`). Blast radius: `session.rs`, `state.rs` (2 files).
- **Recommended disposition:** `[next-phase]` (HIGH — core `ext-session-lock-v1` security invariant).

### Card 3 — `IpcCommand::InjectTouch` bypasses the locked-session IPC gate
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/ipc.rs:439-463, 712-739`
- **Impact:** Runtime policy tradeoff — allows local IPC callers to inject touch onto `LockSurface` and reset idle timers while locked (mirrors `zwlr_virtual_pointer_v1`/`zwp_virtual_keyboard_v1`, which also remain active for remote-session unlock).
- **Fix sketch:** Either add `IpcCommand::InjectTouch { .. }` to the `self.locked` rejection match in `ipc.rs:439-451` (1 file) or retain intentional parity with virtual keyboard/pointer for remote-session unlock.
- **Recommended disposition:** `[drop]` (see Decision Brief below — intentional remote-session unlock parity per `STEP 2L`, safe once Card 2 clears stale pre-lock touch contacts).

### Card 4 — Locker crash/disconnect while locked does not trigger a blackout redraw or evict dead `LockSurface`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:351-358`, `components/tycho-compositor/src/main.rs:437-449`, `components/tycho-compositor/src/drm_backend.rs:1420-1457`
- **Impact:** Runtime visual/security defect — if the locker crashes while displaying UI, demand-driven `winit`/`drm` loops leave the stale frame on screen until an unrelated event triggers `request_redraw()`.
- **Fix sketch:** Add `pub fn cleanup_dead_lock_surfaces(&mut self)` on `TychoCompositorState` (retaining `surface.alive()`; if any removed, call `refresh_keyboard_focus()` and `request_redraw()`) and invoke it per tick in `main.rs` (`run_headless`/`run_winit`) and `drm_backend.rs`. Blast radius: `state.rs`, `main.rs`, `drm_backend.rs` (3 files).
- **Recommended disposition:** `[next-phase]` (MEDIUM — pairs cleanly with Card 2 in a single lock-hardening step).

### Card 5 — Override-redirect X11 windows skip `Window::on_commit()` and are buried by z-order reapplication
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/shell.rs:86-94`, `components/tycho-compositor/src/state.rs:617-621`, `components/tycho-compositor/src/xwayland_bridge.rs:242-246, 286-295`
- **Impact:** Runtime defect — X11 menus/dropdowns/tooltips keep an empty `0x0` bbox in `Space` (breaking hit-testing) and drop behind managed windows whenever z-order is reapplied.
- **Fix sketch:** Extend `window_for_wl_surface` (or commit hook) to also check `override_redirect_windows`, call `on_commit()` on OR `surface_associated`, and re-raise `override_redirect_windows` at the top of `reapply_active_workspace_z_order()`. Blast radius: `state.rs`, `shell.rs`, `xwayland_bridge.rs` (3 files).
- **Recommended disposition:** `[next-phase]` (MEDIUM — same XWayland fix step as Card 1).

### Card 6 — Floating X11 `configure_request` desyncs `WorkspaceSet` and `XwmHandler::disconnected` leaks X11 state
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/xwayland_bridge.rs:333-366, 459-462`
- **Impact:** Runtime defect — floating X11 windows snap back to stale rects on workspace switch/drag (and unvalidated `w`/`h` can pass `<= 0`), while `Xwayland` exit leaves ghost X11 tiles in `WorkspaceSet` and `Space`.
- **Fix sketch:** Clamp `w`/`h` to `>= 1` and sync floating rect into `WorkspaceSet` (e.g., via `drag_floating_window(..., Free)` or a dedicated `set_floating_rect` helper), and unmap/clear all tracked X11 windows and OR surfaces inside `XwmHandler::disconnected`. Blast radius: `xwayland_bridge.rs`, `layout_bridge.rs` (1–2 files).
- **Recommended disposition:** `[next-phase]` (MEDIUM — same XWayland fix step as Card 1 & 5).

### Card 7 — `xwayland_bridge.rs` tests omit X11 window mapping, configure, and override-redirect lifecycle coverage
- **Class:** `test defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/xwayland_bridge.rs:471-623`
- **Impact:** `synthetic/test-only` (CI blind spot) — allowed Card 1's total X11 mapping deadlock and Cards 5–6 to pass `--all-features` tests undetected.
- **Fix sketch:** Add unit/integration tests exercising managed X11 map-request → `set_mapped(true)` → `surface_associated` ordering, floating `configure_request` `WorkspaceSet` sync, OR z-order + `on_commit` bbox update, and `disconnected` cleanup. Blast radius: `xwayland_bridge.rs` (1 file).
- **Recommended disposition:** `[next-phase]` (MEDIUM — regression guard for Cards 1, 5, 6).

### Card 8 — XWayland `DISPLAY` never logged/exposed, missing double-spawn guard, and stub X11↔Wayland selection bridge
- **Class:** `new defect`
- **Origin:** `plan` / `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/xwayland_bridge.rs:59-113, 442-458`, `components/tycho-compositor/src/shell.rs:189-191`
- **Impact:** Runtime usability/feature gap — operators/launchers cannot see `DISPLAY=:{n}` in logs or IPC, calling `spawn_xwayland` twice spawns duplicate servers, and copy/paste between X11 and Wayland clients is unimplemented.
- **Fix sketch:** Log `DISPLAY=:{display_number}` in `XWaylandEvent::Ready`, guard `spawn_xwayland` against duplicate calls, and wire `X11Wm` ↔ `SelectionHandler` clipboard/primary bridging in Phase 3 (`desktop-compat`/`clipboard`). Blast radius: `xwayland_bridge.rs`, `shell.rs`, `ipc.rs` (2–3 files).
- **Recommended disposition:** `[backlog]` (LOW — `DISPLAY` logging & double-spawn guard are small polish; full X11↔Wayland clipboard bridging fits Phase 3 `desktop-compat`).

### Card 9 — Virtual pointer axis/scroll frames skip `ext-idle-notify-v1` activity reporting
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/virtual_input.rs:395-402`
- **Impact:** Minor runtime gap — scroll-only `zwlr_virtual_pointer_v1` input does not resume an idled `ext-idle-notify-v1` timer.
- **Fix sketch:** Call `state.notify_idle_activity();` inside `zwlr_virtual_pointer_v1::Request::Frame` when an axis frame is dispatched. Blast radius: `virtual_input.rs` (1 file).
- **Recommended disposition:** `[backlog]` (LOW — non-regression edge case).

### Card 10 — DRM backend confirms `ext_session_lock_v1.locked` at `queue_buffer` before VBlank
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:1156-1164, 1240-1253`
- **Impact:** Minor runtime edge case — up to one refresh interval (~8.3 ms at 120 Hz) between `locked` event emission and VBlank scanout of the blackout framebuffer.
- **Fix sketch:** Record a `pending_lock_flip` flag when `queue_buffer` succeeds during `Locking`, and invoke `confirm_pending_session_lock()` inside `DrmEvent::VBlank`. Blast radius: `drm_backend.rs` (1 file).
- **Recommended disposition:** `[backlog]` (LOW — sub-frame DRM timing refinement).

## Handoff

- **Verdict:** Changes Required (2 HIGH, 4 MEDIUM, 3 LOW filed). Recommend a focused 2-step Phase 2C fix pass (1: session-lock hardening; 2: XWayland mapping/OR/configure/disconnect + tests) before closing `FEAT-0024` and starting Phase 3.
- **Nebulous stage:** `production` (no stage transition executed).
- **Closed `Advances:` items:** `BUG-0037`, `FEAT-0023` (`FEAT-0024` remains `open`).
- **Next-phase (`production/tycho-compositor`, `pending`):**
  - `BUG-0041` [high] — Fix XWayland `map_window_request` ↔ `surface_associated` deadlock (`set_mapped(true)` before `surface_associated`).
  - `BUG-0042` [high] — Clear seat pointer focus, active touch contacts, and `suppressed_pointer_buttons`/`intercepted_keycodes` on `ext-session-lock-v1` lock.
  - `BUG-0043` [medium] — Evict dead `LockSurface` entries and request blackout redraw when locker client disconnects.
  - `BUG-0044` [medium] — Call `Window::on_commit()` for override-redirect X11 windows and preserve top z-order.
  - `BUG-0045` [medium] — Sync floating X11 `configure_request` rect into `WorkspaceSet` (clamp `>= 1`) and clean up X11 state on `disconnected`.
  - `TASK-0072` [medium] — Add XWayland lifecycle tests for managed mapping, floating configure, override-redirect, and disconnect.
- **Backlog (`backlog/tycho-compositor`, `pending`):**
  - `TASK-0073` [low] — Log/expose XWayland `DISPLAY`, guard duplicate `spawn_xwayland`, wire X11↔Wayland selection bridge.
  - `BUG-0046` [low] — Call `notify_idle_activity()` on `zwlr_virtual_pointer_v1` axis frames.
  - `BUG-0047` [low] — Defer DRM `confirm_pending_session_lock()` until `DrmEvent::VBlank`.
- **Deferred steps to re-split:** None (`2M`/`2N` completed after `TASK-0071`).
- **Decisions for operator:** None remaining.
