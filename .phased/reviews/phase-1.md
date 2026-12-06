# Phase 1 review

**Range:** `aa850269be6362945fa5d44f4de3446eb85a555f..33eae740e711b19f88761296f21d9cfd6ac8f81b`

## Independent pass

### Findings

1. **`components/tycho-compositor/src/drm_backend.rs:200,210,233,237,263-282`** — `new defect`
   - **Trigger:** Building with `--features drm-kms` or running `--backend drm`.
   - **Effect:** `run_drm_compositor` fails to compile under `--features drm-kms`: line 210 passes `config.ipc_socket_path` (`Option<PathBuf>`) to `init_headless_compositor` which expects `PathBuf` (`state.rs:553`), and lines 271–278 call `bootstrap.display.dispatch_clients` / `bootstrap.display.flush_clients` on `HeadlessBootstrap`, which has no `.display` field (`state.rs:541-546`). Functionally, the DRM loop is also a non-working stub: `udev_backend` (line 233) and `libinput_backend` (line 237) callbacks are empty no-ops (dropping all keyboard/pointer input), `_renderer` (line 200) is never used (no connector/CRTC scan, `select_best_drm_mode` never called, no frame rendering or page-flips), `poll_ipc()` / `space.refresh()` / `popups.cleanup()` are never called, and `runtime.pacer.mark_commit_scheduled()` (line 280) latches `pending_vblank = true` forever because no actual DRM flip is submitted.

2. **`components/tycho-compositor/src/state.rs:189-229` and `components/tycho-compositor/src/shell.rs:177-179`** — `new defect`
   - **Trigger:** Any real Wayland client creating an `xdg_toplevel`, setting `app_id` / `title`, and performing its initial empty `wl_surface.commit`.
   - **Effect:** `XdgShellHandler::new_toplevel` calls `map_toplevel` immediately on `xdg_surface.get_toplevel` before the client can send `set_app_id`, `set_title`, or its initial commit. `app_id` is always read as `""` and `title` as `None`, so `StartupRule` matching never fires for real Wayland clients, `GetState` / `FocusChanged` always report an empty `app_id`, no later `set_app_id` sync updates `WorkspaceSet`, and `send_configure()` is emitted before the client's initial commit.

3. **`components/tycho-compositor/src/state.rs:471-491` and `components/tycho-compositor/src/layout_bridge.rs:308-338`** — `new defect`
   - **Trigger:** Resizing the output (e.g., resizing the `winit` host window via `WinitEvent::Resized` -> `state.resize_output`).
   - **Effect:** `resize_output` updates `self.output` and calls `sync_usable_area`, which updates `usable_width`/`usable_height` in `WorkspaceSet` but never updates `output_width`, `output_height`, or workspace `AspectProfile`. After any resize, `full_output_rect()` (fullscreen window sizing), `GetState` / `GetOutputs` IPC dimensions, `arrange_layers_and_resnap` fallback dimensions (`state.rs:303`), and `winit` `PointerMotionAbsolute` coordinate scaling (`main.rs:321-323`) remain permanently stale at the initial boot resolution.

4. **`components/tycho-compositor/src/state.rs:223-229,342-396,496-527` and `components/tycho-compositor/src/ipc.rs:430-510`** — `new defect`
   - **Trigger:** Mapping windows across multiple workspaces (overflow or startup rules) or switching workspaces / mutating layout via IPC.
   - **Effect:** `map_toplevel` maps every window into the single global `self.space` regardless of workspace, and `SwitchWorkspace` never unmaps inactive-workspace windows or remaps active-workspace windows, so all workspaces' windows render stacked together. In `poll_ipc` (`state.rs:514-526`), `refresh_keyboard_focus()` only runs when a window's `PixelRect` changes; IPC `SwitchWorkspace` changes active workspace and focused window without changing rects, leaving keyboard focus stuck on the old workspace and omitting `IpcEvent::FocusChanged`. Additionally, IPC layout mutations (`ResizeActive`, `MoveActive`, `EdgeJumpActive`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset`) never emit `IpcEvent::WorkspaceChanged` (unlike `state.rs:385-389`).

5. **`components/tycho-compositor/src/main.rs:284-318` and `components/tycho-compositor/src/input.rs:125-138`** — `new defect`
   - **Trigger:** Pressing `Meta + W/A/S/D` to begin an edge-resize chord in `run_winit`.
   - **Effect:** `InputRouter::handle_key` records the held edge key and returns `InputOutcome { action: None, .. }`, which `main.rs:308-311` converts to `FilterResult::Forward`. Every edge-resize chord leaks the `W`/`A`/`S`/`D` keypress to the focused Wayland client (e.g., triggering `Super+W` close-tab/window shortcuts in clients).

6. **`components/tycho-compositor/src/main.rs:173-175,223-272,320-332`** — `new defect`
   - **Trigger:** Running `tycho-compositor --backend winit` with pointer input, layer surfaces, or `--width`/`--height` flags.
   - **Effect:** (a) `WinitEvent::Redraw` unconditionally calls `backend.window().request_redraw()` (line 271), causing an unthrottled continuous redraw loop when idle, and only renders `[&state.space]` (line 238), never rendering `zwlr_layer_shell_v1` surfaces. (b) `PointerMotionAbsolute` and `PointerButton` only update `InputRouter` fields and never forward events to `state.seat.get_pointer()`, never focus clicked windows, and never call `drag_floating_window`. (c) CLI `--width`/`--height` flags are ignored by `run_winit` unless `window_size()` is negative.

7. **`components/tycho-compositor/src/state.rs:211-219,259-273,314-337` and `components/tycho-compositor/src/shell.rs:206-224`** — `new defect`
   - **Trigger:** Entering/exiting fullscreen or changing window focus.
   - **Effect:** `apply_window_rect` only updates `state.size` and never sets or clears `xdg_toplevel::State::Fullscreen`, so clients never receive fullscreen state confirmation. Similarly, `map_toplevel` sets `xdg_toplevel::State::Activated` on every new window, and neither `map_toplevel` nor `refresh_keyboard_focus` clears `Activated` on unfocused windows or sets it on newly focused windows.

8. **`components/tycho-tiler/src/sticky.rs:309-338`** — `new defect`
   - **Trigger:** Three floating windows bonded in the same `GroupId` forming a T-junction along a shared seam — e.g. `W1 (0,0,500,500)`, `W2 (500,0,500,250)`, `W3 (500,250,500,250)` — then calling `resize_floating_seam(&windows, W2, Edge::Left, +100, ...)`.
   - **Effect:** `resize_floating_seam` only inspects direct opposing-seam neighbors of `id` (1-hop `shares_opposing_seam`), so `W2` moves to `(600,0,400,250)` and `W1` grows to `(0,0,600,500)`, while `W3` stays at `(500,250,500,250)`. `W1` now overlaps `W3` by 100×250 px (and with `delta_px = -100`, opens a 100 px gap between `W1` and `W3`), breaking the coupled-seam zero-gap/zero-overlap invariant.

9. **`components/tycho-compositor/src/layout_bridge.rs:258-264` and `components/tycho-tiler/src/profile.rs:26-46`** — `new defect`
   - **Trigger:** Configuring two `StartupRule`s for the same `app_id` with different `title_substring` filters (e.g., `"Main"` and `"Logs"`), or mapping an untitled window of `app_id` before a title-filtered window of the same `app_id`.
   - **Effect:** `WorkspaceSet::map_window` increments `nth_window_of_app` globally per `app_id`, while `resolve_startup` filters rules by both `app_id` and `title_substring` before applying `.nth(nth_window_of_app)`. When the second window (`"Logs"`) maps with `nth = 1`, the filtered rule list has length 1, so `.nth(1)` returns `None` and the rule never matches.

10. **`components/tycho-compositor/src/layout_bridge.rs:489-585`** — `new defect`
    - **Trigger:** Invoking `resize_active`, `move_active`, or `edge_jump_active` while the focused window is `WindowMode::Fullscreen { restore: SavedMode::Tiled }`; or invoking `apply_zone_preset` on a `Standard16x9` (6-column) output with `>= 2` tiled windows or with a fullscreen overflow window.
    - **Effect:** Because fullscreen tiled windows remain in `ws.layout`, resize/move/edge-jump silently mutates and displaces background tiles behind the fullscreen window. `apply_zone_preset` uses 12-column `ZonePreset::rects()` unconditionally (returning `InvalidRect` on 6-column `16:9` outputs with `>= 2` windows) and overwrites overflow tiles' `WindowMode` to `Floating` even if fullscreen.

11. **`components/tycho-compositor/src/ipc.rs:217-246,304-307,552-558`** — `new defect`
    - **Trigger:** (a) An IPC client sends a leading `\n` followed by a large payload without a second newline, or an exact 65536-byte line followed by `\n`; (b) a subscriber or client experiences transient socket buffer backpressure (`WouldBlock`).
    - **Effect:** (a) Because `client.buf[..MAX_IPC_LINE_BYTES].contains(&b'\n')` is `true` whenever a leading `\n` is present, the non-blocking read loop continues allocating into `client.buf` without bound until `WouldBlock` or OOM; conversely, a valid 65536-byte line plus `\n` at index 65536 is falsely rejected as `frame_too_large`. (b) `write_json_line` calls `write_all` on non-blocking `UnixStream`s without handling `WouldBlock` / partial writes, dropping subscribers or truncating JSON frames under backpressure.

12. **`components/tycho-tiler/src/slippery.rs:525-532`** — `new defect`
    - **Trigger:** A growing tile causes a victim tile `B` to slide perpendicularly (`MoveCause::Slid`) into a neighbor `C` that has free space in the original growth direction `push_dir`.
    - **Effect:** `displace_overlaps` recurses with the original `push_dir` rather than `B`'s slide direction, so `C`'s first candidate is Push along original `push_dir` rather than Push along `B`'s slide vector (e.g., stacking `C` vertically above `B` when `B` slid horizontally into `C`).

13. **`components/tycho-compositor/src/shell.rs:420-559` and `components/tycho-compositor/src/state.rs:673-907`** — `test defect`
    - **Trigger:** Running `cargo test --workspace` in `components/tycho-compositor`.
    - **Effect:** `layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles` never creates a `zwlr_layer_surface_v1` client or tests `WlrLayerShellHandler` (`new_layer_surface` / `layer_destroyed` / exclusive-zone arrangement); it calls `state.sync_usable_area(0, 32, 5120, 1408)` directly on a state with zero mapped layers. `live_keybind_and_ipc_resize_commit_instant_snap` calls `workspaces.map_window` and `input_router.handle_key` directly, bypassing `map_toplevel`, `Space`, `tile_to_window`, and the `seat` keyboard filter path — allowing Findings 2, 4, 5, and 7 to pass undetected.

14. **`README.md:27`** — `old bug`
    - **Trigger:** Reading verification instructions in `README.md`.
    - **Effect:** Contains a hardcoded internal filesystem path (`/srv/devshare/Project-Tycho`) that was already present at `<base>`, whereas `AGENTS.md` was updated to use `.`.

### What was not checked
- `cargo check --features drm-kms` could not be executed in the sandbox because `input 0.9.1` is not in the local Cargo cache and outbound network access is blocked (the compile errors in Finding 1 were verified directly from `drm_backend.rs` and `state.rs` signatures).
- Live interactive GUI (`--backend winit`) and TTY (`--backend drm`) execution, Wayland client visual rendering, and RAM/VRAM runtime profiling were not run.
- `STEPPED_IMPLEMENTATION_PLAN.md`, `.tracker/`, `.phased/`, `.orrery/`, and planning docs were not read prior to sealing.

### Checks run (default features & `--no-default-features`)
- `components/tycho-tiler`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` — all passed (22 tests); `Cargo.lock` contains zero Wayland/Smithay/Cosmic/GTK/winit/X11 dependencies.
- `components/tycho-compositor`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` — all passed (14 tests); `cargo check --all-targets --no-default-features` passed.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Contract & Validator Audit (`STEP 1A`–`1F`, `[USER] 1G`)
- **Deferrals & Amendments:** None in Phase 1 (`.phased/deferred/` contains only Phase 0 `0B`/`0C`/`0D`; no `.phased/amendments/`). All 6 automated steps (`STEP 1A`–`1F`) committed and closed `TASK-0038`–`TASK-0043`. `rktb --path . audit --strict` exits `0`.
- **Unmet `Contract & Behavior` items (deviations the validator let through):**
  1. **`STEP 1E` §4 & `STEP 1F` §2 (`drm_backend.rs`):** `#[cfg(feature = "drm-kms")] run_drm_compositor` does not compile (type mismatch on `Option<PathBuf>`, nonexistent `bootstrap.display`), leaves `udev_backend` and `libinput_backend` callbacks as empty no-ops, discards `_renderer` without connector/CRTC scan or `select_best_drm_mode` or frame commits, and omits `poll_ipc()`. `STEP 1F` `ALLOWED_FILES` also omitted `drm_backend.rs`, so Neon filed `BUG-0007` for the compile errors and missing `poll_ipc()` (leaving the stubbed DRM/libinput runtime untracked). This directly blocks `[USER] 1G` (`cargo clippy/test --all-features`).
  2. **`STEP 1F` §2 (`state.rs`, `ipc.rs`):** Contract required `apply_action` to be shared by both `winit`/`drm` input handlers and `IpcServer` command dispatch, with geometry-changing actions updating `Space<Window>` + `ToplevelSurface` and broadcasting `WorkspaceChanged` / `FocusChanged`. `poll_ipc` bypasses `apply_action`, skips `refresh_keyboard_focus` and `FocusChanged` on `SwitchWorkspace`, omits `WorkspaceChanged` on IPC layout mutations, and never isolates per-workspace windows in `Space<Window>`.
  3. **`STEP 1F` §2 & `STEP 1D` §3 (`main.rs`):** `run_winit` never forwards pointer events to `seat.get_pointer()` or calls `drag_floating_window` / `resize_floating_window_seam`, never renders `zwlr_layer_shell_v1` surfaces, busy-spins `request_redraw()`, and ignores CLI `--width`/`--height` (used by `[USER] 1G`'s smoke-run command).
  4. **`STEP 1F` Tests (`shell.rs`, `state.rs`):** Validator checked test function names via `grep`, letting `layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles` bypass `WlrLayerShellHandler` (calling `sync_usable_area` directly) and `live_keybind_and_ipc_resize_commit_instant_snap` bypass `map_toplevel` and the `seat` keyboard filter.
- **Unrequested changes:** None outside `ALLOWED_FILES`.

### Origin Assignment (Independent Findings)
| Finding | Class | Origin | Duplicate Check (`neb`) |
|---|---|---|---|
| **F1a** (`drm_backend.rs` compile errors & missing `poll_ipc()`) | `new defect` / `contract gap` | `coder` (`STEP 1E`) + `plan` (`STEP 1F` `ALLOWED_FILES`) | **Already filed as `BUG-0007`** (`pending`, `high`, `tycho-compositor`) |
| **F1b** (`drm_backend.rs` stubbed `libinput`/`udev`, discarded `_renderer`, unsubmitted flips) | `new defect` / `contract gap` | `coder` | None |
| **F2** (`new_toplevel` maps before `set_app_id`/`set_title`/initial commit) | `new defect` | `plan` (`STEP 1D` contract prescribed mapping in `new_toplevel`) | None |
| **F3** (`resize_output` leaves `WorkspaceSet` output dimensions stale) | `new defect` | `coder` | None |
| **F4** (Multi-workspace `Space` overlap & IPC focus/event desync) | `new defect` / `contract gap` | `coder` | None |
| **F5** (`Meta + W/A/S/D` chord prefix leaks `FilterResult::Forward` to client) | `new defect` | `coder` | None |
| **F6** (`run_winit` busy-spin redraw, missing layer render, unforwarded pointer, ignored `--width`/`--height`) | `new defect` / `contract gap` | `coder` | None |
| **F7** (`xdg_toplevel::State::Fullscreen` and `State::Activated` not synced) | `new defect` | `coder` | None |
| **F8** (`resize_floating_seam` T-junction overlap/gap on 3+ bonded windows) | `new defect` | `coder` | None |
| **F9** (`resolve_startup`/`map_window` `nth_window_of_app` breaks multi-title rules for same `app_id`) | `new defect` | `plan` (`STEP 1B`/`1C` contract spec) | None |
| **F10** (Fullscreen tile mutated by resize/move; `apply_zone_preset` fails on `16:9` / clobbers fullscreen) | `new defect` | `coder` / `plan` (`ZonePreset` `12×6`-only) | None |
| **F11** (`IpcServer` leading-`\n` unbounded read allocation, 65536-byte off-by-one, non-blocking `write_all`) | `new defect` | `coder` | None |
| **F12** (`displace_overlaps` recurses with original `push_dir` after perpendicular slide) | `new defect` | `coder` | None |
| **F13** (`shell.rs`/`state.rs` tests bypass `WlrLayerShellHandler`, `map_toplevel`, and `seat` filter) | `test defect` | `coder` | None |
| **F14** (`README.md:27` hardcoded local path `/srv/devshare/Project-Tycho`) | `old bug` | `pre-existing` | None |

### `Advances:` Items Proposed Status
- **`FEAT-0027`** (`tycho-tiler` Slippery Tiles core): **Propose close** — all adaptive lattices, pixel seam rounding, `place`/`resize`/`move_tile`/`edge_jump`, and T1–T12 implemented and passing; F12 is a narrow recursive-slide edge case tracked independently.
- **`FEAT-0028`** (`tycho-tiler` Sticky Tiles, `EdgeBond`, startup profile, proptest): **Propose close** — implemented and passing; F8 and F9 tracked independently.
- **`TASK-0009`** (`Implement Tycho Tiler (tycho-tiler) component`): **Keep open** until F8 (coupled T-junction seam) is fixed (or close alongside `FEAT-0027`/`FEAT-0028` if F8 is deferred to backlog).
- **`FEAT-0023`** (`tycho-compositor` Phase 1 core): **Keep open** — blocked by `BUG-0007` (F1a), F2–F7, F11, F13, and pending `[USER] 1G` verification.

## Finding Triage Cards

### F1a — `drm-kms` compile errors & missing `poll_ipc()` *(Duplicate of `BUG-0007`)*
- **Class:** `new defect` / `contract gap`
- **Origin:** `coder` (`STEP 1E`) + `plan` (`STEP 1F` `ALLOWED_FILES`)
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:210,271-278`
- **Impact:** Concrete build blocker — `--features drm-kms` / `--all-features` fails to compile (`[USER] 1G` cannot pass).
- **Fix sketch:** Unwrap/default `config.ipc_socket_path`, flush via `bootstrap.state.display_handle.flush_clients()`, and call `bootstrap.state.poll_ipc()`, `space.refresh()`, and `popups.cleanup()`. Blast radius: `drm_backend.rs`.
- **Recommended disposition:** **`[next-phase]`** *(already filed as `BUG-0007` — do not create duplicate)*.

### F1b — `run_drm_compositor` stubs out `libinput`, `udev`, connector/CRTC rendering, and DRM flips
- **Class:** `new defect` / `contract gap`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:200,233,237,263-282`
- **Impact:** Concrete runtime breakage on TTY (`--backend drm`): all keyboard/pointer input is dropped, no output mode is set or rendered, and `FramePacer` latches `pending_vblank = true` permanently.
- **Fix sketch:** Route `libinput_backend` events through `InputRouter`/`TychoCompositorState`, scan connected DRM outputs via `select_best_drm_mode`, create DRM/GBM surfaces and render `Space` + layer surfaces with `GlowRenderer`, and schedule `FramePacer` only on actual page-flip submission. Blast radius: `drm_backend.rs`, `main.rs`.
- **Recommended disposition:** **`[next-phase]`** (`high` bug in `tycho-compositor`; see Decision Brief if operator prefers deferring full TTY KMS bring-up to Phase 2 while fixing compile-only `BUG-0007` in Phase 1).

### F2 — `XdgShellHandler::new_toplevel` maps window before `set_app_id`, `set_title`, and initial `wl_surface.commit`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:189-229`, `components/tycho-compositor/src/shell.rs:177-179`
- **Impact:** Concrete runtime breakage for every real Wayland client: `app_id` is always `""` and `title` is `None` at map time, breaking all `StartupRule` matches, `GetState`/`FocusChanged` `app_id` reporting, and xdg-shell initial-commit ordering.
- **Fix sketch:** Track newly created toplevels as pending until their initial `CompositorHandler::commit`, then read `app_id`/`title`, call `workspaces.map_window`, apply configure + `Space` placement, and add a helper to refresh `app_id` on subsequent commits. Blast radius: `state.rs`, `shell.rs`, `layout_bridge.rs`.
- **Recommended disposition:** **`[next-phase]`** (`high` bug in `tycho-compositor`).

### F3 — `TychoCompositorState::resize_output` leaves `WorkspaceSet` output dimensions stale
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:471-491`, `components/tycho-compositor/src/layout_bridge.rs:308-338`
- **Impact:** Concrete runtime breakage after any `winit` resize or output mode change: fullscreen windows size to the old resolution, `GetState`/`GetOutputs` report stale dimensions, and `winit` pointer coordinates scale against the old output size.
- **Fix sketch:** Add `WorkspaceSet::set_output_dimensions(width, height)` (updating `output_width`, `output_height`, and recalculating fullscreen/usable rects) and invoke it in `TychoCompositorState::resize_output` before `arrange_layers_and_resnap`. Blast radius: `layout_bridge.rs`, `state.rs`.
- **Recommended disposition:** **`[next-phase]`** (`high` bug in `tycho-compositor`).

### F4 — Multi-workspace `Space` isolation broken & IPC `SwitchWorkspace`/mutations desync focus and events
- **Class:** `new defect` / `contract gap`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:223-229,342-396,496-527`, `components/tycho-compositor/src/ipc.rs:430-510`
- **Impact:** Concrete runtime breakage: windows from all workspaces render stacked on top of each other simultaneously; IPC `SwitchWorkspace` leaves keyboard focus stuck on the inactive workspace without `FocusChanged`; IPC layout mutations omit `WorkspaceChanged`.
- **Fix sketch:** Add `sync_active_workspace_space()` mapping only windows on `active_workspace` into `Space<Window>` (unmapping others) on map/switch/IPC poll; track `prev_workspace`/`prev_focused` in `poll_ipc` (or route IPC actions through `apply_action`) so focus and `WorkspaceChanged`/`FocusChanged` stay consistent. Blast radius: `state.rs`, `ipc.rs`.
- **Recommended disposition:** **`[next-phase]`** (`high` bug in `tycho-compositor`).

### F5 — `Meta + W/A/S/D` chord prefix leaks `FilterResult::Forward` to focused Wayland client
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/main.rs:284-318`, `components/tycho-compositor/src/input.rs:125-138`
- **Impact:** Concrete runtime breakage: every `Meta + W/A/S/D + Arrow` tile resize sends `Super+W/A/S/D` to the focused application (e.g., closing browser/editor tabs on `Super+W`).
- **Fix sketch:** Add `consumed: bool` to `InputOutcome` (set `true` when `Meta` is held and an edge key is pressed/released or a compositor action triggers) and return `FilterResult::Intercept(outcome.action)` whenever `outcome.consumed` is `true`. Blast radius: `input.rs`, `main.rs`, `state.rs`.
- **Recommended disposition:** **`[next-phase]`** (`high` bug in `tycho-compositor`).

### F6 — `run_winit` busy-spins `request_redraw()`, skips layer-shell rendering, drops pointer forwarding, and ignores `--width`/`--height`
- **Class:** `new defect` / `contract gap`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/main.rs:173-175,223-272,320-332`
- **Impact:** Concrete runtime impact during `[USER] 1G` nested `winit` run: idle CPU/GPU spin, invisible `zwlr_layer_shell_v1` surfaces, broken mouse clicks/focus/Sticky drag, and ignored `--width 1920 --height 1080` CLI flags.
- **Fix sketch:** Pass requested inner size to `winit::init_from_attributes`, forward `PointerMotionAbsolute`/`PointerButton` to `seat.get_pointer()` (focusing clicked windows and invoking `drag_floating_window`), compose layer-shell elements in `render_output`, and request redraw only on damage/input/client commit or VBlank timer. Blast radius: `main.rs`, `state.rs`.
- **Recommended disposition:** **`[next-phase]`** (`medium` bug in `tycho-compositor`).

### F7 — `xdg_toplevel::State::Fullscreen` and `State::Activated` are never synchronized on state/focus changes
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:211-219,259-273,314-337`, `components/tycho-compositor/src/shell.rs:206-224`
- **Impact:** Concrete runtime protocol defect: fullscreen clients never receive `State::Fullscreen` (keeping chrome/borders), and all mapped windows remain `State::Activated` simultaneously.
- **Fix sketch:** Sync `xdg_toplevel::State::Fullscreen` in `apply_window_rect` from `workspaces.window_mode(tile_id)`, and update `xdg_toplevel::State::Activated` across old/new focused windows inside `refresh_keyboard_focus`. Blast radius: `state.rs`.
- **Recommended disposition:** **`[next-phase]`** (`medium` bug in `tycho-compositor`).

### F8 — `resize_floating_seam` breaks zero-overlap/zero-gap invariant on 3+ bonded T-junction windows
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-tiler` — `components/tycho-tiler/src/sticky.rs:309-338`
- **Impact:** Concrete runtime geometry violation (overlap or gap) when resizing a split-side window's seam in a 3+ window bonded `GroupId` T-junction.
- **Fix sketch:** Compute the transitive connected component of same-`GroupId` windows touching the target seam line (both opposing and same-side collinear edges) and apply `delta_px` atomically to every edge in that component. Blast radius: `components/tycho-tiler/src/sticky.rs`.
- **Recommended disposition:** **`[next-phase]`** (`medium` bug in `tycho-tiler`).

### F11 — `IpcServer` leading-`\n` unbounded read allocation, 65536-byte off-by-one, and non-blocking `write_all` drops
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/ipc.rs:217-246,304-307,552-558`
- **Impact:** Concrete runtime robustness bug: pipelined `\n` + payload bypasses `MAX_IPC_LINE_BYTES` memory bound; valid exact 65536-byte lines are falsely rejected; transient `WouldBlock` on non-blocking sockets drops subscribers or truncates JSON frames.
- **Fix sketch:** Cap `client.buf` length (or drain complete lines per read chunk and check `..=MAX_IPC_LINE_BYTES`) and queue per-client/subscriber write buffers flushed across polls instead of failing immediately on `WouldBlock`. Blast radius: `components/tycho-compositor/src/ipc.rs`.
- **Recommended disposition:** **`[next-phase]`** (`medium` bug in `tycho-compositor`).

### F13 — `shell.rs` and `state.rs` tests bypass `WlrLayerShellHandler`, `map_toplevel`, and `seat` keyboard filter
- **Class:** `test defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/shell.rs:420-559`, `components/tycho-compositor/src/state.rs:673-907`
- **Impact:** Test coverage gap that let F2, F4, F5, and F7 pass CI undetected.
- **Fix sketch:** Add real `wayland-client` protocol round-trip tests creating an `xdg_toplevel` (`set_app_id`/`set_title`/initial commit) and `zwlr_layer_surface_v1` (anchor + `exclusive_zone`), plus a test exercising keyboard chord interception (`consumed == true`) and workspace `Space` isolation. Blast radius: `shell.rs`, `state.rs`, `input.rs`.
- **Recommended disposition:** **`[next-phase]`** (`medium` task in `tycho-compositor`).

### F9 — `resolve_startup` / `map_window` `nth_window_of_app` breaks multi-title rules for the same `app_id`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-tiler` + `tycho-compositor` — `components/tycho-tiler/src/profile.rs:26-46`, `components/tycho-compositor/src/layout_bridge.rs:258-264`
- **Impact:** Concrete runtime impact once startup profiles use 2+ `title_substring` rules for the same `app_id` (or an untitled window opens first): subsequent titled rules never match.
- **Fix sketch:** Track consumed rule indices (or count `nth` per matching rule/bucket rather than globally per `app_id` across disjoint `title_substring` filters). Blast radius: `profile.rs`, `layout_bridge.rs`.
- **Recommended disposition:** **`[backlog]`** (`medium` bug in `tycho-tiler` — startup launcher is Phase 3 `session-entry`, though can be pulled into `next-phase` if desired).

### F10 — Fullscreen tile mutated by resize/move; `apply_zone_preset` fails on `16:9` and clobbers fullscreen
- **Class:** `new defect`
- **Origin:** `coder` / `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/layout_bridge.rs:489-585`
- **Impact:** Concrete runtime edge case: resizing/moving a fullscreen tiled window shuffles hidden background tiles; `apply_zone_preset` returns `InvalidRect` on 6-column `16:9` outputs (`>= 2` windows) and clears fullscreen on overflow tiles.
- **Fix sketch:** Guard `resize_active`/`move_active`/`edge_jump_active` against `WindowMode::Fullscreen`; scale or guard `ZonePreset` on `Standard16x9` and preserve fullscreen state on overflow. Blast radius: `layout_bridge.rs`, optionally `grid.rs`.
- **Recommended disposition:** **`[backlog]`** (`medium` bug in `tycho-compositor`).

### F12 — `Layout::displace_overlaps` recurses with original `push_dir` after perpendicular slide
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-tiler` — `components/tycho-tiler/src/slippery.rs:525-532`
- **Impact:** Concrete edge-case layout quirk when a blocked tile slides sideways into a shorter neighbor with room in the original resize direction (neighbor is pushed along original `push_dir` instead of the slide direction). All safety invariants and T1–T12 still hold.
- **Fix sketch:** Pass the candidate's actual displacement direction (`slide_dir`) into the recursive `displace_overlaps(victim_idx, ...)` call while keeping `push_dir` for remaining victims of `source_idx`. Blast radius: `components/tycho-tiler/src/slippery.rs`.
- **Recommended disposition:** **`[backlog]`** (`low` bug in `tycho-tiler`).

### F14 — `README.md:27` contains pre-existing hardcoded local path `/srv/devshare/Project-Tycho`
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `desktop` — `README.md:27`
- **Impact:** Documentation hygiene / local internal path leak (also present in `STEPPED_IMPLEMENTATION_PLAN.md:950,957` manual `[USER] 1G` commands).
- **Fix sketch:** Replace `/srv/devshare/Project-Tycho` in `README.md:27` with `.`. Blast radius: `README.md`.
- **Recommended disposition:** **`[backlog]`** (`low` task in `desktop`).

## Handoff

- **Verdict:** Changes required — run one Phase 1 fix sub-phase before `[USER] 1G` (`--all-features` + nested `winit` smoke test) and Phase 2.
- **Closed `Advances:`:** `FEAT-0027`, `FEAT-0028`. Kept open: `TASK-0009` (until `BUG-0015` fixed), `FEAT-0023` (until Phase 1 fix + `[USER] 1G`).
- **Deferred steps to re-split:** None.
- **`next-phase` (`pre_production`, `pending`) — High priority:**
  - `BUG-0007` (pre-existing, `tycho-compositor`): Fix `--features drm-kms` compile errors (`ipc_socket_path`, `bootstrap.display`) & missing `poll_ipc()`.
  - `BUG-0008` (`tycho-compositor`): Wire DRM/KMS connector/CRTC rendering, `libinput` routing, and VBlank page-flips (`Carbon` candidate).
  - `BUG-0009` (`tycho-compositor`): Defer `xdg_toplevel` mapping & initial configure until initial `wl_surface.commit` (`app_id`/`title`).
  - `BUG-0010` (`tycho-compositor`): Sync `WorkspaceSet` output dimensions on `resize_output`.
  - `BUG-0011` (`tycho-compositor`): Isolate active workspace windows in `Space` and sync focus/events on IPC workspace/layout mutations.
  - `BUG-0012` (`tycho-compositor`): Intercept `Meta + W/A/S/D` chord prefix keys instead of forwarding to focused clients.
- **`next-phase` (`pre_production`, `pending`) — Medium priority:**
  - `BUG-0013` (`tycho-compositor`): Fix `winit` idle redraw spin, layer-shell rendering, pointer seat/drag forwarding, and `--width`/`--height`.
  - `BUG-0014` (`tycho-compositor`): Sync `xdg_toplevel::State::Fullscreen` and `State::Activated`.
  - `BUG-0015` (`tycho-tiler`): Close transitive collinear seam component in `resize_floating_seam` (3+ window T-junction).
  - `BUG-0016` (`tycho-compositor`): Enforce IPC read buffer cap, fix 65536-byte off-by-one, and buffer non-blocking IPC writes.
  - `TASK-0044` (`tycho-compositor`): Add real `wayland-client` round-trip tests for `xdg_toplevel`, `zwlr_layer_shell_v1`, workspace isolation, and chord interception.
- **`backlog` (`pending`):** `BUG-0017` (multi-title `StartupRule` `nth` mismatch), `BUG-0018` (fullscreen guard on tiled ops + `16:9` `apply_zone_preset`), `BUG-0019` (`displace_overlaps` recursive slide direction), `TASK-0045` (`README.md:27` hardcoded path).
- **Operator gate after fix sub-phase:** Run `[USER] 1G` (`apt install libinput-dev libseat-dev libdisplay-info-dev`, `cargo clippy/test --all-features`, nested `winit` smoke run).
