# Phase 2 review

Range reviewed: `f389f3a73cd649d41715bc68066f8e0a3f416a32..0c324f0e20cb15a11b255897ad6b89cd5214e0bc` (all code changes since end of Phase 1-2 review, covering `components/tycho-compositor/Cargo.toml`, `Cargo.lock`, `src/capture.rs`, `src/drm_backend.rs`, `src/input.rs`, `src/lib.rs`, `src/main.rs`, `src/shell.rs`, `src/state.rs`, and `src/virtual_input.rs`).

## Independent pass

### Verification run (blind)
- `cargo fmt --all -- --check` in `components/tycho-compositor/`: pass.
- `cargo clippy --workspace --all-targets -- -D warnings` and `--all-features`: pass (zero warnings).
- `XDG_RUNTIME_DIR=/tmp cargo test --workspace` and `--all-features`: 28/28 passed. (Note: running without a writable `XDG_RUNTIME_DIR` fails `state::tests::seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags` because `check_init_headless_bootstrap_succeeds` mutates global `XDG_RUNTIME_DIR` in parallel.)
- Sensitive-data scan across all changed code files: clean (no real hosts, IPs, emails, tokens, or internal paths).

### Findings

1. **`components/tycho-compositor/src/state.rs:582,593-631,807-826` & `components/tycho-compositor/src/shell.rs:93-111` — `KeyboardInteractivity::OnDemand` layer focus is clobbered on the next layer commit**
   - **Class:** `new defect`
   - **Trigger:** Pointer click (`handle_pointer_button`) or touch-down (`handle_touch_down`) focuses a layer surface with `KeyboardInteractivity::OnDemand` via `focus_on_demand_layer_surface`, and then that layer surface (or any other layer surface) sends `wl_surface.commit` (e.g., to render a focus ring, text cursor, or typed character).
   - **Effect:** `CompositorHandler::commit` (`shell.rs:110`) calls `arrange_layers_and_resnap`, which unconditionally calls `refresh_keyboard_focus()` (`state.rs:582`). Because `refresh_keyboard_focus()` only checks `exclusive_layer_surface()` (`KeyboardInteractivity::Exclusive`) and has no tracking for an active `OnDemand` focused layer surface, it immediately revokes keyboard focus from the `OnDemand` layer surface and re-activates/re-focuses the active workspace's `xdg_toplevel`.

2. **`components/tycho-compositor/src/virtual_input.rs:163-171,192-211` & `components/tycho-compositor/src/state.rs:740-752` — `zwp_virtual_keyboard_v1` discards client keymap fd and drops depressed/latched/group modifiers**
   - **Class:** `new defect`
   - **Trigger:** A virtual keyboard client (e.g., `wtype`, OSK, or IME) uploads a custom XKB keymap via `keymap(XkbV1, fd, size)` or sends `modifiers(mods_depressed, mods_latched, mods_locked, group)` followed by `key(...)`.
   - **Effect:** `Request::Keymap` discards `fd` (`fd: _fd`) and never installs or evaluates the uploaded keymap, so tools that synthesize keymaps for Unicode/layout typing emit wrong keysyms from the default seat keymap. `Request::Modifiers` discards `mods_depressed`, `mods_latched`, and `group`, never updates the seat `KeyboardHandle` XKB modifier state (so clients receive no `wl_keyboard.modifiers` update and `InputRouter` never observes virtual Shift/Ctrl/Alt/Logo), and even the `caps_lock`/`num_lock` fields written into `input_router` are overwritten from the unchanged seat keyboard state on the very next `process_seat_key_input`.

3. **`components/tycho-compositor/src/drm_backend.rs:1326-1336`, `components/tycho-compositor/src/main.rs:149-152,292`, `components/tycho-compositor/src/capture.rs:442-444` — `zwlr_screencopy_frame_v1` `copy_with_damage` busy-loops during DRM VBlank/VT pause and fires prematurely on immediate `copy()` or zero-damage redraws**
   - **Class:** `new defect`
   - **Trigger:**
     - (a) On DRM/KMS, a surface commits damage while a page-flip is in flight (`pending_vblank == true`, so `can_commit` is `false` and `take_needs_redraw()` is not called) or while the VT session is paused (`SessionEvent::PauseSession`), and a `copy_with_damage` client (such as `wf-recorder` / `xdg-desktop-portal-wlr`) continuously submits `copy_with_damage` frames.
     - (b) On headless or DRM/KMS, one client submits an immediate `copy()` (which calls `state.request_redraw()` at `capture.rs:443`) while another client has a queued `copy_with_damage`.
     - (c) On `winit`, `WinitEvent::Redraw` runs with zero render damage (e.g., host expose or an immediate `copy()`).
   - **Effect:**
     - (a) Because `needs_redraw` stays `true` until VBlank + `render_and_queue_flip()` clears it, `fulfill_pending_screencopies_glow(..., true)` fires on every epoll wake-up, causing continuous `copy_with_damage` recorders to spin at 100% CPU/GPU rendering duplicate offscreen frames throughout the VBlank window — and even invokes `GlowRenderer` screencopy while DRM is paused on an inactive VT.
     - (b) An immediate `copy()` sets `needs_redraw = true`, causing a spurious KMS page-flip on DRM and prematurely fulfilling unrelated `copy_with_damage` requests on both headless and DRM.
     - (c) `main.rs:292` hardcodes `damaged = true`, prematurely fulfilling `copy_with_damage` even on zero-damage redraws.

4. **`components/tycho-compositor/src/capture.rs:471-515,526-676` — Software screencopy composites subsurfaces in post-order (parent overwrites children), ignores `SubsurfaceCachedState::location`, and omits mapped `xdg_popup`s**
   - **Class:** `new defect`
   - **Trigger:** `fulfill_pending_screencopies_software_impl` captures a toplevel or layer surface with child `wl_subsurface`s (especially positioned with `wl_subsurface.set_position(x, y)` or stacked above the parent) or open `xdg_popup` menus.
   - **Effect:** `composite_surface_tree_software` runs pixel compositing in the 4th closure (post-order) of `with_surface_tree_downward`, painting child subsurfaces first and then overwriting them with the parent surface. The pre-order closure only accumulates `view.offset` and never reads `SubsurfaceCachedState::location`, placing all positioned subsurfaces at `(0, 0)` relative to their parent. `collect_software_surfaces` also omits `state.popups`.

5. **`components/tycho-compositor/src/capture.rs:155-167,267-270,350-361,454,885-952` — Screencopy unconditionally advertises `linux_dmabuf`, skips DMA-BUF pixel-format validation, and ignores `TextureMapping::flipped()` on Glow readback**
   - **Class:** `new defect`
   - **Trigger:**
     - (a) A v3 screencopy client binds in headless/software mode (`state.dmabuf_global.is_none()`), or submits a `Dmabuf` with an unadvertised pixel format (e.g., `NV12`, `Rgb565`) to `copy`, or imports an unsupported `Dmabuf` format/modifier via `zwp_linux_dmabuf_v1`.
     - (b) `fulfill_pending_screencopies_glow_impl` reads back an offscreen `GlesRenderbuffer` via `ExportMem::copy_framebuffer` on a driver/context whose `TextureMapping::flipped()` is `true`.
   - **Effect:**
     - (a) Headless mode advertises `linux_dmabuf` even though `fulfill_pending_screencopies_software_impl` unconditionally fails every DMA-BUF target; `validate_capture_buffer` checks only `size.w`/`size.h` and never validates `dmabuf.format().code` (missing `Error::InvalidBuffer`); and `DmabufHandler::dmabuf_imported` reports `successful` for any non-zero-size DMA-BUF without verifying renderer/format compatibility.
     - (b) `emit_frame_ready` unconditionally sends `ScreencopyFlags::empty()` without inspecting `TextureMapping::flipped()` (or flipping rows), producing upside-down SHM captures whenever GLES readback is Y-inverted.

6. **`components/tycho-compositor/src/state.rs:425-430,673-675,866-871,908-988,1336-1338` — Asymmetric pointer button suppression across multi-button chords and cancelled `floating_drag`**
   - **Class:** `new defect`
   - **Trigger:**
     - (a) User presses `BTN_RIGHT` (forwarded to client), then starts a Meta + `BTN_LEFT` floating drag (`floating_drag = Some(...)`), then releases `BTN_RIGHT` while still holding `BTN_LEFT`.
     - (b) User starts a Meta + `BTN_LEFT` floating drag (`BTN_LEFT` press suppressed), then the drag is cancelled by `SwitchWorkspace` (keybind or IPC), `unmap_toplevel`, or a `drag_floating_window` error, and the user subsequently releases `BTN_LEFT` (or presses a secondary button during drag and releases it after drag end).
   - **Effect:** In (a), `suppress_client_button` starts as `self.floating_drag.is_some()` (`true`), dropping the `BTN_RIGHT` release and leaving the client with a permanently stuck pressed button. In (b), because `floating_drag` is already `None` on release and suppressed button codes are not tracked in a set (unlike `intercepted_keycodes` for keys), an orphan button release event leaks to the client under the pointer.

7. **`components/tycho-compositor/src/state.rs:406-412,516-537,1333-1346` — `sync_active_workspace_space` fails to re-apply z-order for already-mapped windows and `poll_ipc` focus changes do not raise floating windows**
   - **Class:** `new defect`
   - **Trigger:**
     - (a) Workspace 1 already has a `Fullscreen` (or `Floating`) window mapped in `Space`, and a new `Tiled` window is mapped onto Workspace 1 without emitting secondary tile rect commits (so `apply_window_rect` is not called for the existing window).
     - (b) Workspace 1 has two overlapping `Floating` windows and an IPC `FocusWindow` command switches focus between them (`focus_changed && !geometry_changed && !workspace_changed`).
   - **Effect:** In (a), `sync_active_workspace_space` calls `self.space.map_element(window, loc, false)` without calling `self.reapply_active_workspace_z_order()`. Because Smithay's `Space::map_element(..., false)` inserts newly mapped windows at the top while keeping already-mapped windows at their old z-index, the newly mapped `Tiled` window renders on top of the existing `Fullscreen`/`Floating` window. In (b), `poll_ipc` never updates `floating_z_order` or re-applies z-order, leaving the IPC-focused floating window buried beneath the unfocused floating window.

8. **`components/tycho-compositor/src/virtual_input.rs:91-96,309-357` — `zwlr_virtual_pointer_v1::Request::AxisSource` before `Axis` clobbers axis event timestamp to `0`**
   - **Class:** `new defect`
   - **Trigger:** A virtual pointer client sends `axis_source(Wheel)` followed by `axis(time, VerticalScroll, value)` (or `axis_discrete` / `axis_stop`) and `frame()`.
   - **Effect:** `AxisSource` calls `update_axis_frame(0, ...)`, initializing `AxisFrame::new(0)`. Subsequent `Axis`/`AxisDiscrete`/`AxisStop` requests reuse the existing `AxisFrame` in `pending_axis` without updating its timestamp, delivering `wl_pointer.axis` events with `time = 0`.

9. **`components/tycho-compositor/src/capture.rs:1345-1635`, `src/virtual_input.rs:768-1067`, `src/state.rs:3057-3095` — Test blind spots allow broken region offsets, virtual modifiers, `OnDemand` focus, and already-mapped z-order to pass**
   - **Class:** `test defect`
   - **Trigger:** Running the existing unit/protocol test suite with broken region coordinates, broken virtual modifier handling, broken `OnDemand` focus persistence, or broken `sync_active_workspace_space` z-order.
   - **Effect:**
     - `screencopy_viewporter_fractional_scale_and_dmabuf_roundtrip` paints the entire output a single uniform color and only asserts pixel `(0, 0)` on both full and region readbacks, so ignoring `capture_output_region`'s `(x, y)` offset or flipping Y still passes; `copy_with_damage`, `wp_viewporter` crop/scale, and `AlreadyUsed`/`InvalidBuffer` error paths are untested.
     - `virtual_keyboard_pointer_and_touch_route_through_unified_seat` never exercises `vk.modifiers(...)`, custom keymap lookup, `Error::NoKeymap`, or `zwlr_virtual_pointer_v1` axis/frame events.
     - `workspace_sync_preserves_tiled_floating_fullscreen_z_order` switches away to workspace 2 and back (unmapping all elements first), masking the already-mapped z-order bug in `sync_active_workspace_space`, and no test exercises `KeyboardInteractivity::OnDemand` focus across a layer commit.

### What was not checked
- Live TTY/hardware DRM/KMS execution (`libseat`, atomic modeset, VBlank page-flip timing, physical monitor hotplug, VT switch) and live GPU `winit`/`GlowRenderer` rendering and `ExportMem`/`Bind<Dmabuf>` screencopy readback (static code trace and headless/in-process protocol tests only).
- `PointerAxis` handling for physical libinput/winit backends (already absent at base `f389f3a7`).
- Non-`tycho-compositor` components (no code changes in this range).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step & Contract Verification
Range includes standalone Carbon `/boost` `[USER] 1M` (`0b36193`, `drm_backend.rs`) plus Phase 2 steps `STEP 2A`–`STEP 2E` (`ee55e75`..`0c324f0`; `TASK-0051`..`TASK-0055` closed). `[USER] 1G` (interactive nested `winit` smoke verification) remains pending operator execution.

- **`[USER] 1M` (`BUG-0007`, `BUG-0008`, `FEAT-0023`):** All contract items met (`NoConnectedOutput`, `resolve_drm_ipc_socket_path`, `select_drm_mode_index`, connector/CRTC scan, `GbmBufferedSurface`, `libinput`/`udev`/`session`/`drm_notifier`, demand-driven VBlank scanout; `--all-features` clippy and tests pass).
- **`STEP 2A` (`BUG-0020`, `BUG-0023`, `BUG-0024`):**
  - `BUG-0020` (orphan key releases): met.
  - `BUG-0023` (deterministic z-order & redraw on raise): partially met — `apply_window_rect` and empty-space workspace switches preserve `Tiled -> Floating -> Fullscreen`, but `sync_active_workspace_space` fails to re-apply z-order for already-mapped elements (Finding 7).
  - `BUG-0024` (`Meta + BTN_LEFT` drag isolation & cancel): partially met — `BTN_LEFT` gating, drag motion suppression, and workspace-switch cancellation are implemented, but multi-button chords and cancelled drags produce stuck buttons or orphan releases (Finding 6).
- **`STEP 2B` (`BUG-0021`, `BUG-0022`, `BUG-0025`):**
  - `BUG-0021` (pre-commit fullscreen) and `BUG-0022` (HiDPI logical `resize_output`, configure deduplication, initial `winit` scale sync): met.
  - `BUG-0025` (layer-shell render order & `Bottom`/`Background` hit-testing + `OnDemand` focus): render order and hit-testing met, but `KeyboardInteractivity::OnDemand` focus is immediately revoked on the next layer commit by `refresh_keyboard_focus()` (Finding 1).
- **`STEP 2C` (`FEAT-0024` virtual input):** Implemented per plan contract, including the plan's intentional simplifications on `zwp_virtual_keyboard_v1` `Keymap`/`Modifiers` (Finding 2 remains an active functional defect with origin `plan`; Finding 8 is a coder bug in `AxisSource` timestamp handling).
- **`STEP 2D` (`FEAT-0024` scaling/DMA-BUF/screencopy):** Implemented per plan contract, with coder defects in software subsurface compositing (Finding 4) and Glow `TextureMapping::flipped()` handling (Finding 5), plus plan-originated defects in unconditional `linux_dmabuf` advertisement/validation (Finding 5) and `request_redraw()` on immediate `copy()` (Finding 3).
- **`STEP 2E` (`FEAT-0024` backend wiring):**
  - **Unmet `Must still work` (validator escape, already filed as `BUG-0028`):** `STEP 2E` required `--no-default-features` to compile cleanly with zero warnings, but `cargo clippy --workspace --all-targets --no-default-features -- -D warnings` fails with 2 `dead_code` errors in `src/capture.rs:36` (`CLEAR_COLOR_F32`) and `src/capture.rs:130` (`CaptureTarget::Dmabuf::dmabuf`). `STEP 2E`'s `POST_GATE` omitted `--no-default-features`, allowing the step to pass; Neon filed `BUG-0028` (`pending`, `low`) as a side finding since `capture.rs` was outside `STEP 2E`'s `ALLOWED_FILES`.
  - **Plan-originated wiring defect:** `STEP 2E`'s contract explicitly mandated `fulfill_pending_screencopies_glow(..., true)` in `main.rs` and `needs_redraw()` gating in `drm_backend.rs`, producing the DRM VBlank/VT-pause spin-loop and false `copy_with_damage` triggers (Finding 3).

### Deferrals & Amendments
- `.phased/deferred/2A.md`, `2B.md`, `2C.md`: All three resulted from a missing offline Cargo crate (`bytemuck_derive v1.12.1`) in Orrery's sandbox `CARGO_HOME`, resolved by `phase-issue` (`35c17eb`) and subsequently completed and closed (`TASK-0051`–`TASK-0053`). Associated scope-lapse items `TASK-0056` and `TASK-0057` remain `pending` in `.tracker/` and should be closed. No active amendments.

### Rocket Bench Audit
- `.rocket/` was untouched in Phase 2. `rktb --path . audit --strict` exited `0` (`No audit findings.`, zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

### Nebulous Lifecycle Stage Check
- `.tracker/project.toml` is still at `active_phase = "pre_production"` (45 `open` + 11 `pending` items; `STEPPED_IMPLEMENTATION_PLAN.md` also omits a `**Nebulous stage:**` header line).
- **Stage status: Overdue for `pre_production -> production`.** Phase 0 architecture/scaffolding is complete, and Phases 1, 1.1, and 2 have delivered core implementation across `tycho-tiler` and `tycho-compositor` (`production` = Active Implementation). Recommend advancing `pre_production -> production` now (moving open/pending carryover items via `neb move`) so Phase 2B / fix work lands in `production`.

### Origin Mapping (Independent Pass Findings)
- **Finding 1 (`OnDemand` layer focus clobbered):** `coder`
- **Finding 2 (`zwp_virtual_keyboard_v1` keymap fd & depressed/latched/group modifiers):** `plan` (with `coder` interaction on seat XKB overwrite)
- **Finding 3 (`copy_with_damage` DRM VBlank/VT-pause busy-loop & false triggers):** `plan`
- **Finding 4 (software screencopy post-order subsurfaces, missing subsurface location, missing popups):** `coder`
- **Finding 5 (unconditional `linux_dmabuf`, missing DMA-BUF fourcc validation, ignored `TextureMapping::flipped()`):** `plan` + `coder`
- **Finding 6 (asymmetric pointer button suppression during drag/cancel):** `coder`
- **Finding 7 (`sync_active_workspace_space` already-mapped z-order & `poll_ipc` float raise):** `coder`
- **Finding 8 (`AxisSource` before `Axis` clobbers timestamp to `0`):** `coder`
- **Finding 9 (test blind spots):** `plan` + `coder`
- **Contract Gap 1 (`--no-default-features` `dead_code` failure in `capture.rs`):** `coder` + `plan` (`POST_GATE` gap) — already tracked as `BUG-0028` (no duplicate needed).

## Finding Triage Cards

### Card 1 — Finding 3: `copy_with_damage` DRM VBlank/VT-pause spin-loop & false triggers
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/drm_backend.rs:1326-1336`, `src/main.rs:149-152,292`, `src/capture.rs:442-444`
- **Impact:** Runtime (`high`) — `wf-recorder` / `xdg-desktop-portal-wlr` busy-loop at 100% CPU/GPU across every DRM VBlank interval; `GlowRenderer` screencopy runs while VT-paused; immediate `copy()` causes spurious KMS flips and falsely triggers unrelated `copy_with_damage` frames across headless, winit, and DRM.
- **Fix sketch:** Separate `scene_damaged` from immediate screencopy wakeup (do not call `request_redraw()` for `!wait_for_damage` or use a dedicated flag), gate DRM screencopy on `session_active` and actual consumed damage (only fulfilling `copy_with_damage` when damage occurred after submission / on flip), and pass actual `render_damage.as_ref().is_some_and(|d| !d.is_empty())` in `run_winit`. Blast radius: `state.rs`, `capture.rs`, `main.rs`, `drm_backend.rs`.
- **Recommended disposition:** `[next-phase]` — directly blocks Phase 3 `portals-polkit` / `screenshot-capture` and causes severe DRM CPU/GPU spin.

### Card 2 — Finding 1: `KeyboardInteractivity::OnDemand` layer focus clobbered on commit
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:582,593-631,807-826`, `src/shell.rs:93-111`
- **Impact:** Runtime (`high`) — any `OnDemand` layer-shell surface (launcher, bar search, popover) loses keyboard focus on its very first `wl_surface.commit` (e.g., drawing a focus ring or typed character).
- **Fix sketch:** Track `on_demand_layer_focus: Option<WlSurface>` on `TychoCompositorState`; preserve it in `refresh_keyboard_focus()` while still mapped with `KeyboardInteractivity::OnDemand` and no `Exclusive` layer overrides it; clear it when a `Space` window is clicked/touched/focused, workspace switches, or the layer unmaps/changes interactivity to `None`. Blast radius: `state.rs`, `shell.rs`.
- **Recommended disposition:** `[next-phase]` — breaks interactive GTK 4 `wlr-layer-shell` chrome (`bar`, `launcher`, `power-session`).

### Card 3 — Contract Gap 1 (Existing `BUG-0028`): `--no-default-features` clippy build failure
- **Class:** `contract gap`
- **Origin:** `coder` + `plan` (`POST_GATE` omitted `--no-default-features`)
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:36,130`
- **Impact:** Build/CI (`medium`) — `cargo clippy --workspace --all-targets --no-default-features -- -D warnings` exits `101` with 2 `dead_code` errors (`CLEAR_COLOR_F32`, `CaptureTarget::Dmabuf::dmabuf`), violating `STEP 2E`'s `Must still work`.
- **Fix sketch:** Gate `CLEAR_COLOR_F32` and `CaptureTarget::Dmabuf::dmabuf` with `#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]`, and include `--no-default-features` in future `tycho-compositor` `POST_GATE`s. Blast radius: `capture.rs`.
- **Recommended disposition:** `[next-phase]` — **already filed as `BUG-0028`** (keep existing item, no duplicate).

### Card 4 — Finding 2: `zwp_virtual_keyboard_v1` ignores keymap fd and drops depressed/latched/group modifiers
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/virtual_input.rs:163-171,192-211`, `src/state.rs:740-752`
- **Impact:** Runtime (`medium`) — virtual keyboard clients (`wtype`, OSKs, IMEs) sending `modifiers(depressed/latched/group)` or custom XKB keymaps cannot type shifted/modified keys or custom keysyms, and `caps_lock`/`num_lock` writes to `input_router` are overwritten on the next key event.
- **Fix sketch:** Read/validate the `Keymap` fd (and compile per-virtual-keyboard `xkb::Keymap`/`State` or apply via `KeyboardHandle`), and propagate `mods_depressed`/`mods_latched`/`mods_locked`/`group` into the XKB modifier state and `wl_keyboard.modifiers` + `InputRouter`. Blast radius: `virtual_input.rs`, `state.rs`.
- **Recommended disposition:** `[next-phase]` — required for `FEAT-0024` virtual input to work with real Wayland tools.

### Card 5 — Finding 5: Screencopy unconditional `linux_dmabuf`, missing DMA-BUF fourcc check, and ignored `TextureMapping::flipped()`
- **Class:** `new defect`
- **Origin:** `plan` + `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:155-167,267-270,350-361,454,885-952`
- **Impact:** Runtime (`medium`) — headless v3 clients fail if they choose advertised `linux_dmabuf`; invalid DMA-BUF pixel formats bypass `Error::InvalidBuffer`; and Glow SHM readback risks upside-down images if `TextureMapping::flipped()` is `true`.
- **Fix sketch:** Emit `frame.linux_dmabuf(...)` only when `state.dmabuf_global.is_some()`; validate `dmabuf.format().code == Fourcc::Argb8888` in `validate_capture_buffer`; validate imported DMA-BUF formats against advertised formats; inspect `TextureMapping::flipped()` (setting `ScreencopyFlags::YInvert` or flipping rows). Blast radius: `capture.rs`, `state.rs`.
- **Recommended disposition:** `[next-phase]` — bundle into the same `capture.rs` pass as Card 1 & `BUG-0028`.

### Card 6 — Finding 7: `sync_active_workspace_space` omits z-order re-apply for already-mapped windows & `poll_ipc` float raise
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:406-412,516-537,1333-1346`
- **Impact:** Runtime (`medium`) — mapping a new tiled window onto a workspace that already has a fullscreen or floating window stacks the tiled window on top of the fullscreen/floating window; IPC focus changes between floating windows fail to raise the focused window.
- **Fix sketch:** Call `self.reapply_active_workspace_z_order()` at the end of `sync_active_workspace_space()`, and in `poll_ipc` when `focus_changed` update `floating_z_order` (if floating) and call `reapply_active_workspace_z_order()`. Blast radius: `state.rs`.
- **Recommended disposition:** `[next-phase]` — tiny 1-file fix preventing broken fullscreen/floating stacking.

### Card 7 — Finding 6: Asymmetric pointer button suppression during multi-button chords & cancelled `floating_drag`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/state.rs:425-430,673-675,866-871,908-988,1336-1338`
- **Impact:** Runtime (`medium`) — holding `BTN_RIGHT` while starting a `Meta + BTN_LEFT` drag drops the `BTN_RIGHT` release (stuck client button), while cancelling a drag via workspace switch/unmap leaks an orphan `BTN_LEFT` release to clients.
- **Fix sketch:** Track `suppressed_pointer_buttons: HashSet<u32>` on `TychoCompositorState` (mirroring `intercepted_keycodes`): insert on suppressed press, and suppress release iff `suppressed_pointer_buttons.remove(&button_code)` returns `true`. Blast radius: `state.rs`.
- **Recommended disposition:** `[next-phase]` — tiny 1-file fix alongside Card 6.

### Card 8 — Finding 9: Test blind spots in `capture.rs`, `virtual_input.rs`, and `state.rs`
- **Class:** `test defect`
- **Origin:** `plan` + `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:1345-1635`, `src/virtual_input.rs:768-1067`, `src/state.rs:3057-3095`
- **Impact:** `synthetic/test-only` (`medium`) — current tests cannot catch broken `capture_output_region` offsets/Y-flip, broken `copy_with_damage`, broken `vk.modifiers`, revoked `OnDemand` focus, or already-mapped z-order bugs.
- **Fix sketch:** Use a multi-quadrant/non-uniform SHM pattern for region capture assertions; add tests for `copy_with_damage`, `AlreadyUsed`/`InvalidBuffer`, `vk.modifiers`/`Error::NoKeymap`, `OnDemand` commit persistence, already-mapped z-order, and multi-button/cancelled drag suppression. Blast radius: `capture.rs`, `virtual_input.rs`, `state.rs`, `shell.rs`.
- **Recommended disposition:** `[next-phase]` — pair with Cards 1, 2, 4, 5, 6, 7.

### Card 9 — Finding 4: Software screencopy subsurface z-order inversion, missing subsurface location & omitted popups
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/capture.rs:471-515,526-676`
- **Impact:** Runtime — headless/software capture only (`medium`) — in software SHM capture, parent surfaces overwrite child subsurfaces, positioned subsurfaces render at `(0, 0)`, and open `xdg_popup`s are absent (`GlowRenderer` GPU paths in `winit`/`drm-kms` are unaffected).
- **Fix sketch:** Composite in pre-order (or respect `wl_subsurface` above/below stacking), accumulate `SubsurfaceCachedState::location`, and include mapped `state.popups` in `collect_software_surfaces`. Blast radius: `capture.rs`.
- **Recommended disposition:** `[backlog]` — headless software capture only; park in `backlog` (can optionally pull into next phase if already refactoring `capture.rs`).

### Card 10 — Finding 8: `zwlr_virtual_pointer_v1::Request::AxisSource` before `Axis` clobbers timestamp to `0`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `tycho-compositor` — `components/tycho-compositor/src/virtual_input.rs:91-96,309-357`
- **Impact:** Runtime (`low`) — virtual pointer scroll events carry `time = 0` when `axis_source` precedes `axis`/`axis_discrete`/`axis_stop` before `frame`.
- **Fix sketch:** Store `time: Option<u32>` alongside pending axis fields (or update `AxisFrame.time` on `Axis`/`AxisDiscrete`/`AxisStop` when initialized with `0` by `AxisSource`). Blast radius: `virtual_input.rs`.
- **Recommended disposition:** `[backlog]` — low-severity edge case; park in `backlog` (or fold into Card 4 if touching `virtual_input.rs`).

## Handoff

- **Verdict:** Changes required — run a bounded **Phase 2.1** fix sub-phase before Phase 2B (per operator directive: address all Phase 2 review defects now, zero backlogging).
- **Nebulous stage:** Transitioned `pre_production` -> `production` (`active_phase = "production"`; 46 carryover open/pending items moved via `neb move`, `pre_production` 56/56 complete). Add `**Nebulous stage:** \`production\`` to `STEPPED_IMPLEMENTATION_PLAN.md` header in next `phase-plan`.
- **Closed:** `BUG-0007`, `BUG-0008`, `BUG-0020`–`BUG-0025`, `TASK-0056`, `TASK-0057`. (`FEAT-0023` stays open pending `[USER] 1G`; `FEAT-0024` stays open pending Phase 2.1 + Phase 2B.)
- **Active-stage (`production`) items for Phase 2.1 (`tycho-compositor`, all `pending`):**
  - **High:**
    - `BUG-0029` — Fix `copy_with_damage` DRM VBlank/VT-pause spin-loop, immediate `copy()` redraw coupling, and `winit` hardcoded `damaged=true` (`drm_backend.rs`, `main.rs`, `capture.rs`, `state.rs`).
    - `BUG-0030` — Persist `KeyboardInteractivity::OnDemand` layer focus across `refresh_keyboard_focus()` and layer commits (`state.rs`, `shell.rs`).
  - **Medium:**
    - `BUG-0028` *(existing)* — Fix `--no-default-features` `dead_code` clippy failures in `capture.rs:36,130` (and add `--no-default-features` to `tycho-compositor` `POST_GATE`s).
    - `BUG-0031` — Parse `zwp_virtual_keyboard_v1` keymap fd and propagate `mods_depressed`/`mods_latched`/`group` into seat XKB + `InputRouter` (`virtual_input.rs`, `state.rs`).
    - `BUG-0032` — Gate screencopy `linux_dmabuf` on `dmabuf_global.is_some()`, validate DMA-BUF fourcc/imports, and honor `TextureMapping::flipped()` (`capture.rs`, `state.rs`).
    - `BUG-0033` — Re-apply z-order in `sync_active_workspace_space()` for already-mapped windows and raise floating windows on `poll_ipc` focus (`state.rs`).
    - `BUG-0034` — Track `suppressed_pointer_buttons` per button during `floating_drag` to prevent stuck buttons and orphan releases (`state.rs`).
    - `BUG-0035` — Fix software screencopy subsurface post-order overwrite, `SubsurfaceCachedState::location`, and missing `xdg_popup` compositing (`capture.rs`).
    - `TASK-0058` — Close Phase 2 test blind spots (non-uniform region screencopy, `copy_with_damage`, `vk.modifiers`, `OnDemand` commit focus, already-mapped z-order, drag button chords).
  - **Low:**
    - `BUG-0036` — Preserve `zwlr_virtual_pointer_v1` axis timestamp when `AxisSource` precedes `Axis`/`AxisDiscrete`/`AxisStop` (`virtual_input.rs`).
- **Backlog:** None added.
- **Deferred steps to re-split:** None (all Phase 2 deferrals resolved & closed).
- **Decisions for user:** None blocking Phase 2.1; `[USER] 1G` interactive `winit` smoke verification remains available after Phase 2.1.
