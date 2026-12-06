# Phase 1 review (sub-phase 2)

- **Range:** `a8be3a764c68428a6ef0af3a4c0ecf0badce93a0..3d4bcca46a1f3de5cce6d66dfcbb3023ed75be2c`
- **Changed code files reviewed in full:**
  - `components/tycho-tiler/src/sticky.rs`
  - `components/tycho-compositor/Cargo.toml`, `components/tycho-compositor/Cargo.lock`
  - `components/tycho-compositor/src/ipc.rs`
  - `components/tycho-compositor/src/layout_bridge.rs`
  - `components/tycho-compositor/src/shell.rs`
  - `components/tycho-compositor/src/state.rs`
  - `components/tycho-compositor/src/input.rs`
  - `components/tycho-compositor/src/main.rs`

## Independent pass

### Findings

1. **Intercepted compositor hotkeys and chord keys leak orphan `KeyState::Released` events to focused clients** (`new defect`, `test defect`)
   - **Location:** `components/tycho-compositor/src/input.rs:126-182`, `components/tycho-compositor/src/state.rs:579-630`, test at `components/tycho-compositor/src/state.rs:1473-1494`
   - **Trigger:**
     1. Pressing and releasing any compositor-bound key (e.g., `Meta + W + Up`, `Meta + Arrow`, `Meta + F`, `Meta + Space`, `Meta + 1..9`): on press, `InputRouter::handle_key` returns `consumed = true` -> `FilterResult::Intercept`; on release, `input.rs:147` (`if !pressed || !self.modifiers.logo`) returns `consumed = false` -> `FilterResult::Forward`. Smithay's `KeyboardHandle::input_forward` unconditionally sends the key event to the focused client whenever the filter returns `Forward`.
     2. Releasing `Meta` before releasing a held chord prefix (`Meta` down -> `W` down -> `Meta` up -> `W` up): `update_modifiers` clears `self.held_edges` on `Meta` up (`input.rs:103-105`), so on `W` up `self.held_edges.len() < prev_len` (`input.rs:138`) is `false` and `W` release is forwarded.
   - **Effect:** Focused Wayland clients receive unmatched `wl_keyboard::Event::Key(..., Released)` events for every intercepted compositor binding and for `W/A/S/D` whenever `Meta` is released first.
   - **Test defect:** `seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags` (`state.rs:1473-1494`) omits `KeyState::Released` for `XKB_UP` and only tests releasing `XKB_W` while `Super_L` is still held; adding the real `XKB_UP` release fails the existing assertion on `state.rs:1491`.

2. **Pre-initial-commit `xdg_toplevel.set_fullscreen` requests are silently dropped** (`regression`)
   - **Location:** `components/tycho-compositor/src/shell.rs:193-195,222-240`, `components/tycho-compositor/src/state.rs:227-239,257-325`
   - **Trigger:** A client creates an `xdg_toplevel` and calls `xdg_toplevel.set_fullscreen` before its initial `wl_surface.commit` (permitted by the XDG shell spec for apps launching directly into fullscreen).
   - **Effect:** Because `new_toplevel` now defers `map_toplevel` via `pending_toplevels`, `fullscreen_request` calls `self.tile_id_for_surface(&surface)` which returns `None` and drops the request. At `<base>`, `new_toplevel` mapped immediately so pre-commit `set_fullscreen` was honored.

3. **HiDPI `resize_output` mixes physical output dimensions into logical `WorkspaceSet` and sends duplicate configures** (`new defect`)
   - **Location:** `components/tycho-compositor/src/state.rs:836-862`, `components/tycho-compositor/src/main.rs:229-234,305-310`
   - **Trigger:** `TychoCompositorState::resize_output(width, height, scale_factor)` (invoked from `WinitEvent::Resized { size, scale_factor }`) with `scale_factor != 1.0` (e.g., `3840x2160` physical at `scale_factor = 2.0`), or any resize with tracked windows.
   - **Effect:**
     - `resize_output` sets `Output`'s physical mode to `(3840, 2160)` and scale to `Scale::Fractional(2.0)`, then passes raw physical `(clamped_w, clamped_h)` to `self.workspaces.set_output_dimensions(clamped_w, clamped_h)` (`state.rs:853`), while `arrange_layers_and_resnap` (`state.rs:859`) sets `usable_area` from `LayerMap::non_exclusive_zone()` in **logical** coordinates `(1920, 1080)`. Fullscreen windows consequently receive `3840x2160` logical configure sizes (2x oversized), and `main.rs:306` transforms absolute pointer coordinates against `3840x2160` instead of `1920x1080` (breaking pointer hit-testing by 2x).
     - On every resize (even at `scale_factor = 1.0`), `resize_output` calls `apply_window_rect` for `set_output_dimensions` and then immediately calls `arrange_layers_and_resnap` which calls `apply_window_rect` again, emitting duplicate `xdg_toplevel.configure` events per window (the first with stale/clamped usable area when exclusive zones exist).

4. **`sync_active_workspace_space` remaps windows in unordered `HashMap` order, scrambling floating/fullscreen z-order** (`new defect`)
   - **Location:** `components/tycho-compositor/src/state.rs:386-409`
   - **Trigger:** Switching away from and back to a workspace containing tiled windows alongside a floating or fullscreen window (via `apply_action(SwitchWorkspace)` or IPC `SwitchWorkspace`).
   - **Effect:** `sync_active_workspace_space` iterates `self.tile_to_window` (`HashMap<TileId, Window>`) and calls `self.space.map_element(window, loc, false)` on each window. Because inactive-workspace windows were unmapped from `Space`, remapping them in arbitrary `HashMap` order can bury floating or fullscreen windows underneath tiled windows. (Similarly, clicking an already-focused window in `handle_pointer_button` at `state.rs:739-745` raises it without calling `request_redraw()` when `focus_changed` is `false`.)

5. **Compositor `Meta`-drag grabs leak pointer events to clients, trigger on non-left buttons, and survive workspace switches** (`new defect`)
   - **Location:** `components/tycho-compositor/src/state.rs:668-777`, `components/tycho-compositor/src/state.rs:497-553,867-915`
   - **Trigger:** Holding `Meta` and clicking/dragging a floating window, or switching workspaces (`Meta + 2` / IPC `SwitchWorkspace`) while holding the pointer button.
   - **Effect:**
     - `handle_pointer_button` (`state.rs:764-776`) and `handle_pointer_motion_logical` (`state.rs:688-702`) still forward `wl_pointer.button` and `wl_pointer.motion` to the underlying client during an active `self.floating_drag`, causing unintended clicks/selection inside the dragged app.
     - `state.rs:746` checks `self.input_router.modifiers().logo` without checking `button_code == BTN_LEFT (0x110)`, so `Meta + Right/Middle-Click` also initiates a floating move drag.
     - Neither `apply_action` nor `poll_ipc` clears `self.floating_drag` on workspace change, so moving the pointer after switching to workspace 2 continues dragging the hidden floating window on workspace 1.

6. **Half-closed IPC client (`shutdown(Shutdown::Write)`) drops unflushed outbound `write_buf` response** (`new defect`)
   - **Location:** `components/tycho-compositor/src/ipc.rs:224-308`
   - **Trigger:** A client writes a valid request and immediately calls `shutdown(Shutdown::Write)` while the server's response hits `WouldBlock` and remains partially/fully queued in `client.write_buf`.
   - **Effect:** The read loop in `IpcServer::poll_once` (`ipc.rs:234-237`) immediately sees `Ok(0)` (peer EOF on read side), sets `keep = false`, and drops the `ClientConn` (and `UnixStream`) before `client.write_buf` is flushed, truncating or dropping the client's response.

7. **`winit` backend acknowledges layer-shell frame callbacks without rendering layer surfaces** (`old bug`, surfaced by new `layer.send_frame` loop)
   - **Location:** `components/tycho-compositor/src/main.rs:240-255,280-288`
   - **Trigger:** Running `--backend winit` with any mapped `zwlr_layer_shell_v1` client (bar, launcher, OSD).
   - **Effect:** `WinitEvent::Redraw` now calls `layer.send_frame(...)` (`main.rs:280-288`), but `render_output` (`main.rs:251-252`) still passes `[&state.space]` and `&[]` for custom elements, so layer-shell surfaces are never composited into the `winit` framebuffer.

8. **Inactive-workspace window map/unmap emits spurious `FocusChanged` IPC broadcasts** (`new defect`)
   - **Location:** `components/tycho-compositor/src/state.rs:321,343`
   - **Trigger:** A window maps onto (via `StartupRule`) or closes on an inactive workspace while the active workspace's focused window does not change.
   - **Effect:** `map_toplevel` and `unmap_toplevel` unconditionally call `self.broadcast_focus_changed()`, emitting duplicate `IpcEvent::FocusChanged` events even when active focus did not change (unlike `apply_action` and `ipc.rs::mutation_events`, which guard on focus/workspace change).

### Clean / Verified Areas
- `components/tycho-tiler/src/sticky.rs`: Transitive BFS connected-component traversal in `resize_floating_seam` correctly handles T-junctions in both positive and negative delta directions and aborts atomically on `min_size` / `screen_bounds` violations without mutating caller state.
- `components/tycho-compositor/src/ipc.rs`: Inbound 64 KiB frame cap (`MAX_IPC_LINE_BYTES`) drains newline-delimited frames inside the read loop, preventing unbounded pipelined buffer growth; outbound `MAX_IPC_WRITE_BUF_BYTES` (256 KiB) bounds slow-peer buffering; `WorkspaceChanged` / `FocusChanged` mutation events align with `apply_action`.
- `components/tycho-compositor/src/shell.rs` + `state.rs`: Deferred `new_toplevel` -> initial `commit` mapping, `XdgDecorationHandler` pending guard, `window_for_wl_surface` lookup for inactive workspaces, `State::Activated` / `State::Fullscreen` configure tracking, and real `zwlr_layer_shell_v1` exclusive-zone roundtrip tests all trace cleanly (modulo Findings 2 & 8).
- **Sensitive data check:** No real IPs, hostnames, emails, tokens, credentials, client names, or internal paths found in any changed file.
- **Static & test checks executed:**
  - `components/tycho-tiler`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (23 passed).
  - `components/tycho-compositor`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy --workspace --all-targets --features winit-backend -- -D warnings`, and `XDG_RUNTIME_DIR=/tmp cargo test --workspace` (23 passed; note `seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags` requires writable `XDG_RUNTIME_DIR` for Smithay keymap shm creation).

### Not Checked
- **Dirty working tree:** `components/tycho-compositor/src/drm_backend.rs` has substantial uncommitted local modifications in the working tree not present in `a8be3a76..3d4bcca4`; these uncommitted edits were excluded from this committed-range review.
- Live graphical runtime execution of `--backend winit` and `--backend drm` (no display server or KMS hardware in sandbox).
- `cargo test` with `--features winit-backend` or `--features drm-kms`.
- Files untouched in `a8be3a76..3d4bcca4` (e.g., `output_config.rs`, `tycho-tiler/{grid,slippery,profile}.rs`).

<!-- SEALED: Independent pass locked -->


## Contract pass

### Step-by-Step Verification (`STEP 1I`–`STEP 1L` + `[USER] 1M`)

- **`STEP 1I` (`TASK-0046`, closed — `BUG-0015`, `TASK-0009`):** Fully met. `components/tycho-tiler/src/sticky.rs` traverses the transitive collinear seam component via BFS, preserves ungrouped and disconnected windows, aborts atomically on `min_size` / `screen_bounds`, passes `t_junction_transitive_seam_resize_and_atomic_block`, and retains zero Wayland/Smithay dependencies.
- **`STEP 1J` (`TASK-0047`, closed — `BUG-0016`, `BUG-0009`, `BUG-0010`, `BUG-0011`):** Met for all contracted behaviors (`MAX_IPC_WRITE_BUF_BYTES`, iterative `\n`-delimited framing, exact `65_536`-byte frame acceptance, bounded non-blocking outbound `VecDeque<u8>` queues, IPC mutation event parity, and `WorkspaceSet::{set_output_dimensions, set_window_app_id, focus_window}`). New edge-case defect: Finding 6 (half-closed client write-side EOF drops unflushed `write_buf`).
- **`STEP 1K` (`TASK-0048`, closed — `BUG-0009`, `BUG-0010`, `BUG-0011`, `BUG-0014`, `TASK-0044`):**
  - *Deferral/restage audit (`.phased/deferred/1K.md`, `TASK-0050`):* Initial attempt was deferred because adding `wayland-protocols-wlr` modified `Cargo.lock` outside `ALLOWED_FILES`; restaged (`Restaged: 1`) with `Cargo.lock` added and completed cleanly. **Recommendation: ratify.**
  - *Contract gaps / regressions:*
    - Finding 2 (`regression`, origin `plan`+`coder`): Deferring `new_toplevel` until initial `commit` broke pre-commit `xdg_toplevel.set_fullscreen` requests because `fullscreen_request` only checks `surface_to_tile`.
    - Finding 3 (`new defect`, origin `plan`+`coder`): The step contract explicitly directed passing `(clamped_w, clamped_h)` into `workspaces.set_output_dimensions` before `arrange_layers_and_resnap`, which mixes physical output dimensions into logical `WorkspaceSet` when `scale_factor != 1.0` and emits duplicate `xdg_toplevel.configure` events on every resize.
    - Finding 4 (`new defect`, origin `coder`): `sync_active_workspace_space` iterates unordered `HashMap` `tile_to_window`, scrambling floating/fullscreen z-order on workspace switch.
    - Finding 8 (`new defect`, origin `coder`): `map_toplevel` / `unmap_toplevel` unconditionally broadcast `FocusChanged` even when the mapped/unmapped window is on an inactive workspace.
- **`STEP 1L` (`TASK-0049`, closed — `BUG-0012`, `BUG-0013`, `TASK-0044`):**
  - *Deferral/restage audit (`.phased/deferred/1L.md`):* Cascade-deferred on `1K`'s `PRE_GATE`, then executed cleanly after `1K` landed. **Recommendation: ratify.**
  - *Contract gaps / defects:*
    - Finding 1 (`new defect` + `test defect`, origin `plan`+`coder`): The contract defined `InputOutcome.consumed` for press events and `W/A/S/D` releases while `held_edges` is non-empty, omitting keycode-level release suppression for intercepted hotkeys and `Meta`-released-before-`W` chords; the test spec likewise omitted `XKB_UP` release.
    - Finding 5 (`new defect`, origin `plan`+`coder`): The contract required forwarding `MotionEvent`/`ButtonEvent` through `seat.get_pointer()` without suppressing client delivery during an active compositor `floating_drag`, without restricting drag start to `BTN_LEFT`, and without cancelling `floating_drag` on workspace switch.
    - Finding 7 (`contract gap` against `BUG-0013` / `old bug`, origin `plan`): `BUG-0013` explicitly included `layer-shell rendering` in `winit`, but `STEP 1L` only wired `layer.send_frame(...)` and `layer_map.cleanup()`, leaving `render_output` with `&[]` custom elements so layer surfaces are still not composited in `winit`.
- **`[USER] 1M` (`BUG-0007`, `BUG-0008`, `FEAT-0023`) & `[USER] 1G`:** Not yet committed in `HEAD` (`3d4bcca4`); `components/tycho-compositor/src/drm_backend.rs` currently holds uncommitted working-tree edits. Keep `BUG-0007`, `BUG-0008`, and `FEAT-0023` open until `[USER] 1M` is committed/verified and `[USER] 1G` succeeds.

### Independent Finding Origins
| # | Finding | Class | Origin |
|---|---|---|---|
| F1 | Intercepted hotkeys & `Meta`-first chord releases leak orphan `KeyState::Released` to clients (+ test gap) | `new defect` / `test defect` | `plan` + `coder` |
| F2 | Pre-initial-commit `xdg_toplevel.set_fullscreen` silently dropped | `regression` | `plan` + `coder` |
| F3 | HiDPI `resize_output` mixes physical dims into logical `WorkspaceSet` + duplicate configures | `new defect` | `plan` + `coder` |
| F4 | `sync_active_workspace_space` remaps in random `HashMap` order, scrambling floating/fullscreen z-order | `new defect` | `coder` |
| F5 | Compositor `Meta`-drag leaks pointer clicks/motion to apps, triggers on non-left buttons, survives workspace switch | `new defect` | `plan` + `coder` |
| F6 | Half-closed IPC client (`shutdown(Shutdown::Write)`) drops unflushed `write_buf` on `Ok(0)` | `new defect` | `coder` |
| F7 | `winit` backend sends layer-shell `frame` callbacks without rendering layer surfaces in `render_output` | `contract gap` / `old bug` | `plan` |
| F8 | Inactive-workspace `map_toplevel` / `unmap_toplevel` emits spurious `FocusChanged` IPC broadcasts | `new defect` | `coder` |

## Pre-filing Triage (Pending Operator Approval)

### Finding Triage Cards

#### F1 — Intercepted compositor hotkeys & `Meta`-first chord releases leak orphan `KeyState::Released`
- **Class:** `new defect` + `test defect`
- **Origin:** `plan` + `coder`
- **Location:** `.rocket/` `tycho-compositor` — `components/tycho-compositor/src/input.rs:126-182`, `components/tycho-compositor/src/state.rs:579-630,1473-1494`
- **Impact:** Runtime — every compositor hotkey (`Meta+Arrow`, `Meta+W+Up`, `Meta+F`, `Meta+Space`, `Meta+1..9`) and every `Meta`-released-before-`WASD` chord leaks an unmatched `wl_keyboard::Event::Key(..., Released)` to the focused client.
- **Fix sketch:** Track intercepted `Keycode`s in a `HashSet<Keycode>` on `TychoCompositorState` (insert on intercepted `Pressed`, remove & intercept on `Released` even if `Meta` was already released); extend `seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags` to release `XKB_UP` and test `Super_L`-before-`W` release. Blast radius: `state.rs` (and optional cleanup in `input.rs`).
- **Recommended disposition:** `[next-phase]` (High-severity daily-use input leak directly tied to `BUG-0012`; quick single-file fix).

#### F2 — Pre-initial-commit `xdg_toplevel.set_fullscreen` silently dropped
- **Class:** `regression`
- **Origin:** `plan` + `coder`
- **Location:** `.rocket/` `tycho-compositor` — `components/tycho-compositor/src/shell.rs:193-195,222-240`, `components/tycho-compositor/src/state.rs:227-239,257-325`
- **Impact:** Runtime — Wayland apps/games requesting `xdg_toplevel.set_fullscreen` before initial `wl_surface.commit` (valid per XDG shell spec) fail to open fullscreen.
- **Fix sketch:** Record a `requested_fullscreen: bool` flag alongside pending toplevels (updated in `fullscreen_request`/`unfullscreen_request` when pending) and apply `workspaces.set_fullscreen(tile_id, true)` inside `map_toplevel` before sending the initial configure; add round-trip test. Blast radius: `state.rs`, `shell.rs`.
- **Recommended disposition:** `[next-phase]` (True regression introduced in `STEP 1K`).

#### F3 — HiDPI `resize_output` mixes physical dimensions into logical `WorkspaceSet` and emits duplicate configures
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `.rocket/` `tycho-compositor` — `components/tycho-compositor/src/state.rs:836-862`, `components/tycho-compositor/src/main.rs:182-184,229-234,305-310`
- **Impact:** Runtime — on any display with `scale_factor != 1.0`, fullscreen windows receive physical (2x oversized) logical configures and `winit` absolute pointer hit-testing is off by `scale_factor`; at all scales, every resize sends duplicate configures per window.
- **Fix sketch:** Convert physical `(clamped_w, clamped_h)` to logical dimensions via `scale_factor` before `workspaces.set_output_dimensions(logical_w, logical_h)`, skip the redundant pre-`arrange_layers_and_resnap` configure loop so `arrange_layers_and_resnap` emits a single post-exclusive-zone configure pass, and sync initial winit scale in `main.rs`. Blast radius: `state.rs`, `main.rs`.
- **Recommended disposition:** `[next-phase]` (High-severity HiDPI coordinate mismatch directly tied to `BUG-0010` and Phase 2 XWayland/DPI work).

#### F4 — `sync_active_workspace_space` remaps windows in unordered `HashMap` order, scrambling z-order
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` `tycho-compositor` — `components/tycho-compositor/src/state.rs:386-409,739-745`
- **Impact:** Runtime — switching away from and back to a workspace with mixed tiled + floating/fullscreen windows can bury floating or fullscreen windows underneath tiled windows; clicking an already-focused window raises it without `request_redraw()`.
- **Fix sketch:** Sort active-workspace windows deterministically before remapping into `Space` (tiled first, floating above tiled, fullscreen on top, focused window raised last), and call `request_redraw()` when `raise_element` changes z-order. Blast radius: `state.rs`.
- **Recommended disposition:** `[next-phase]` (Visible runtime breakage on workspace switches with floating/fullscreen windows).

#### F5 — Compositor `Meta`-drag leaks pointer clicks/motion to clients, triggers on non-left buttons, and survives workspace switch
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `.rocket/` `tycho-compositor` — `components/tycho-compositor/src/state.rs:497-553,668-777,867-915`
- **Impact:** Runtime — `Meta + Drag` on a floating window triggers unintended clicks/selection inside the app, `Meta + Right/Middle-Click` starts a move drag, and switching workspaces mid-drag continues dragging the hidden window on the previous workspace.
- **Fix sketch:** Restrict drag start to `BTN_LEFT (0x110)`, suppress `pointer.button`/`pointer.motion` client forwarding while `self.floating_drag` is active (and on the release ending it), and clear `self.floating_drag = None` on workspace switch in `apply_action`/`poll_ipc`. Blast radius: `state.rs`.
- **Recommended disposition:** `[backlog]` (Non-regression medium UX defect after 1 fix sub-phase; see Decision Brief below if operator prefers bundling with F1–F4).

#### F6 — Half-closed IPC client (`shutdown(Shutdown::Write)`) drops unflushed `write_buf`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` `tycho-compositor` — `components/tycho-compositor/src/ipc.rs:224-308`
- **Impact:** Runtime edge case — one-shot IPC clients that write a request and immediately `shutdown(Shutdown::Write)` while the socket hits `WouldBlock` lose their queued response when `read()` returns `Ok(0)`.
- **Fix sketch:** Track `read_closed: bool` on `ClientConn`; on `Ok(0)`, stop reading but retain the connection in `self.clients` until `write_buf.is_empty()` or `flush_outbound` fails. Blast radius: `ipc.rs`.
- **Recommended disposition:** `[backlog]` (Low/medium edge case under backpressure; non-regression).

#### F7 — `winit` backend acknowledges layer-shell frame callbacks without rendering layer surfaces
- **Class:** `contract gap` / `old bug`
- **Origin:** `plan`
- **Location:** `.rocket/` `tycho-compositor` — `components/tycho-compositor/src/main.rs:240-255,280-288`
- **Impact:** Runtime — `zwlr_layer_shell_v1` clients (`bar`, `launcher`, `osd`) receive frame callbacks in `--backend winit` but never appear on screen because `render_output` receives `&[]` custom elements instead of layer render elements.
- **Fix sketch:** Collect `render_elements` from `layer_map_for_output(&state.output)` (split by `Background`/`Bottom` vs `Top`/`Overlay` around `state.space` or via `CustomRenderElements`) in `run_winit`'s `WinitEvent::Redraw` (and verify parity with DRM backend). Blast radius: `main.rs`.
- **Recommended disposition:** `[backlog]` (Non-regression medium gap; only needed visually once `bar`/`launcher`/`osd` exist in Phase 4 or for nested `winit` layer smoke tests — see Decision Brief).

#### F8 — Inactive-workspace `map_toplevel` / `unmap_toplevel` emits spurious `FocusChanged` IPC broadcasts
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `.rocket/` `tycho-compositor` — `components/tycho-compositor/src/state.rs:321,343`
- **Impact:** Minor runtime noise — IPC subscribers (future `bar`) receive duplicate `FocusChanged` events for unchanged active-workspace focus when a window opens/closes on a background workspace.
- **Fix sketch:** Record `prev_focused = self.workspaces.focused_window()` before `map_window`/`unmap_window` and call `broadcast_focus_changed()` only when `self.workspaces.focused_window() != prev_focused`. Blast radius: `state.rs`.
- **Recommended disposition:** `[backlog]` (Low-severity non-regression).

### Proposed `Advances:` / Tracker Closures
- **Close (verified complete):** `BUG-0009`, `BUG-0010`, `BUG-0011`, `BUG-0012`, `BUG-0013` (with F7 filed separately for `winit` layer rendering), `BUG-0014`, `BUG-0015`, `BUG-0016`, `TASK-0009`, `TASK-0044`.
- **Keep open:** `BUG-0007`, `BUG-0008`, `FEAT-0023` (awaiting commit & `--all-features` verification of `[USER] 1M` in `drm_backend.rs` + `[USER] 1G` smoke run).

## Handoff

- **Verdict:** Conditional pass on `STEP 1I`–`STEP 1L` (`tycho-tiler` complete; `tycho-compositor` has 6 active-phase bugs to fix before Phase 3/4, and `[USER] 1M` in `drm_backend.rs` is still uncommitted in working tree).
- **Closed (`Advances:`):** `BUG-0009`–`BUG-0016`, `TASK-0009` (`tycho-tiler` complete), `TASK-0044`.
- **Still open (`[USER] 1M` + `[USER] 1G`):** `BUG-0007`, `BUG-0008`, `FEAT-0023` (awaiting commit & `--all-features` verification of uncommitted `drm_backend.rs` + nested `winit` smoke run).
- **Next-phase (`pre_production` / `tycho-compositor`, fix before Phase 3/4):**
  - `BUG-0020` (`high`): Suppress orphan `KeyState::Released` events for intercepted hotkeys and `Meta`-first chord releases (`state.rs`, `input.rs`) + extend keyboard test.
  - `BUG-0021` (`high`, regression): Honor pre-initial-commit `xdg_toplevel.set_fullscreen` requests on deferred map (`shell.rs`, `state.rs`).
  - `BUG-0022` (`high`): Convert physical `resize_output` dims to logical `WorkspaceSet` coords on HiDPI, deduplicate configures, and sync initial winit scale (`state.rs`, `main.rs`).
  - `BUG-0023` (`medium`): Preserve deterministic tiled/floating/fullscreen z-order in `sync_active_workspace_space` and redraw on raise (`state.rs`).
  - `BUG-0024` (`medium`): Gate `Meta`-drag on `BTN_LEFT`, suppress client pointer forwarding during drag, and cancel drag on workspace switch (`state.rs`).
  - `BUG-0025` (`medium`): Render `zwlr_layer_shell_v1` surfaces in `winit` backend `render_output` (required before Phase 3 `display-wallpaper` & Phase 4 shell chrome).
- **Backlog (`backlog` / `tycho-compositor`):**
  - `BUG-0026` (`low`): Drain unflushed IPC `write_buf` after half-closed client read EOF (`ipc.rs`).
  - `BUG-0027` (`low`): Guard `map_toplevel`/`unmap_toplevel` `FocusChanged` broadcasts against unchanged active focus (`state.rs`).
- **Deferrals:** `1K` (`TASK-0050`) and `1L` restages ratified; no deferred steps require re-splitting.
- **Note for next `phase-plan`:** Commit/verify `[USER] 1M` (`drm_backend.rs`) + `[USER] 1G` before closing `FEAT-0023`; schedule `BUG-0020`–`BUG-0025` at the front of Phase 2 so all compositor bugs are fixed before Phase 3/4.
