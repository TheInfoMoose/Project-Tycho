# Project-Tycho — Stepped Implementation Plan

## Step Execution Roadmap

**Workflow:** phased
**Nebulous stage:** `post_production`
**Base gate:** `rktb --path . audit --strict`
**Per-component Rust CI gates (required in `[POST_GATE]` for every step that modifies Rust code under `components/<id>/`):** `(cd components/<id> && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace)`
**Forbidden paths:** `docs/DE_ARCHITECTURE.md:TILER_SPEC.md:TUI_DESKTOP_SUMMARY.md:STEPPED_IMPLEMENTATION_PLAN.md:.orrery/*:.phased/*`
**Planning files:** `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`
**Who runs what (phased workflow):**
- **Neon High (`gemini-4-neon-high`, baseline; `Carbon` only for complex/high-assurance phases or escalations):** `project-plan`, `phase-plan`, blind `phase-review`, and `phase-issue`.
- **Neon Medium (`gemini-4-neon-medium`, escalating via `--high` on `/boost` or Strike-1):** `neon-coder` implements one contract step strictly inside `ALLOWED_FILES`, never edits `STEPPED_IMPLEMENTATION_PLAN.md`, specs, `.orrery/*`, or `.phased/*`, never hand-edits `.tracker/`, and files side findings as `pending` `neb` items.
- **Hydrogen:** Mechanical intra-phase step dispatch and diff-checklist validation strictly inside `orrery` (`hydrogen-orchestrator`).

### Decisions

- **D1:** Pivot fully to a custom Rust `smithay` compositor (`tycho-compositor`, Anvil-derived); retire `river-adapter`, `cosmic-adapter`, and Spike S1 (`TASK-0026`).
- **D2:** Pivot shell chrome (`bar`, `launcher`, `notifications`, `osd`) to GTK 4 first (evaluating pure-Rust UI `iced`/`egui`/`xilem` in Phase 5); retire `panel-host` and Spike S4 (`TASK-0027`), retaining `tycho-control` and optional `tui-suite`.
- **D3:** Keep `tycho-tiler` (Slippery + Sticky modes, zero Wayland/Smithay deps) as the layout engine consumed by `tycho-compositor`, dropping animations in favor of instant snaps.
- **D4:** Standardize modular components: add `tycho-compositor`, `greeter` (`greetd`+`ReGreet`), and `audio-media` (`PipeWire`+`WirePlumber`); split `osd` from `notifications`; fold D-Bus SNI tray into `bar`; retain paired plumbing (`portals-polkit`, `lock-idle`, `display-wallpaper`, `keyring-secrets`, `clipboard`, `desktop-compat`, `input-config`, `screenshot-capture`, `removable-media`, `session-entry`, `power-session`).
- **D5:** Build remote-session hooks (frame/DMA-BUF capture + unified virtual input/seat) into `tycho-compositor` early; target `amd64` + `arm64` for declarative consumption by `NovOS`.
- **D6:** Import and adapt existing Rust `sway-tools` (`~/.local/src/sway-tools`) from GTK 3 (`gtk` 0.18 + `gtk-layer-shell`) to GTK 4 (`gtk4` + `gtk4-layer-shell`) across isolated Tycho packages: `sway-apps-menu` (categorized App Menu + `--spotlight` App Launcher) → `components/launcher`, `sway-power-menu` → `components/power-session`, and `sway-settings` → GTK 4 settings UI for `components/tycho-control` alongside the `ratatui` Control Deck (dropping `sway-autotiling`).
- **D7:** Add replaceable `components/network` defaulting to Debian's `systemd-networkd` + `iwd` + `wg-quick@` + `openvpn-client@` (behind a swappable backend trait) with WireGuard (`.conf`) and OpenVPN (`.ovpn`) manual entry & config-file upload via a minimal Polkit helper, plus `bluetui` (`bluez`); expose full settings in both `tycho-control` UIs with quick access from `bar`.
- **D8:** Add replaceable `components/sharing` providing LAN discoverability (`systemd-resolved` mDNS + `wsdd`), native VNC remote desktop (`wayvnc` over `tycho-compositor` screencopy + virtual input behind a pluggable slot; QUIC tools like `Perigee` stay out-of-band), SSH/SFTP (`sshd.service`/`internal-sftp`, optional pluggable FTP/FTPS slot), SMB/Samba (`smbd.service`) toggle + declarative folder share/permission list, and `ufw` firewall updates gated on explicit user confirmation + Polkit.
- **D9:** Prioritize per-output DRM/KMS Adaptive Sync (VRR) and `wp-tearing-control-v1` tearing control in `tycho-compositor`; refine `audio-media` with dynamic PipeWire clock rates (`44.1`–`96 kHz`, low `min-quantum`) and `libspa-0.2-bluetooth` (minimal built-in UI, heavy DSP opt-in); add Performance/Balanced/Power-Saver profiles to `power-session`/`tycho-control`/`bar`; pin `btop` as `system_monitor`; exclude CUPS printing and SANE scanning from base DE.
- **D10:** Pin `rio` (`terminal`), base Debian `chromium` (`browser`, Wayland flags + hardening policy; swappable to `ungoogled-chromium` in `NovOS`), and a temporary lightweight `file_manager` slot during Phase 4 while building custom stripped Yazi-inspired Rust TUI `components/tycho-files` (`ratatui` + Kitty Graphics previews, zero Lua/DDS bloat) in Phase 5A.
- **D11:** Provide full settings in **both** GTK 4 (`sway-settings` port, zero animations) and `ratatui` Control Deck inside `tycho-control`; register all replaceable items (`network`, `sharing`, `tycho-files`) under `components/<id>/` and adopt `parent_id = "desktop"` + matching `kind = "contains"` hierarchy across `.rocket/project.toml`.
- **D12:** Queue a custom Rust terminal built on `alacritty_terminal` (Alacritty speed + native Kitty Graphics Protocol) and a custom browser in Phase 6 after DE v1.0 is established and stable.
- **D13:** Separate read-only VPN profile-stem listing from secret access via `org.tycho.network.list-vpn` (`<allow_active>yes</allow_active>`) plus a `--no-elevate` guard on `tycho-control` startup so opening Settings never triggers a `pkexec` root password prompt (`BUG-0183`).
- **D14:** Rebind the `network_tui` slot to `tycho-control tui --tab network` as the single `ratatui` source of truth for Network/Wi-Fi/VPN/`bluetui` settings (`BUG-0181`, `BUG-0184`).
- **D15:** Default `removable-media` and `tycho-files` to Debian-native `/media` (`/media/$USER`) while also scanning `/run/media`, preserving per-user mount isolation without `UDISKS_FILESYSTEM_SHARED=1` (`BUG-0190`).
- **D16:** Stay in `Nebulous stage: post_production` and resolve all 50 confirmed `v1.0.0-rc1` audit findings (`BUG-0164`–`BUG-0197`, `TASK-0163`–`TASK-0178`) across Phases `5C`–`5I` before cutting `v1.0.0-rc2` (never rewriting the `v1.0.0-rc1` tag).
- **D17:** Set a default PipeWire/WirePlumber idle-suspend timeout (`5s`, `node.pause-on-idle = true`) in base `wireplumber-tycho.conf` for laptop power saving, with an opt-in no-suspend (`0`) gaming/Performance override (`TASK-0175`).
- **D18:** Run `Carbon` phases (`Phase 5C` and `Phase 5D`) as dedicated whole-phase `Carbon` or standalone `Carbon` sessions (never mixing `Neon` and `Carbon` implementation agents inside the same Orrery phase, since Orrery does not swap implementation agents mid-phase).

**Phase goal (Phase 5C — Compositor Core Usability, Input & DRM/KMS Hardening):** Eliminate all critical/high single-seat compositor and tiler usability defects in `post_production` — 16:9 `6x6` zone presets, directional/cycle focus primitives, `unbond` & `Slid`-only settle alignment (`BUG-0167`, `TASK-0164`, paired `BUG-0018`), physical pointer scrolling + `winit` relative motion + DRM/KMS software cursor tracking & rendering (`BUG-0171`, `BUG-0172`), full tiling-WM keyboard actions + user keybind config parser (`TASK-0165`), `input-config` repeat/XKB/`libinput` runtime wiring (`BUG-0173`), real DRM async pageflip tearing for `wp-tearing-control-v1` (`BUG-0174`), compositor protocol/state gaps (`BUG-0175`), and event-driven `calloop` FD IPC + hoisted z-order recomputation (`TASK-0167`).

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
|---|---|---|---|---|---|
| 1 | **STEP 5U** | `/boost` | Fix `tycho-tiler` `6x6` `Standard16x9` `ZonePreset::rects_for_profile`, add `focus_direction`/`focus_next` + `unbond`, and restrict `settle_moved` to `Slid` victims (`BUG-0167`, `TASK-0164`) | `components/tycho-tiler/src/{lib,grid,slippery,sticky}.rs` | — |
| 2 | **STEP 5V** | `/boost` | Wire physical `PointerAxis` scrolling on DRM/KMS & `winit` + relative `PointerMotion` on `winit`, and add DRM/KMS pointer cursor tracking & `GlowRenderer` compositing (`BUG-0171`, `BUG-0172`) | `components/tycho-compositor/src/{shell,state,capture,drm_backend,main}.rs` | — |
| 3 | **STEP 5W** | `/boost` | Add tiling-WM actions (focus nav, `CloseActive`, `MoveToWorkspace`, `ApplyZonePreset`, slot/media hotkeys), fullscreen tiled-action guards, and `keybinds.toml` parser (`TASK-0165`, `BUG-0018`, `BUG-0167`) | `components/tycho-compositor/src/{lib,layout_bridge,input,ipc,state}.rs` | `STEP 5U`, `STEP 5V` |
| 4 | **STEP 5X** | `/boost` | Wire `input-config` (`TYCHO_KB_*` repeat info, XKB reload, `libinput` pointer/touchpad config, and `IpcCommand::ReloadInputConfig`) in `tycho-compositor` (`BUG-0173`) | `components/tycho-compositor/src/{lib,input,ipc,state,drm_backend}.rs` | `STEP 5W` |
| 5 | **STEP 5Y** | `/boost` | Implement real DRM async pageflip path (`PAGE_FLIP_ASYNC` / `PageFlipFlags::ASYNC` with `FramePacer` bypass & sync fallback) for `wp-tearing-control-v1` (`BUG-0174`) | `components/tycho-compositor/src/{output_config,drm_backend}.rs`, `components/tycho-compositor/README.md` | `STEP 5X` |
| 6 | **STEP 5Z** | `/boost` | Fix compositor protocol/state gaps (stale `floating_drag`, live `EdgeBond` resize, `XdgShellHandler::grab`, headless frames, `import_dmabuf`, XWayland sandbox guard) and replace 62.5 Hz IPC polling with `calloop` FD source + hoisted z-order (`BUG-0175`, `TASK-0167`) | `components/tycho-compositor/src/{ipc,state,shell,capture,xwayland_bridge,drm_backend,main}.rs` | `STEP 5Y` |

### Completed

| # | Step | Command | Scope | Target Files |
|---|---|---|---|---|
| 1 | **STEP 0A** | `COMPLETED (2026-12-02)` | M2 repository init, `tycho-control` scaffold, `.rocket/` alignment, `neb` & `orrery` onboarding | `.gitignore`, `README.md`, `CLAUDE.md`, `AGENTS.md`, `.rocket/`, `.orrery/` |
| 2 | **STEP 0B** | `COMPLETED (2026-12-05)` | Scaffold 5 new D1–D4 components (`tycho-compositor`, `greeter`, `audio-media`, `notifications`, `osd`) manifests & READMEs | `.rocket/components/{tycho-compositor,greeter,audio-media,notifications,osd}.toml`, `components/{tycho-compositor,greeter,audio-media,notifications,osd}/{nebulous.component.toml,README.md}` |
| 3 | **STEP 0C** | `COMPLETED (2026-12-05)` | Reconcile 6 core & shell chrome manifests (`desktop`, `tycho-tiler`, `tycho-control`, `bar`, `launcher`, `power-session`) to D1–D6 | `.rocket/components/{desktop,tycho-tiler,tycho-control,bar,launcher,power-session}.toml`, `components/{tycho-tiler,tycho-control,bar,launcher,power-session}/nebulous.component.toml` |
| 4 | **STEP 0D** | `COMPLETED (2026-12-05)` | Reconcile 11 session/plumbing manifests, rewire `.rocket/project.toml` connections, and remove 5 retired components | `.rocket/project.toml`, 11 retained `.rocket/components/*.toml` & `components/*/nebulous.component.toml`, remove 5 retired manifests/dirs |
| 5 | **STEP 0E** | `COMPLETED (2026-12-05)` | Add zero-Python Phase 0 RAM/VRAM measurement harness (`--self-test`) & baseline report template (`TASK-0022`) | `scripts/measure-baseline.sh`, `docs/baselines/phase0-ram-vram.md` |
| 6 | **STEP 0H** | `COMPLETED (2026-12-05)` | Sync root `nebulous.component.toml` (`description`, `files`) to `.rocket/components/desktop.toml` (`BUG-0003`) | `nebulous.component.toml` |
| 7 | **STEP 0I** | `COMPLETED (2026-12-05)` | Fix baseline report append section order and `Top Compositor/Shell RSS` selection (`BUG-0001`, `BUG-0002`) | `docs/baselines/phase0-ram-vram.md`, `scripts/measure-baseline.sh` |
| 8 | **[USER] 0F** | `COMPLETED (2026-12-05)` | Enable `nebulous` adapter, run `rktb push`, and retire obsolete pre-pivot `neb` tasks (`TASK-0002/0005/0006/0020/0026/0027`) | `.rocket/project.toml`, `.rocket/components/*.toml`, `.tracker/` |
| 9 | **[USER] 0G** | `COMPLETED (2026-12-05)` | Capture partial `sway` hardware RAM/VRAM baseline (`TASK-0022`; stock COSMIC deferred until laptop available) | `docs/baselines/phase0-ram-vram.md` |
| 10 | **STEP 1A** | `COMPLETED (2026-12-05)` | Implement `tycho-tiler` adaptive lattices (`32:9` `5120×1440` primary + `21:9`/`16:9` fallbacks), pixel seam rounding, `place`, `resize`, `move_tile`, `edge_jump`, and T1–T12 (`FEAT-0027`, `TASK-0009`) | `components/tycho-tiler/Cargo.toml`, `components/tycho-tiler/src/{lib,grid,slippery}.rs` |
| 11 | **STEP 1B** | `COMPLETED (2026-12-05)` | Implement `tycho-tiler` Sticky Tiles (`snap`, `EdgeBond` coupled seam resize), `StartupRule` resolver, and `proptest` invariants (`FEAT-0028`, `TASK-0009`) | `components/tycho-tiler/Cargo.toml`, `components/tycho-tiler/src/{lib,sticky,profile}.rs` |
| 12 | **STEP 1C** | `COMPLETED (2026-12-05)` | Retire `CLAUDE.md` into `AGENTS.md`, bootstrap `tycho-compositor` linking `tycho-tiler`, and implement `WorkspaceSet` layout bridge + Unix-socket `IpcServer` (`FEAT-0023`) | `CLAUDE.md`, `AGENTS.md`, `README.md`, `components/tycho-compositor/{README.md,Cargo.toml}`, `components/tycho-compositor/src/{lib,layout_bridge,ipc}.rs` |
| 13 | **STEP 1D** | `COMPLETED (2026-12-06)` | Bootstrap `tycho-compositor` `smithay` core (`xdg-shell`, core Wayland globals, damage tracking, headless & nested `winit` backends) (`FEAT-0023`) | `components/tycho-compositor/Cargo.toml`, `components/tycho-compositor/src/{lib,state,shell,main}.rs` |
| 14 | **STEP 1E** | `COMPLETED (2026-12-06)` | Add multi-output/HiDPI config, zero-animation `FramePacer`, unified `Meta+WASD+Arrow` input routing, and feature-gated `drm-kms` backend (`FEAT-0023`) | `components/tycho-compositor/Cargo.toml`, `components/tycho-compositor/src/{lib,output_config,input,drm_backend}.rs` |
| 15 | **STEP 1F** | `COMPLETED (2026-12-06)` | Add `zwlr_layer_shell_v1` exclusive zones and wire live `tycho-tiler` instant-snap keybinds, Sticky pointer snap, and `TYCHO_COMPOSITOR_SOCK` loop (`FEAT-0023`) | `components/tycho-compositor/src/{state,shell,main}.rs` |
| 16 | **[USER] 1H** | `COMPLETED (2026-12-06)` | Install host DRM/seat/input dev headers (`libinput-dev` 1.25.0, `libseat-dev` 0.8.0, `libdisplay-info-dev` 0.1.1) and warm offline Cargo cache (`cargo fetch`) | Host `apt` packages & `~/.cargo/registry` cache |
| 17 | **STEP 1I** | `COMPLETED (2026-12-06)` | Close transitive collinear seam component in `tycho-tiler` `resize_floating_seam` so 3+ bonded T-junction windows resize atomically without overlap or gap (`BUG-0015`, `TASK-0009`) | `components/tycho-tiler/src/sticky.rs` |
| 18 | **STEP 1J** | `COMPLETED (2026-12-06)` | Harden `IpcServer` read cap, exact `65536`-byte framing, non-blocking write queues & mutation events, and add `WorkspaceSet` output-dimension, `app_id`, and focus helpers (`BUG-0016`, `BUG-0009`, `BUG-0010`, `BUG-0011`) | `components/tycho-compositor/src/{ipc,layout_bridge}.rs` |
| 19 | **STEP 1K** | `COMPLETED (2026-12-06)` | Defer `xdg_toplevel` mapping until initial `wl_surface.commit`, sync `resize_output` dimensions, isolate active-workspace `Space`, sync `Fullscreen`/`Activated` states, and add Wayland protocol round-trip tests (`BUG-0009`, `BUG-0010`, `BUG-0011`, `BUG-0014`, `TASK-0044`) | `components/tycho-compositor/{Cargo.toml,Cargo.lock}`, `components/tycho-compositor/src/{state,shell}.rs` |
| 20 | **STEP 1L** | `COMPLETED (2026-12-06)` | Intercept `Meta + W/A/S/D` chord prefixes, add unified seat keyboard/pointer focus & Sticky drag helpers, and fix `run_winit` idle spin, layer-shell frame callbacks, and `--width`/`--height` flags (`BUG-0012`, `BUG-0013`, `TASK-0044`) | `components/tycho-compositor/src/{input,state,main}.rs` |
| 21 | **[USER] 1M** | `COMPLETED (2026-12-06)` | Standalone `Carbon /boost`: fix `--features drm-kms` compilation & IPC polling, and wire DRM/KMS connector/CRTC `GbmBufferedSurface` rendering, `libinput`/`udev` routing, and VBlank page-flips (`BUG-0007`, `BUG-0008`, `FEAT-0023`) | `components/tycho-compositor/src/drm_backend.rs` |
| 22 | **STEP 2A** | `COMPLETED (2026-12-06)` | Suppress orphan `KeyState::Released` leaks on intercepted hotkeys/`Meta`-first chord releases, enforce deterministic `Tiled -> Floating -> Fullscreen` z-order + redraw on raise, and gate/isolate `Meta + BTN_LEFT` floating drags (`BUG-0020`, `BUG-0023`, `BUG-0024`) | `components/tycho-compositor/src/{input,state}.rs` |
| 23 | **STEP 2B** | `COMPLETED (2026-12-06)` | Honor pre-commit `xdg_toplevel.set_fullscreen`/`unset_fullscreen`, convert `resize_output` to logical HiDPI coords with deduplicated configures + initial `winit` scale sync, and verify `zwlr_layer_shell_v1` render order & `Bottom`/`Background` hit-testing (`BUG-0021`, `BUG-0022`, `BUG-0025`) | `components/tycho-compositor/{Cargo.toml,Cargo.lock}`, `components/tycho-compositor/src/{shell,state,main}.rs` |
| 24 | **STEP 2C** | `COMPLETED (2026-12-06)` | Implement `zwp_virtual_keyboard_v1` (routed through `process_seat_key_input`), `zwlr_virtual_pointer_manager_v1`, and unified `wl_touch` seat pipeline (`FEAT-0024`) | `components/tycho-compositor/{Cargo.toml,Cargo.lock}`, `components/tycho-compositor/src/{lib,virtual_input,state}.rs` |
| 25 | **STEP 2D** | `COMPLETED (2026-12-06)` | Implement `wp_viewporter`, `wp_fractional_scale_v1`, `zwp_linux_dmabuf_v1`, and `zwlr_screencopy_manager_v1` v3 SHM/DMA-BUF capture engine (`FEAT-0024`) | `components/tycho-compositor/src/{lib,capture,state}.rs` |
| 26 | **STEP 2E** | `COMPLETED (2026-12-06)` | Wire commit-time fractional scale, `zwp_linux_dmabuf_v1` format advertisement, `zwlr_screencopy_manager_v1` GPU/software fulfillment, and physical touch input across `shell`, `winit`/`headless`, and `drm-kms` (`FEAT-0024`) | `components/tycho-compositor/src/{shell,main,drm_backend}.rs` |
| 27 | **STEP 2F** | `COMPLETED (2026-12-06)` | Fix `--no-default-features` `dead_code` in `capture.rs`, gate screencopy `linux_dmabuf` + validate DMA-BUF fourcc/imports + honor `TextureMapping::flipped()`, and fix software subsurface back-to-front order, `view.offset` location & `xdg_popup` compositing (`BUG-0028`, `BUG-0032`, `BUG-0035`) | `components/tycho-compositor/src/{capture,state}.rs` |
| 28 | **STEP 2G** | `COMPLETED (2026-12-06)` | Decouple immediate `copy()` from `request_redraw()`, pass actual `render_damage` in `winit`, and gate `drm-kms` screencopy on active VT session + committed flip damage to eliminate VBlank/VT-pause spin-loops (`BUG-0029`) | `components/tycho-compositor/src/{capture,main,drm_backend}.rs` |
| 29 | **STEP 2H** | `COMPLETED (2026-12-06)` | Persist `KeyboardInteractivity::OnDemand` layer focus across commits, add `IpcCommand::FocusWindow`, re-apply z-order in `sync_active_workspace_space` + IPC floating raise, and track `suppressed_pointer_buttons` per button across chords and cancelled drags (`BUG-0030`, `BUG-0033`, `BUG-0034`) | `components/tycho-compositor/src/{ipc,state,shell}.rs` |
| 30 | **STEP 2I** | `COMPLETED (2026-12-06)` | Parse and install `zwp_virtual_keyboard_v1` XKB keymap fd, propagate depressed/latched/locked/group modifiers into seat XKB + focused client + `InputRouter`, preserve `zwlr_virtual_pointer_v1` axis timestamp after `AxisSource`, and close Phase 2 virtual-input test blind spots (`BUG-0031`, `BUG-0036`, `TASK-0058`) | `components/tycho-compositor/src/{virtual_input,state}.rs` |
| 31 | **STEP 2J** | `COMPLETED (2026-12-06)` | Implement `ext-session-lock-v1`, `ext-idle-notify-v1`, `zwlr_data_control_manager_v1`, `ext-data-control-v1`, `zwp_primary_selection_device_manager_v1`, selection focus sync, and session-lock input/focus isolation (`FEAT-0024`) | `components/tycho-compositor/src/{lib,session,state,shell}.rs` |
| 32 | **STEP 2K** | `COMPLETED (2026-12-06)` | Enforce `ext-session-lock-v1` render & screencopy blackout across `capture`, `winit`, and `drm-kms`, confirm pending lock after cleared frame, and attach `IdleNotifierState` to `winit` (`FEAT-0024`) | `components/tycho-compositor/src/{capture,main,drm_backend}.rs` |
| 33 | **STEP 2L** | `COMPLETED (2026-12-06)` | Clear `on_demand_layer_focus` on same-window `FocusWindow`/`apply_action` (`BUG-0037`), extend `CompositorStateSnapshot` with `caps_lock`/`num_lock`/`locked`, gate mutating IPC while locked, and add `IpcCommand::InjectTouch` (`FEAT-0024`) | `components/tycho-compositor/src/{lib,ipc,state}.rs` |
| 34 | **STEP 2M** | `COMPLETED (2026-12-06)` | Add optional feature-gated `XWayland` rootless bridge (`--features xwayland`, `XWaylandShellState` + `X11Wm`, `WorkspaceSet`/`Space` mapping, HiDPI `client_scale` + `Xft/DPI` XSETTINGS, `XWaylandClientData` safe commit/focus) (`FEAT-0024`) | `components/tycho-compositor/{Cargo.toml,Cargo.lock}`, `components/tycho-compositor/src/{lib,xwayland_bridge,state,shell}.rs` |
| 35 | **STEP 2N** | `COMPLETED (2026-12-06)` | Wire `--xwayland` CLI flag across `headless`, `winit`, and `drm-kms` backends and composite X11 windows in software screencopy (`FEAT-0024`) | `components/tycho-compositor/src/{main,drm_backend,capture}.rs` |
| 36 | **[USER] 1G** | `COMPLETED (2026-12-06)` | Run interactive nested `winit` smoke verification (`--backend winit --width 1920 --height 1080`) and full `--all-features` gate verification covering Phase 1–2B compositor features (`FEAT-0023`, `FEAT-0024`) | `components/tycho-compositor/` verification |
| 37 | **STEP 2O** | `COMPLETED (2026-12-07)` | Clear seat pointer focus, active touch contacts, `suppressed_pointer_buttons`, `intercepted_keycodes`, and `InputRouter` chords on `ext-session-lock-v1` lock/unlock (`BUG-0042`, `FEAT-0024`) | `components/tycho-compositor/src/{input,state,session}.rs` |
| 38 | **STEP 2P** | `COMPLETED (2026-12-07)` | Evict dead `LockSurface` entries and request immediate blackout redraw on locker disconnect across `headless`, `winit`, and `drm-kms` (`BUG-0043`, `FEAT-0024`) | `components/tycho-compositor/src/{state,main,drm_backend}.rs` |
| 39 | **STEP 2Q** | `COMPLETED (2026-12-07)` | Fix XWayland `map_window_request` deadlock (`set_mapped(true)` before `surface_associated`), override-redirect `Window::on_commit()` & top z-order, floating `configure_request` `WorkspaceSet` sync (`>= 1` clamp), and `disconnected` state cleanup (`BUG-0041`, `BUG-0044`, `BUG-0045`, `FEAT-0024`) | `components/tycho-compositor/src/{layout_bridge,state,xwayland_bridge}.rs` |
| 40 | **STEP 2R** | `COMPLETED (2026-12-07)` | Add end-to-end XWayland lifecycle tests covering managed window mapping, floating `configure_request` sync, override-redirect `on_commit` + z-order, and `disconnected` cleanup (`TASK-0072`, `FEAT-0024`) | `components/tycho-compositor/{Cargo.toml,Cargo.lock}`, `components/tycho-compositor/src/xwayland_bridge.rs` |
| 41 | **STEP 3A** | `COMPLETED (2026-12-07)` | Unset active pointer `ClickGrab` before clearing pointer focus on `ext-session-lock-v1` lock/unlock/dead-locker cleanup and add held-`BTN_LEFT` protocol test (`BUG-0048`, `FEAT-0024`) | `components/tycho-compositor/src/{state,session}.rs` |
| 42 | **STEP 3B** | `COMPLETED (2026-12-07)` | Expose bound `wayland_display` in `CompositorStateSnapshot` (`IpcCommand::GetState`) across `headless`, `drm-kms`, and `winit` for race-free `greeter`/`session-entry` readiness handshakes (`FEAT-0020`) | `components/tycho-compositor/src/{ipc,state,main}.rs` |
| 43 | **STEP 3C** | `COMPLETED (2026-12-07)` | Implement decoupled `greeter` (`greetd` + `ReGreet` configs, PAM `keyring-secrets` handoff, `tycho-greeter-session` launcher, and `--self-test` verifier) (`FEAT-0008`) | `components/greeter/{config/greetd.toml,config/regreet.toml,pam/greetd,bin/tycho-greeter-session,bin/tycho-greeter-verify.sh}` |
| 44 | **STEP 3D** | `COMPLETED (2026-12-07)` | Implement standalone `session-entry` Rust crate (`tycho-session`: `TYCHO_COMPOSITOR_SOCK` readiness handshake, `systemd --user`/D-Bus env propagation, TOML startup profile IPC launcher) + `tycho.desktop` & `tycho-session.target` (`FEAT-0020`, `FEAT-0021`, `TASK-0007`) | `components/session-entry/{Cargo.toml,Cargo.lock,README.md}`, `components/session-entry/src/{lib,ipc,main}.rs`, `components/session-entry/{wayland-sessions/tycho.desktop,systemd/tycho-session.target}` |
| 45 | **STEP 3E** | `COMPLETED (2026-12-07)` | Implement `audio-media` (`PipeWire` + `WirePlumber` `tycho-audio.target` & config drop-in + standalone Rust `tycho-audio-ctl` CLI implementing versioned JSON volume/mute/sink contract) (`FEAT-0001`) | `components/audio-media/{Cargo.toml,Cargo.lock}`, `components/audio-media/src/{lib,main}.rs`, `components/audio-media/{systemd/tycho-audio.target,config/wireplumber-tycho.conf}` |
| 46 | **STEP 3F** | `COMPLETED (2026-12-07)` | Implement standalone `power-session` core Rust crate (`tycho-power-session`: `ExitSession` compositor IPC, `systemd-logind` power actions, hardened `0o600` toggle socket, and hardware volume/brightness/media/lid key dispatcher emitting `OsdEvent` JSON) (`FEAT-0017`, advances `FEAT-0016`, `TASK-0017`) | `components/power-session/{Cargo.toml,Cargo.lock,README.md}`, `components/power-session/src/{lib,actions,main}.rs` |
| 47 | **[USER] 3G** | `COMPLETED (2026-12-07)` | Install host `libgtk-4-dev` (`gtk4` 4.14.5) (follow-up `[USER] 3N` tracks `libgtk4-layer-shell-dev` + offline `gtk4`/`gtk4-layer-shell` Cargo crate fetch for host & Orrery `trixie` container) | Host `apt` packages |
| 48 | **STEP 3H** | `COMPLETED (2026-12-07)` | Fix `greeter` `--dry-run`/error-exit/live-socket unlink safety + regression tests (`BUG-0053`) and replace ignored PipeWire `node.rules` in `wireplumber-tycho.conf` with valid WirePlumber 0.5 + PipeWire `client.conf.d` screencast rules (`BUG-0054`, `FEAT-0001`) | `components/greeter/bin/{tycho-greeter-session,tycho-greeter-verify.sh}`, `components/audio-media/config/{wireplumber-tycho.conf,pipewire-client-tycho.conf}` |
| 49 | **STEP 3I** | `COMPLETED (2026-12-07)` | Poll `child.try_wait()` during `tycho-session start` readiness discovery (`wait_for_compositor_ready_while`) and post-ready liveness check to fail fast on crashes (`BUG-0055`) | `components/session-entry/src/{ipc,main}.rs` |
| 50 | **STEP 3J** | `COMPLETED (2026-12-07)` | Integrate `portals-polkit` (`tycho-portals.conf` mapping `XDG_CURRENT_DESKTOP=Tycho` to `gtk` + `wlr` screencast/screenshot, `xdg-desktop-portal-wlr` config, `tycho-polkit-agent` launcher + user service, and `--self-test` verifier) (`FEAT-0015`, `TASK-0014`) | `components/portals-polkit/{README.md,config/tycho-portals.conf,config/xdg-desktop-portal-wlr.conf,systemd/tycho-polkit-agent.service,bin/tycho-polkit-agent,bin/tycho-portals-verify.sh}` |
| 51 | **STEP 3K** | `COMPLETED (2026-12-07)` | Integrate `lock-idle` (`lock-idle.conf`, `flock`-guarded `tycho-lock` wrapper over `ext-session-lock-v1`, `tycho-idle-daemon` over `ext-idle-notify-v1` + `logind` `before-sleep`/`lock` hooks, user service, and `--self-test` verifier) (`FEAT-0012`, `TASK-0012`) | `components/lock-idle/{README.md,config/lock-idle.conf,systemd/tycho-idle.service,bin/tycho-lock,bin/tycho-idle-daemon,bin/tycho-lock-idle-verify.sh}` |
| 52 | **STEP 3L** | `COMPLETED (2026-12-07)` | Integrate `keyring-secrets` (`keyring.conf`, `tycho-keyring-init` supporting `gnome-keyring`/`oo7` `org.freedesktop.secrets` + `SSH_AUTH_SOCK` systemd/D-Bus propagation, PAM handoff reference, user service, and `--self-test` verifier) (`TASK-0015`, advances `FEAT-0010`) | `components/keyring-secrets/{README.md,config/keyring.conf,pam/tycho-keyring-handoff.conf,systemd/tycho-keyring.service,bin/tycho-keyring-init,bin/tycho-keyring-verify.sh}` |
| 53 | **STEP 3M** | `COMPLETED (2026-12-07)` | Integrate `clipboard` (`clipboard.conf`, `tycho-clipboard-daemon` over `wlr-data-control-v1`/`ext-data-control-v1`, `tycho-clipboard-ctl` `list`/`pick`/`copy-id`/`clear` CLI, user service, and `--self-test` verifier) (`TASK-0010`, advances `FEAT-0003`) | `components/clipboard/{README.md,config/clipboard.conf,systemd/tycho-clipboard.service,bin/tycho-clipboard-daemon,bin/tycho-clipboard-ctl,bin/tycho-clipboard-verify.sh}` |
| 54 | **[USER] 3N** | `COMPLETED (2026-12-07)` | Provision `libgtk4-layer-shell-dev` (`gtk4-layer-shell-0` 1.0.4) and pre-fetch `gtk4` (`0.9.7`/`0.10.3`/`0.11.5`) + `gtk4-layer-shell` (`0.5.0`/`0.7.1`/`0.9.0`) Rust crates into `~/.cargo/registry` for offline Phase 3C/4 builds (`FEAT-0016`) | Host `/usr/local` / container image + `~/.cargo/registry` cache |
| 55 | **STEP 3O** | `COMPLETED (2026-12-07)` | Harden `session-entry` with pre-spawn live-socket probe, Linux `SO_PEERCRED` peer-PID verification, and `wait-ready --pid <u32>`, and wire `greeter` to pass `--pid` + verify socket ownership (`BUG-0059`, `BUG-0058`, closes `FEAT-0020`, `TASK-0007`, `FEAT-0008`) | `components/session-entry/{Cargo.toml,Cargo.lock,src/ipc.rs,src/main.rs}`, `components/greeter/bin/{tycho-greeter-session,tycho-greeter-verify.sh}` |
| 56 | **STEP 3P** | `COMPLETED (2026-12-07)` | Fix `keyring-secrets` non-blocking `oo7-daemon` startup + missing-binary error & stale fallback `ssh-agent` socket probe (`BUG-0057`, `BUG-0061`, closes `FEAT-0010`), `clipboard` picker error exit propagation (`BUG-0060`, closes `FEAT-0003`), and `portals-polkit` `Secret` portal routing (`BUG-0062`) | `components/keyring-secrets/bin/{tycho-keyring-init,tycho-keyring-verify.sh}`, `components/clipboard/bin/{tycho-clipboard-ctl,tycho-clipboard-verify.sh}`, `components/portals-polkit/{config/tycho-portals.conf,bin/tycho-portals-verify.sh}` |
| 57 | **STEP 3Q** | `COMPLETED (2026-12-07)` | Add GTK 4 + `gtk4-layer-shell` popup UI (`--menu`, ported from `sway-power-menu`, zero animations, top-right `Layer::Top` / `KeyboardMode::Exclusive`, `Escape`/focus-out/toggle-socket dismissal) to `components/power-session/` (`FEAT-0016`, `TASK-0017`) | `components/power-session/{Cargo.toml,Cargo.lock,README.md}`, `components/power-session/src/{lib,ui,main}.rs` |
| 58 | **STEP 3R** | `COMPLETED (2026-12-07)` | Integrate `display-wallpaper` (`display-wallpaper.conf`, multi-aspect `outputs.toml` aligned with `tycho-compositor`, `tycho-wallpaper-daemon` over `wlr-layer-shell` background layer, user service, and `--self-test` verifier) (`FEAT-0007`, `TASK-0011`) | `components/display-wallpaper/{README.md,config/display-wallpaper.conf,config/outputs.toml,systemd/tycho-wallpaper.service,bin/tycho-wallpaper-daemon,bin/tycho-display-wallpaper-verify.sh}` |
| 59 | **STEP 3S** | `COMPLETED (2026-12-07)` | Integrate `input-config` (`input.conf` declarative XKB/repeat/`libinput`/optional `fcitx5` IME config, `tycho-input-apply` validator + env propagator + non-blocking IME launcher, user service, and `--self-test` verifier) (`FEAT-0009`, `TASK-0019`) | `components/input-config/{README.md,config/input.conf,systemd/tycho-input.service,bin/tycho-input-apply,bin/tycho-input-verify.sh}` |
| 60 | **STEP 3T** | `COMPLETED (2026-12-07)` | Integrate `desktop-compat` (`desktop-compat.conf` XWayland/DPI/cursor/dark-mode/zero-animation env, `tycho-mimeapps.list`, `60-tycho-fonts.conf`, `tycho-desktop-compat-init`, user service, and `--self-test` verifier) (`FEAT-0004`, `FEAT-0005`, `TASK-0018`) | `components/desktop-compat/{README.md,config/desktop-compat.conf,config/tycho-mimeapps.list,config/60-tycho-fonts.conf,systemd/tycho-desktop-compat.service,bin/tycho-desktop-compat-init,bin/tycho-desktop-compat-verify.sh}` |
| 61 | **STEP 3U** | `COMPLETED (2026-12-07)` | Reject Linux zombie/dead processes via `/proc/{pid}/stat` in `session-entry` `is_process_alive` (`BUG-0065`) and restrict `keyring-secrets` fallback `ssh-agent` unlink/respawn to `ssh-add` exit `2` (`BUG-0066`) | `components/session-entry/src/ipc.rs`, `components/keyring-secrets/bin/{tycho-keyring-init,tycho-keyring-verify.sh}` |
| 62 | **STEP 3V** | `COMPLETED (2026-12-07)` | Fix `power-session` GTK 4 `connect_destroy` (`BUG-0067`) + post-dismissal action execution (`BUG-0068`) and add Performance / Balanced / Power-Saver profile switching (`powerprofilesctl` + ACPI `platform_profile` sysfs fallback, `OsdEvent::PowerProfile`, `--profile`) (`D9`) | `components/power-session/{README.md,src/{lib,actions,ui,main}.rs}` |
| 63 | **STEP 3W** | `COMPLETED (2026-12-07)` | Integrate `screenshot-capture` (`screenshot-capture.conf`, `tycho-capture` full/region/output/window screenshots over `grim`/`slurp` + `wl-copy` clipboard handoff & `wf-recorder` PipeWire recording lifecycle, README, and `--self-test` verifier) (`FEAT-0019`, `TASK-0016`) | `components/screenshot-capture/{README.md,config/screenshot-capture.conf,bin/tycho-capture,bin/tycho-capture-verify.sh}` |
| 64 | **STEP 3X** | `COMPLETED (2026-12-07)` | Integrate `removable-media` (`removable-media.conf`, headless `udiskie` daemon + systemd user unit, `tycho-removable-media-ctl` safe `udisksctl` mount/unmount/eject CLI, README, and `--self-test` verifier) (`FEAT-0018`, `TASK-0021`) | `components/removable-media/{README.md,config/removable-media.conf,systemd/tycho-removable-media.service,bin/tycho-removable-media-daemon,bin/tycho-removable-media-ctl,bin/tycho-removable-media-verify.sh}` |
| 65 | **STEP 3Y** | `COMPLETED (2026-12-07)` | Refine `audio-media` with gaming dynamic PipeWire clock rates (`44.1`/`48`/`88.2`/`96 kHz`, `min-quantum = 64`), `libspa-0.2-bluetooth` WirePlumber 0.5 headset codec drop-in, low-latency ALSA quantum alignment, README, and `--self-test` verifier (`D9`) | `components/audio-media/{README.md,config/{pipewire-tycho.conf,wireplumber-bluetooth-tycho.conf,wireplumber-tycho.conf},bin/tycho-audio-verify.sh}` |
| 66 | **STEP 3Z** | `COMPLETED (2026-12-07)` | Scaffold `.rocket/` + `components/{network,sharing,tycho-files}` manifests/READMEs and adopt `parent_id = "desktop"` + matching `kind = "contains"` hierarchy across all 24 child components in `.rocket/project.toml` (`D7`, `D8`, `D10`, `D11`) | `.rocket/project.toml`, `.rocket/components/*.toml` (24 children), `components/{network,sharing,tycho-files}/{nebulous.component.toml,README.md}` |
| 67 | **STEP 3AA** | `COMPLETED (2026-12-07)` | Route `power-session` sysfs profile reads/writes through `ActionRunner` so `--key power-profile-cycle --dry-run` never mutates files (`BUG-0072`), and drain `GMainContext` + call `gdk::Display::sync()` before deferred GTK 4 menu actions (`BUG-0075`) | `components/power-session/src/{actions,main,ui}.rs` |
| 68 | **STEP 3AB** | `COMPLETED (2026-12-07)` | Fix `session-entry` `is_process_alive` `EPERM` handling under Linux `/proc` `hidepid=2` (`BUG-0076`), preserve PID file & exit `1` in `screenshot-capture` `record stop` when recorder survives `SIGINT` timeout (`BUG-0073`), and allow `:`/`+` in `removable-media` `validate_block_dev` for `/dev/disk/by-id/` & `/dev/disk/by-path/` (`BUG-0074`) | `components/session-entry/src/ipc.rs`, `components/screenshot-capture/bin/{tycho-capture,tycho-capture-verify.sh}`, `components/removable-media/bin/{tycho-removable-media-ctl,tycho-removable-media-verify.sh}` |
| 69 | **STEP 3AC** | `COMPLETED (2026-12-07)` | Implement `wp-tearing-control-v1` Wayland protocol (`TearingControlManagerState`, `TearingHint`, double-buffered commit/destroy, `TearingControlExists` protocol error) and fullscreen/session-lock-gated tearing eligibility (`evaluate_tearing_active`, `should_tear_next_frame`) in `tycho-compositor` (`D9`) | `components/tycho-compositor/src/{tearing,lib,state,shell}.rs` |
| 70 | **STEP 3AD** | `COMPLETED (2026-12-07)` | Add `VrrMode`, `VrrSupportState`, `allow_tearing`, and `outputs.toml` parser (`load_output_profiles_from_str`, `load_output_profiles_file`) in `output_config.rs`, extend `OutputInfo` (`#[serde(default)]`) + session-lock-gated `IpcCommand::{SetOutputVrr, SetOutputTearing}` in `ipc.rs`, and update `drm_backend.rs` profile test literal (`D9`) | `components/tycho-compositor/{Cargo.toml,Cargo.lock,src/{lib,output_config,ipc,drm_backend}.rs}` |
| 71 | **STEP 3AE** | `COMPLETED (2026-12-07)` | Wire DRM/KMS per-output Adaptive Sync detection (`vrr_supported`/`use_vrr`), `resolve_target_vrr_enabled`, async-flip driver capability probing (`AtomicASyncPageFlip`/`ASyncPageFlip`), `--outputs-config <PATH>` CLI loading across backends, and live IPC VRR/tearing state sync in `tycho-compositor` (`D9`) | `components/tycho-compositor/src/{state,drm_backend,main}.rs` |
| 72 | **STEP 3AF** | `COMPLETED (2026-12-07)` | Align `display-wallpaper` `config/outputs.toml`, `tycho-display-wallpaper-verify.sh`, `display-wallpaper/README.md`, and `tycho-compositor/README.md` with VRR (`vrr`) and `allow_tearing` output schema, `--outputs-config`, and `wp-tearing-control-v1` / IPC docs (`D9`) | `components/display-wallpaper/{config/outputs.toml,bin/tycho-display-wallpaper-verify.sh,README.md}`, `components/tycho-compositor/README.md` |
| 73 | **STEP 4A** | `COMPLETED (2026-12-08)` | Latch DRM VRR `use_vrr()` attempts on `ActiveScanout` to eliminate failing ioctl/warn spam (`BUG-0079`) and broadcast `IpcEvent::OutputsChanged` in `poll_ipc()` whenever `tearing_active` transitions (`BUG-0080`) | `components/tycho-compositor/src/{drm_backend,state}.rs` |
| 74 | **STEP 4B** | `COMPLETED (2026-12-08)` | Implement standalone `components/network` core crate (`tycho-network` lib + `tycho-network-ctl` CLI): swappable `NetworkBackend` trait, Debian `systemd-networkd` + `iwd` backend, `bluetui`/`bluez` Bluetooth status & slot launcher, and versioned JSON `NetworkSnapshot` (`D7`) | `components/network/{Cargo.toml,Cargo.lock,src/{lib,backend,main}.rs}` |
| 75 | **STEP 4C** | `COMPLETED (2026-12-08)` | Add WireGuard (`.conf` via `wg-quick@`) & OpenVPN (`.ovpn` via `openvpn-client@`) manual entry + config-file upload ingestion, privileged Rust Polkit helper (`tycho-network-helper`), Polkit policy XML, CLI `vpn` subcommands, and README to `components/network` (`D7`) | `components/network/{Cargo.toml,Cargo.lock,src/{vpn,lib,main}.rs,src/bin/tycho-network-helper.rs,polkit/org.tycho.network.policy,README.md}` |
| 76 | **STEP 4D** | `COMPLETED (2026-12-08)` | Implement standalone `components/sharing` core crate (`tycho-sharing` lib + `tycho-sharing-ctl` CLI): declarative `sharing.toml` schema/validator, deterministic Samba `tycho-shares.conf` & mDNS renderers, pluggable `wayvnc`/FTP slots, and versioned JSON `SharingSnapshot` (`D8`) | `components/sharing/{Cargo.toml,Cargo.lock,src/{lib,config,main}.rs}` |
| 77 | **STEP 4E** | `COMPLETED (2026-12-08)` | Add user-confirmed `ufw` firewall planner (`ConfirmationRequired` gate), privileged Rust Polkit helper (`tycho-sharing-helper`), Polkit policy XML, default `config/sharing.toml`, CLI `firewall`/`service`/`apply-smb` subcommands, and README to `components/sharing` (`D8`) | `components/sharing/{Cargo.toml,Cargo.lock,src/{firewall,lib,main}.rs,src/bin/tycho-sharing-helper.rs,polkit/org.tycho.sharing.policy,config/sharing.toml,README.md}` |
| 78 | **STEP 4F** | `COMPLETED (2026-12-08)` | Harden `validate_openvpn_conf` (reject quoted/escaped directive tokens, block `config`/file-write/management/chroot/env directives, validate `<connection>` blocks & restrict opaque inline tags) and add IPv6 `[addr]:port` endpoint validation in `render_wireguard_manual_config` (`BUG-0085`, `BUG-0089`) | `components/network/src/{vpn,lib}.rs`, `components/network/README.md` |
| 79 | **STEP 4G** | `COMPLETED (2026-12-08)` | Add read-only `list` subcommand to `tycho-network-helper` (sorted profile stems JSON only, hardcoded dirs) and wire `tycho-network-ctl vpn list` to fall back to `pkexec /usr/libexec/tycho-network-helper list` on `PermissionDenied` (`EACCES`) against `0o700` VPN dirs (`BUG-0086`) | `components/network/src/{vpn,lib,main}.rs`, `components/network/src/bin/tycho-network-helper.rs`, `components/network/README.md` |
| 80 | **STEP 4H** | `COMPLETED (2026-12-08)` | Make `SystemdIwdBackend::snapshot()` iterate all `wlan` links (preferring connected / `routable` / `carrier` interface) and degrade non-fatal Wi-Fi (`iwd`) and Bluetooth (`bluetoothctl`/`bluetoothd`) failures to `active_ssid: None` / offline `BluetoothStatus` (`BUG-0090`) | `components/network/src/backend.rs` |
| 81 | **STEP 4I** | `COMPLETED (2026-12-08)` | Harden `sharing` SMB share validation against Debian merged-usr symlinks (`/bin`, `/sbin`, `/lib`, `/lib64`), `/run`, Samba `\` line-continuation in `path`/`comment`, and trailing-space share names / deduplication collisions (`BUG-0091`) | `components/sharing/src/config.rs` |
| 82 | **STEP 4J** | `COMPLETED (2026-12-08)` | Add `set-mdns <on\|off>` CLI subcommand to `tycho-sharing-ctl` and canonicalize Debian `ssh.service` (accepting `sshd.service` as compatibility alias) across `ALLOWED_SHARING_UNITS`, `SharingManager::snapshot()`, `control_sharing_service()`, CLI, and README (`BUG-0087`, `BUG-0088`) | `components/sharing/src/{lib,firewall,main}.rs`, `components/sharing/README.md` |
| 83 | **STEP 4K** | `COMPLETED (2026-12-08)` | Fix OpenVPN inline-tag parser differential (ASCII-only whitespace trimming/tokenization, exact lowercase `<tag>`/`</tag>` matching, reject nested `<...>` inside opaque blocks) and block `genkey`, `memstats`, `ifconfig-pool-persist` in `components/network/src/vpn.rs` (`BUG-0097`) | `components/network/src/vpn.rs` |
| 84 | **STEP 4L** | `COMPLETED (2026-12-08)` | Implement standalone `components/tycho-control` core (`SlotRegistry` with all canonical shell/session/app/TUI slots, `user.d/`-preserving atomic `compile_configs` for `slots.toml`/`outputs.toml`/`input.conf`, and `load_effective_slots` overlay) (`FEAT-0025`, `FEAT-0026`, `TASK-0025`) | `components/tycho-control/{Cargo.toml,Cargo.lock}`, `components/tycho-control/src/{lib,slots,compiler}.rs` |
| 85 | **STEP 4M** | `COMPLETED (2026-12-08)` | Add `tycho-control` process-isolated subsystem bridge (`ControlBackend` + `SystemControlBackend` over `TYCHO_COMPOSITOR_SOCK`, `tycho-audio-ctl`, `tycho-power-session`, `tycho-input-apply`, `tycho-network-ctl`, `tycho-sharing-ctl` with graceful degradation & firewall confirmation gate), `tycho-control` CLI, and README (`FEAT-0025`, `FEAT-0026`, `TASK-0025`) | `components/tycho-control/{Cargo.toml,Cargo.lock,README.md}`, `components/tycho-control/src/{lib,bridge,main}.rs` |
| 86 | **STEP 4N** | `COMPLETED (2026-12-08)` | Implement `tycho-control` dual settings UI: `ratatui` Control Deck (`tui.rs`, 7 tabs, key/narrow/long-text tests) and feature-gated GTK 4 settings app (`gui.rs`, `sway-settings` port with `StackTransitionType::None` zero animations across all 7 pages) wired to `tycho-control tui\|gui` (`FEAT-0026`, `TASK-0025`) | `components/tycho-control/{Cargo.toml,Cargo.lock,README.md}`, `components/tycho-control/src/{lib,tui,gui,main}.rs` |
| 87 | **STEP 4O** | `COMPLETED (2026-12-08)` | Implement `components/tui-suite` pinned Phase 4 app & TUI companion slots (`rio`, Debian `chromium` Wayland flags + hardening policy, `btop`, `bluetui`, temporary `file_manager` slot, `tycho-slot-launch`, `--self-test`) and align `desktop-compat` `tycho-mimeapps.list` to `chromium.desktop` primary (`FEAT-0022`, `TASK-0008`) | `components/tui-suite/{README.md,config/{slots.toml,chromium-flags.conf,chromium-policy.json},bin/{tycho-slot-launch,tycho-tui-suite-verify.sh}}`, `components/desktop-compat/{config/tycho-mimeapps.list,bin/tycho-desktop-compat-verify.sh,README.md}` |
| 88 | **STEP 4P** | `COMPLETED (2026-12-08)` | Reject ASCII control characters outside `\t`/`\n`/`\r` (closing VT `0x0b` / FF `0x0c` opaque-tag bypass) in `components/network/src/vpn.rs` (`BUG-0101`) | `components/network/src/vpn.rs` |
| 89 | **STEP 4Q** | `COMPLETED (2026-12-08)` | Scrub all 13 inherited `TYCHO_*` input env vars in `SystemControlBackend::apply_input_config` (`BUG-0102`) and harden `tycho-control` CLI `slots set` (`<CMD>` flag rejection, scoped `-h`/`--help` parsing) (`BUG-0110`) | `components/tycho-control/src/{bridge,main}.rs` |
| 90 | **STEP 4R** | `COMPLETED (2026-12-08)` | Fix `tycho-control` TUI narrow tab bar (`60x18` header row assertion) & row-scoped dispatch/degraded `Power`/tab-switch firewall reset (`BUG-0108`, `BUG-0109`), and fix GTK 4 tearing/Audio/Power labels, `Switch` error sync, non-blocking worker dispatch & exit-code propagation (`BUG-0105`, `BUG-0106`, `BUG-0107`, closes `FEAT-0026`, `TASK-0025`) | `components/tycho-control/src/{tui,gui}.rs` |
| 91 | **STEP 4S** | `COMPLETED (2026-12-08)` | Fix `tycho-slot-launch` to parse configured `args = [...]` & `[slots.<id>.env]` (`BUG-0103`) and layer `user.d/*.toml` -> user `slots.toml` -> `/etc/tycho/` -> fallback (`BUG-0104`), with `--self-test` & README updates (closes `FEAT-0022`, `TASK-0008`) | `components/tui-suite/{bin/tycho-slot-launch,bin/tycho-tui-suite-verify.sh,README.md}` |
| 92 | **STEP 4T** | `COMPLETED (2026-12-08)` | Implement standalone `components/bar` core crate (`tycho-bar` lib: `BarConfig`, `BarSnapshot`, `tycho-compositor` IPC + audio/network/power/slot bridge, narrow/long-text formatting, and built-in D-Bus `org.kde.StatusNotifierWatcher` / SNI registry via `zbus`) (`FEAT-0002`, `TASK-0001`) | `components/bar/{Cargo.toml,Cargo.lock,src/lib.rs,src/sni.rs}` |
| 93 | **STEP 4U** | `COMPLETED (2026-12-08)` | Add `components/bar` GTK 4 `gtk4-layer-shell` exclusive-zone panel UI (workspaces, clock, SNI tray, quick-access Network/`bluetui`/Audio/Power/`btop`/Settings/Power-Menu controls, zero animations, non-blocking refresh), `tycho-bar` CLI (`--status`/`--dry-run`), and README (`FEAT-0002`, `TASK-0001`) | `components/bar/{Cargo.toml,src/lib.rs,src/ui.rs,src/main.rs,README.md}` |
| 94 | **STEP 4V** | `COMPLETED (2026-12-08)` | Implement standalone `components/launcher` core crate (`tycho-launcher` lib: `sway-apps-menu` XDG `.desktop` parser ported to `$XDG_CURRENT_DESKTOP`, layered `slots.toml`/`user.d/` loader, `SpotlightItem` ranked search + `>` Run mode + Tycho-native builtin actions, and hardened `0o600` toggle socket) (`FEAT-0011`, `TASK-0004`) | `components/launcher/{Cargo.toml,Cargo.lock,src/lib.rs,src/desktop.rs,src/spotlight.rs}` |
| 95 | **STEP 4W** | `COMPLETED (2026-12-08)` | Add `components/launcher` GTK 4 `gtk4-layer-shell` App Menu & `--spotlight` UI (zero animations, `KeyboardMode::Exclusive`, `Escape`/`Ctrl+F`/`/`/focus-out/toggle dismissal, deferred post-close launch), `tycho-launcher` CLI (`--spotlight`/`--list-apps`/`--search`/`--dry-run`), and README (`FEAT-0011`, `TASK-0004`) | `components/launcher/{Cargo.toml,src/lib.rs,src/ui.rs,src/main.rs,README.md}` |
| 96 | **STEP 4X** | `COMPLETED (2026-12-08)` | Implement standalone `components/notifications` daemon (`tycho-notifications`: D-Bus `org.freedesktop.Notifications` via `zbus`, urgency/replacement/expiration/DND store, `0o600` control socket, zero-animation GTK 4 `gtk4-layer-shell` notification stack, CLI, and README) (`FEAT-0013`) | `components/notifications/{Cargo.toml,Cargo.lock,src/lib.rs,src/ui.rs,src/main.rs,README.md}` |
| 97 | **STEP 4Y** | `COMPLETED (2026-12-08)` | Implement standalone `components/osd` transient overlay daemon (`tycho-osd`: `OsdEnvelope` v1 JSON over `0o600` Unix socket + stdin, `tycho-compositor` IPC `CapsLock` subscription, auto-hide state machine, zero-animation GTK 4 `gtk4-layer-shell` `Layer::Overlay` pill, CLI, and README) (`FEAT-0014`) | `components/osd/{Cargo.toml,Cargo.lock,src/lib.rs,src/ui.rs,src/main.rs,README.md}` |
| 98 | **STEP 4Z** | `COMPLETED (2026-12-08)` | Harden `components/bar`: register local `StatusNotifierHost` on watcher start (`BUG-0117`), fetch SNI item D-Bus metadata, wire tray click `Activate`, emit `StatusNotifierItemUnregistered` & keep watcher alive (`BUG-0118`), pass live bar width to `format_bar_summary` & remove duplicate `BT` suffix (`BUG-0120`), and validate/safely format strftime `clock_format` (`BUG-0121`) (`FEAT-0002`, `TASK-0001`) | `components/bar/src/{lib,sni,ui}.rs` |
| 99 | **STEP 4AA** | `COMPLETED (2026-12-08)` | Harden `components/launcher`: sync `list_box` row selection with `AppMenuState`/Spotlight index & auto-scroll viewport on `Up`/`Down` (`BUG-0122`), let focused category/footer `gtk4::Button` handle `Return` in App Menu (`BUG-0123`), and load absolute file-path `.desktop` `Icon=` via `from_file` (`BUG-0124`) (`FEAT-0011`, `TASK-0004`) | `components/launcher/src/ui.rs` |
| 100 | **STEP 4AB** | `COMPLETED (2026-12-08)` | Harden `components/notifications`: separate `MAX_CONTROL_RESPONSE_BYTES` (512 KiB) for 50-entry `ControlRequest::History` (`BUG-0125`), wrap multi-action buttons in `gtk4::FlowBox` within `320px` (`BUG-0126`), render `app_icon` to match `"icon-static"` (`BUG-0127`), and fix `--notify-test` flag greediness + add binary CLI tests (`BUG-0128`) (`FEAT-0013`) | `components/notifications/src/{lib,ui,main}.rs` |
| 101 | **STEP 4AC** | `COMPLETED (2026-12-08)` | Harden `components/osd`: add bounded exponential reconnect backoff on compositor IPC EOF/write/read/frame errors (`BUG-0119`) and add binary CLI parser tests + `--send`/`--once` conflict rejection (`BUG-0128`) (`FEAT-0014`) | `components/osd/src/{ui,main}.rs` |
| 102 | **STEP 5A** | `COMPLETED (2026-12-08)` | Implement standalone `components/tycho-files` async filesystem core (`FilesConfig`, `tokio::fs` concurrent directory & 3-column Miller indexer, generation-cancelled `IndexWorker`, recursive copy/move with conflict policies, FreeDesktop.org Trash + restore, cycle-safe two-phase bulk rename, `.tar`/`.tar.gz`/`.zip` archive inspection, and `/proc/mounts` `udisks2` mount discovery + `tycho-removable-media-ctl` runner) (`D10`) | `components/tycho-files/{Cargo.toml,Cargo.lock,src/{lib,fs_core,ops}.rs}` |
| 103 | **STEP 5B** | `COMPLETED (2026-12-08)` | Implement `components/tycho-files` preview engine (Kitty Graphics Protocol APC encoder + `rio` capability detection), `ratatui` 3-column Miller TUI with full keyboard & mouse parity + `60x18` narrow fallback, `tycho-files` CLI (`--chooser-file`, `--list-json`, `--inspect`, `--dry-run`), and README (`D10`) | `components/tycho-files/{Cargo.toml,Cargo.lock,src/{lib,preview,tui,main}.rs,README.md}` |
| 104 | **STEP 5C** | `COMPLETED (2026-12-08)` | Switch default `file_manager` slot from temporary `yazi` to `tycho-files` across `tycho-control`, `tui-suite`, and `launcher` while preserving `slots.toml`/`user.d/` user overrides (`D10`) | `components/tycho-control/{src/slots.rs,README.md}`, `components/tui-suite/{config/slots.toml,bin/tycho-tui-suite-verify.sh,README.md}`, `components/launcher/src/{lib,spotlight}.rs` |
| 105 | **STEP 5D** | `COMPLETED (2026-12-08)` | Add opt-in pure-Rust Wayland `zwlr_layer_shell_v1` + `tiny-skia` SHM renderer prototype (`--features rust-ui`, `--backend <gtk4\|rust>`, `--benchmark-frames <N>`) to `components/osd` while keeping `default = ["gtk4-ui"]` zero-regression (`D2`) | `components/osd/{Cargo.toml,Cargo.lock,src/{lib,rust_ui,main}.rs}` |
| 106 | **STEP 5F** | `COMPLETED (2026-12-08)` | Harden `components/tycho-files` core & preview: `resolve_start_dir`, normalized `index_miller_columns`, bounded `inspect_tar_reader`, non-regular special-file/FIFO preview guard, and `is_virtual_filesystem`/`prioritize_mounts_for_ui` (`BUG-0142`, `BUG-0145`, `BUG-0147`, `TASK-0150`) | `components/tycho-files/src/{fs_core,ops,preview}.rs` |
| 107 | **STEP 5G** | `COMPLETED (2026-12-08)` | Harden `components/tycho-files` TUI & CLI: relative starting path resolution, `ConfirmDelete { targets }` snapshot & modal mouse isolation, `IndexWorker` generation filter, async-only directory preview, Kitty Graphics resize sync, and removable-only eject (`BUG-0142`–`BUG-0147`, `TASK-0150`) | `components/tycho-files/src/{tui,main}.rs` |
| 108 | **STEP 5H** | `COMPLETED (2026-12-08)` | Fix `components/osd` pure-Rust `render_osd_pill_argb8888` `value_label` horizontal budget so short titles yield unused space and add pixel-column non-clipping regression tests (`BUG-0148`, `TASK-0150`) | `components/osd/src/rust_ui.rs` |
| 109 | **STEP 5I** | `COMPLETED (2026-12-08)` | Restage deferred `STEP 5E`: run empirical offline measurements (`gtk4-ui` vs. `rust-ui`), author `docs/baselines/phase5a-rust-ui-eval.md`, and update `components/osd/README.md` (`TASK-0148`, `TASK-0149`, `D2`) | `docs/baselines/phase5a-rust-ui-eval.md`, `components/osd/README.md` |
| 110 | **STEP 5J** | `COMPLETED (2026-12-09)` | Fix Phase 5A.1 `tycho-files` regressions: propagate `preview_error` on `MillerSnapshot` to stop unreadable-directory infinite `IndexWorker` reindex loops & restore `PreviewContent::Error` (`BUG-0154`), and retain network (`cifs`/`nfs`/`fuse.sshfs`), `zfs`/`virtiofs`, and `overlay` `/` mounts in `prioritize_mounts_for_ui` (`BUG-0155`) | `components/tycho-files/src/{fs_core,tui,ops}.rs` |
| 111 | **STEP 5K** | `COMPLETED (2026-12-09)` | Reconcile `.rocket/components/*.md` cards to active D1–D12 architecture: remove 5 orphaned retired cards, populate 8 empty cards, and update all 17 active cards with zero retired/placeholder references (`TASK-0034`) | `.rocket/components/*.md` |
| 112 | **STEP 5L** | `COMPLETED (2026-12-09)` | Harden `scripts/measure-baseline.sh` with malformed/missing `--meminfo` validation & expanded `--self-test` (`TASK-0035`), replace hardcoded `/srv/devshare/Project-Tycho` in `README.md` (`TASK-0045`), and document v1.0 components + resolved `TASK-0023`/`TASK-0024` decisions | `scripts/measure-baseline.sh`, `README.md` |
| 113 | **STEP 5M** | `COMPLETED (2026-12-09)` | Add declarative `NovOS` `amd64`+`arm64` release manifest (`packaging/novos-manifest.toml` covering all 13 Rust crates, 14 binaries, install assets, and 12 verify scripts) and zero-Python `scripts/verify-release.sh` release gate (`FEAT-0006`, `TASK-0003`, `D5`) | `packaging/novos-manifest.toml`, `scripts/verify-release.sh` |
| 114 | **[USER] 5N** | `COMPLETED (PARTIAL, 2026-12-09)` | Ran `rktb --path . push` (`FEAT-0029`/`0030`/`0031`) and captured raw stock COSMIC RAM/VRAM baseline (`TASK-0022`); final full `--check-rust` gate & `v1.0.0-rc1` tag carried to `[USER] 5R` after Phase 5B.1 fixes | `docs/baselines/phase0-ram-vram.md`, `.rocket/components/*.toml`, `.tracker/` |
| 115 | **STEP 5O** | `COMPLETED (2026-12-09)` | Fix `BUG-0159`: ship POSIX `sh` Debian Chromium drop-in (`components/tui-suite/config/chromium-wayland.sh` exporting `CHROMIUM_FLAGS`), remap `chromium-flags.conf` -> `/etc/tycho/chromium-flags.conf` & map `chromium-wayland.sh` -> `/etc/chromium.d/tycho-wayland` in `packaging/novos-manifest.toml`, verify `sh -n` + `sh -eu` sourcing in `tycho-tui-suite-verify.sh`, and update `components/tui-suite/README.md` | `components/tui-suite/config/chromium-wayland.sh`, `components/tui-suite/bin/tycho-tui-suite-verify.sh`, `packaging/novos-manifest.toml`, `components/tui-suite/README.md` |
| 116 | **STEP 5P** | `COMPLETED (2026-12-09)` | Fix `BUG-0160`: add `"fuse.portal"`, `"fuse.gvfsd-fuse"`, and `"nfsd"` to `is_virtual_filesystem` in `components/tycho-files/src/ops.rs` so live Wayland portal/GVFS/nfsd pseudo-mounts do not leak into `prioritize_mounts_for_ui`, with unit tests | `components/tycho-files/src/ops.rs` |
| 117 | **STEP 5Q** | `COMPLETED (2026-12-09)` | Reconcile `docs/baselines/phase0-ram-vram.md` `## 1. Test Matrix` and `## 3. Takeaways & Budget Thresholds` from the committed `2026-12-09` stock COSMIC raw captures, removing stale `TBD`/`Deferred` placeholders while preserving `## 4. Raw Captures` verbatim | `docs/baselines/phase0-ram-vram.md` |
| 118 | **[USER] 5R** | `COMPLETED (PARTIAL, 2026-12-09)` | Verified `(cd components/tycho-compositor && cargo test --all-features)` and `(cd components/osd && cargo test --all-features)`; `--check-scripts` blocked on pre-existing `tycho-greeter-verify.sh` race (`BUG-0163`), so final release gate & `v1.0.0-rc1` tag carried to `[USER] 5T` after `STEP 5S` | `packaging/novos-manifest.toml`, `.tracker/` |
| 119 | **STEP 5S** | `COMPLETED (2026-12-09)` | Fix `BUG-0163`: eliminate `mock_cli_comp` startup/`SIGTERM` PID-recording race in `components/greeter/bin/tycho-greeter-verify.sh` test 5a via atomic PID write and bounded poll loop | `components/greeter/bin/tycho-greeter-verify.sh` |
| 120 | **[USER] 5T** | `COMPLETED (2026-12-09)` | Cut `v1.0.0-rc1` tag (`aab0a13`) and closed Phase 5B.2 (`BUG-0163`, `FEAT-0006`, `TASK-0003`); subsequent pre-release audit filed 50 confirmed findings (`BUG-0164`–`BUG-0197`, `TASK-0163`–`TASK-0178`) driving Phases 5C–5I toward `v1.0.0-rc2` | `packaging/novos-manifest.toml`, `.tracker/` |

### Future phases

- **Phase 5C — Compositor Core Usability, Input & DRM/KMS Hardening (`Carbon` dedicated phase / standalone execution — no mid-phase Orrery agent swap per D18; Nebulous stage: `post_production`):**
  - **Goal:** Eliminate all critical/high single-seat compositor and tiler usability defects — 16:9 zone presets, focus primitives, physical pointer scroll and DRM cursor visibility, full tiling-WM keyboard actions + keybind config, `input-config` runtime wiring, real DRM async pageflip tearing, compositor protocol/state gaps, and 62.5 Hz IPC idle polling (`BUG-0167`, `TASK-0164`, `BUG-0171`, `BUG-0172`, `TASK-0165`, `BUG-0173`, `BUG-0174`, `BUG-0175`, `TASK-0167`; pairs with backlog `BUG-0018`).
  - **Done looks like:** `tycho-compositor` renders a live cursor on DRM/KMS, scrolls on physical mice/touchpads, executes full keyboard WM workflows from user-configurable keybinds, applies `input-config` keyboard/libinput settings live, issues real DRM async pageflips when tearing is active, tiles 16:9 zone presets cleanly, and sleeps idle via `calloop` FD IPC without 62.5 Hz wakeups.
  - **Step titles:**
    1. Fix `tycho-tiler` `6x6` `Standard16x9` `ZonePreset::rects()` (`BUG-0167`, pairs with `BUG-0018`) and add directional/cycle focus primitives (`focus_direction`, `focus_next`), `unbond`, and `Slid`-only settle alignment (`TASK-0164`)
    2. Wire physical `PointerAxis` scrolling on DRM/KMS & `winit` + relative `PointerMotion` on `winit` (`BUG-0171`) and implement DRM/KMS pointer cursor tracking & rendering (`BUG-0172`)
    3. Add core tiling-WM keyboard actions (focus cycle/directional, `send_close` + IPC, move-to-workspace, `ApplyZonePreset`, app/launcher/lock/screenshot/media hotkeys) and user keybind config parser (`TASK-0165`)
    4. Wire `input-config` (`TYCHO_KB_*` repeat delay/rate, `libinput` `TYCHO_POINTER_*`/`TYCHO_TOUCHPAD_*` device config, and runtime IPC reload) in `tycho-compositor` (`BUG-0173`)
    5. Implement real DRM async pageflip path for `wp-tearing-control-v1` instead of telemetry-only synchronous flips (`BUG-0174`)
    6. Fix compositor protocol/state gaps (stale `floating_drag`, `EdgeBond` resize wiring, `XdgShellHandler::grab`, headless frame callbacks, `dmabuf_imported` validation, XWayland sandbox test guard) (`BUG-0175`) and replace 62.5 Hz `IpcServer` polling with a `calloop` FD source + hoisted z-order recomputation (`TASK-0167`)

- **Phase 5D — Compositor Multi-Output Runtime, DPMS, IME & Output Management (`Carbon` dedicated phase / standalone execution — no mid-phase Orrery agent swap per D18; Nebulous stage: `post_production`):**
  - **Goal:** Upgrade `tycho-compositor` from single-output `"tycho-0"` to full multi-output DRM/runtime management with `/etc/tycho/outputs.toml` auto-load, and implement the DPMS, IME, and output-management Wayland protocols required by `lock-idle`, `input-config`, and `display-wallpaper` (`TASK-0166`; pairs with backlog `BUG-0082`).
  - **Done looks like:** Multiple physical monitors arrange and hotplug cleanly from auto-loaded `/etc/tycho/outputs.toml`, `zwlr_output_power_management_v1` toggles display power for `lock-idle`, `zwp_text_input_v3` bridges IME clients, and `zwlr_output_manager_v1` exposes runtime output configuration.
  - **Step titles:**
    1. Auto-load `/etc/tycho/outputs.toml` and wire multi-output DRM/KMS + `Space` runtime honoring `arrange_outputs()` and per-connector hotplug/disconnect profiles (`TASK-0166`, pairs with `BUG-0082`)
    2. Implement `zwlr_output_power_management_v1` (DPMS) in `tycho-compositor` (`TASK-0166`)
    3. Implement `zwp_text_input_v3` (Wayland IME) in `tycho-compositor` (`TASK-0166`)
    4. Implement `zwlr_output_manager_v1` (`wlr-output-management`) in `tycho-compositor` (`TASK-0166`)

- **Phase 5E — Session Autostart, Slot Parity & Shell Chrome Part 1 (`tui-suite`, `bar`, `launcher`, `session-entry`) (`Neon High` / `Neon Medium`; Nebulous stage: `post_production`):**
  - **Goal:** Fix live wire/autostart/slot failures in `tui-suite`, `bar`, `launcher`, and `session-entry` so a freshly booted session starts all shell & plumbing services, switches workspaces cleanly, launches every default slot, and provides `--dmenu` for `clipboard` (`BUG-0164`, `BUG-0165`, `TASK-0163`, `BUG-0166`, `BUG-0168`, `BUG-0169`, `BUG-0170`, `BUG-0176`, `TASK-0168`; pairs with backlog `BUG-0116`, `BUG-0129`, `BUG-0130`, `BUG-0137`, `BUG-0140`).
  - **Done looks like:** `/etc/tycho/slots.toml` matches all 17 `tycho-control` slots, `tycho-bar` clicks switch workspaces against real `GeometryCommits` JSON across all monitors with event-driven SNI updates and `tycho-bar.service`, `tycho-launcher` supports `--dmenu` + `/etc/tycho/launcher.toml` without arrow-key traps or launch silence, and `tycho-session` autostarts the full desktop with `--xwayland`, `--outputs-config`, `/etc/tycho/startup.toml`, and signal-safe teardown.
  - **Step titles:**
    1. Align `tui-suite` `/etc/tycho/slots.toml` to all 17 `tycho-control` default slots (fixing `bar` `"Apps"` exit `2`) and make `--in-terminal` exec flag configurable (`BUG-0166`, pairs with `BUG-0116`)
    2. Fix `bar` `SwitchWorkspace` `GeometryCommits` IPC deserialization & real compositor mock (`BUG-0164`), add `systemd/tycho-bar.service` + `/etc/tycho/bar.toml` auto-load (`TASK-0163`), and harden SNI (`IconPixmap`, `NewIcon`/`NewStatus`, `SecondaryActivate`/`ContextMenu`, hide `Passive`), multi-monitor layer-shell windows, and event-driven polling (`BUG-0165`)
    3. Harden `launcher` with `--dmenu` mode, `/etc/tycho/launcher.toml`, capture-phase arrow fix, visible launch error feedback, `.desktop` `TryExec`/escapes/`[Desktop Action]`, empty-state/bare `>` hint/frecency (`BUG-0176`), and deferred `.desktop` scan + incremental list updates + `Layer::Overlay` review (`TASK-0168`)
    4. Wire `session-entry` full `tycho-session.target` autostart, `tycho.desktop --xwayland`, `--outputs-config /etc/tycho/outputs.toml`, default `/etc/tycho/startup.toml` (`BUG-0168`), startup workspace-map sync + `SIGTERM`/`SIGHUP`/`SIGINT` teardown (`BUG-0169`), and `nebulous.component.toml` Rust-crate metadata fix (`BUG-0170`)

- **Phase 5F — Shell Chrome Part 2 (`notifications`, `osd`, `power-session`) & Live Event Wiring (`Neon High` / `Neon Medium`; Nebulous stage: `post_production`):**
  - **Goal:** Ship systemd/D-Bus activation for `notifications` and `osd`, wire live hardware-key/volume/brightness/media/power-profile/NumLock events end-to-end from `power-session` into `tycho-osd`, eliminate 4 Hz / 40 Hz idle spin timers, and protect destructive power actions (`TASK-0169`, `BUG-0177`, `TASK-0170`, `BUG-0178`, `BUG-0179`, `BUG-0180`; pairs with backlog `BUG-0069`, `BUG-0131`, `BUG-0141`).
  - **Done looks like:** `tycho-notifications` and `tycho-osd` auto-start cleanly in `tycho-session.target` with zero idle polling, `power-session` invokes `tycho-lock` by default, confirms suspend/reboot/poweroff, transmits `--key` OSD events to `tycho-osd.sock`, and switches `platform_profile` cleanly via privileged rule/helper.
  - **Step titles:**
    1. Add `systemd/tycho-notifications.service` + `org.freedesktop.Notifications` D-Bus activation (`TASK-0169`) and fix `connect_destroy`, `replaces_id` history dedupe, `--notify-test` leading-hyphen handling, `image-data`/`image-path`, `--history` CLI/drawer, and idle 4 Hz polling (`BUG-0177`)
    2. Add `systemd/tycho-osd.service` + wire live volume/brightness/media/power-profile/NumLock event sources (`TASK-0170`) and fix `main_loop.quit()`, event-driven wakeups (removing 40 Hz polling in GTK 4 & Rust backends), and `rust-ui` lowercase/icon rendering (`BUG-0178`)
    3. Fix `power-session` default `tycho-lock`, destructive action confirmation, `--key` -> `tycho-osd.sock` transmission (`BUG-0179`), privileged/udev `platform_profile` writes, default config auto-load, and dead key arms (`BUG-0180`)

- **Phase 5G — Settings (`tycho-control`), File Manager (`tycho-files`), Network & Sharing Hardening (`Neon High` / `Neon Medium`; Nebulous stage: `post_production`):**
  - **Goal:** Eliminate the critical `pkexec` root-prompt-on-startup defect in `network`/`tycho-control`, wire full interactive settings controls and off-thread refreshes across both `tycho-control` UIs, make `tycho-files` open regular files and expose full daily-driver ops asynchronously, and make `sharing` Samba/VNC/SSH/FTP management work end-to-end (`BUG-0183`, `BUG-0184`, `BUG-0181`, `TASK-0171`, `TASK-0172`, `BUG-0182`, `TASK-0173`, `BUG-0185`, `TASK-0174`; pairs with backlog `BUG-0092`, `BUG-0093`, `BUG-0095`, `BUG-0113`–`BUG-0115`, `BUG-0150`, `BUG-0156`).
  - **Done looks like:** Opening `tycho-control` never prompts for a root password, TUI and GTK 4 Settings cover all 7 domains without blocking the UI thread, `tycho-files` opens files via MIME/xdg-open with async previews and full mount/trash/file operations, and `sharing` configures active Samba/VNC/SSH/FTP daemons cleanly.
  - **Step titles:**
    1. Fix `network` unprivileged VPN listing (`BUG-0183` — eliminate `pkexec` prompt on `tycho-control` startup), graceful `networkctl` degradation, `reload-networkd` wiring, and `network_tui` alignment (`BUG-0184`, pairs with `BUG-0092`)
    2. Fix `tycho-control` `/etc/tycho/sharing.toml` fallback and `network_tui` slot binding (`BUG-0181`), parallelize `ControlBackend::snapshot()` & move blocking TUI calls off the event thread (`TASK-0172`), and wire dead backend methods + full Display/Input/Network/Sharing/Slots controls in `tui.rs` (`TASK-0171`)
    3. Wire full Display/Input/Network/Sharing/Slots controls, GUI Refresh, `CliCommand::Gui` `backend` forwarding, and `org.tycho.Control.desktop` in `tycho-control` (`TASK-0171`, pairs with `BUG-0113`–`BUG-0115`)
    4. Fix `tycho-files` `Enter`/`l`/`Right` file opening (`xdg-open`/MIME), wire `mount_device`/`unmount_device`/`restore_trashed_item`, add `tycho-files.desktop` (`BUG-0182`), move `refresh_preview` off the UI thread, and add `mkdir`/`touch`/archive-extract/sort-dir/`R`/path-jump/`?` help overlay (`TASK-0173`, pairs with `BUG-0150`, `BUG-0156`)
    5. Fix `sharing` `/etc/samba/smb.conf` include + `smbd` reload and add `wayvnc.service` unit + lifecycle (`BUG-0185`), wire `sshd`/`vsftpd` daemon config generation, add `smbpasswd` helper, and parallelize `snapshot()` (`TASK-0174`, pairs with `BUG-0093`, `BUG-0095`)

- **Phase 5H — Plumbing Integration Hardening (`Neon High` / `Neon Medium`; Nebulous stage: `post_production`):**
  - **Goal:** Wire all 11 session/plumbing components cleanly onto the completed compositor protocols, `launcher --dmenu`, `tycho-files.desktop`, and Debian defaults (`BUG-0186`, `BUG-0187`, `BUG-0188`, `BUG-0189`, `BUG-0190`, `BUG-0191`, `BUG-0192`, `BUG-0193`, `BUG-0194`, `TASK-0175`, `TASK-0176`; pairs with backlog `BUG-0064`).
  - **Done looks like:** Default `outputs.toml` has no hardcoded `DP-1 5120x1440` hardware stanza and live wallpaper tracks per-output hotplug; MIME defaults open `tycho-files.desktop` without breaking `libadwaita`; `clipboard pick`, `lock-idle` dark theme + DPMS + `Meta+L`, `screenshot-capture` window IPC + `Print` + toast, `removable-media` Debian `/media/$USER` mounts, `audio-media` socket ordering + sink switching + idle-suspend policy, `keyring-secrets`/`input-config`/`portals-polkit` supervision, and `greeter` ReGreet styling all work out-of-the-box.
  - **Step titles:**
    1. Fix `display-wallpaper` default `outputs.toml` & live per-output/hotplug watcher (`BUG-0186`) and `desktop-compat` `tycho-files.desktop` MIME defaults, `TYCHO_XWAYLAND_*` wiring, & `GTK_THEME` override (`BUG-0187`)
    2. Fix `input-config` `GTK_IM_MODULE` / `zwp_text_input_v3` alignment + supervised `fcitx5` service (`BUG-0188`), `clipboard` default `tycho-launcher --dmenu` picker + `--primary` watcher (`BUG-0189`), and `removable-media` + `tycho-files` Debian `/media/$USER` mount-root alignment (`BUG-0190`)
    3. Fix `lock-idle` dark `swaylock` theme + DPMS hooks + `Meta+L` (`BUG-0191`, pairs with `BUG-0064`) and `screenshot-capture` compositor window geometry IPC + sub-second filename collision guard + `Print` hotkey & toast (`BUG-0192`)
    4. Fix `audio-media` `pipewire.socket` ordering, sink/source/profile switching in `tycho-audio-ctl`, and WirePlumber idle-suspend policy (`TASK-0175`), plus `keyring-secrets` supervision (`BUG-0193`), `portals-polkit` agent failure/package alignment (`BUG-0194`), and `greeter` ReGreet theme/CSS & socket scan review (`TASK-0176`)

- **Phase 5I — Hardened Release Gate, NovOS Packaging, Metadata Reconciliation & `v1.0.0-rc2` Cut (`Neon High` / `Neon Medium` + `[USER]`; Nebulous stage: `post_production`):**
  - **Goal:** Eliminate the false-green release gate and incomplete `NovOS` packaging manifest, reconcile post-RC1 metadata/script drift, complete live hardware verification (`amd64` + `arm64`), and cut a clean `v1.0.0-rc2` release candidate (`BUG-0196`, `BUG-0195`, `BUG-0197`, `TASK-0178`, `TASK-0177`; pairs with backlog `BUG-0161`, `BUG-0162`).
  - **Stage transition / Release milestone (`v1.0.0-rc2` -> `v1.0.0` GA, remaining in `post_production`):** Exit criteria: (1) all 50 confirmed RC1 audit items closed; (2) hardened `scripts/verify-release.sh --check-manifest --check-scripts --check-rust` passes across all 13 Rust crates including `release_features = ["drm-kms", "xwayland"]` and `optional_features = ["rust-ui"]`, plus strict manifest, systemd `Wants=`/`WantedBy=`, and `slots.toml` parity checks; (3) `rktb --path . audit --strict` passes with zero errors, zero warnings, and zero stale `placeholder` flags; (4) `[USER]` live hardware baselines (`tycho-compositor` idle RAM/VRAM <= 150 MiB, DRM VRR/tearing, `arm64`) recorded in `docs/baselines/` and `NovOS` image consumption verified.
  - **Done looks like:** `v1.0.0-rc2` is tagged on a forensically verified tree with zero false-green gates, complete Debian/`NovOS` runtime deps and systemd unit enablement symlinks, and live hardware baseline proof.
  - **Step titles:**
    1. Complete `packaging/novos-manifest.toml` (`libdrm-dev`/`libdrm2`, `default_features = false`, `dbus-user-session`, full runtime packages for 11 integrated/slot components, `wants_symlinks` for `tycho-session.target.wants/`, and shell daemon units/configs/`.desktop` entries) (`BUG-0196`)
    2. Harden `scripts/verify-release.sh` to build/test `release_features` & `optional_features`, validate `package`/`binaries[].name`/duplicate targets/systemd wiring/cross-component `slots.toml` parity, and fix relative `--manifest` & single-quoted TOML parsing (`BUG-0195`, pairs with `BUG-0161`, `BUG-0162`)
    3. Fix `scripts/measure-baseline.sh` `RETURN` trap & `scripts/phased-step.sh` `~/.local/bin/neb` fallback (`BUG-0197`), and reconcile post-RC metadata drift (clear 16 stale `.rocket/components/*.toml` `placeholder` flags, sync `.tracker/project.toml` registry, update `README.md` caveats) (`TASK-0178`)
    4. `[USER]` Capture live hardware baselines (`tycho-compositor` idle RAM/VRAM <= 150 MiB, DRM VRR/tearing, `arm64`) in `docs/baselines/` (`TASK-0177`), run full hardened `scripts/verify-release.sh --check-manifest --check-scripts --check-rust`, verify `NovOS` `amd64`/`arm64` consumption, and cut `v1.0.0-rc2`

- **Phase 6 — Post-Stable Late Queue: Custom Terminal, Custom Browser & Optional Modules (`Carbon` / Future; Nebulous stage: `production`):**
  - **Stage transition (`post_production -> production`):** Re-open `production` only after Phase 5I cuts `v1.0.0-rc2` / `v1.0.0` GA and the core DE is established and stable on hardware.
  - **Goal:** Build custom replacements for the `terminal` and `browser` slots plus optional out-of-core modules without destabilizing the core DE.
  - **Done looks like:** Custom `alacritty_terminal`-based terminal with native Kitty Graphics Protocol, custom lightweight browser, and optional modules (VRAM/LLM governor, game hub) swap cleanly via `tycho-control` slots.
  - **Step titles:**
    1. Build custom Rust terminal emulator (`alacritty_terminal` core + GPU Wayland renderer + native Kitty Graphics Protocol) (`D12`)
    2. Research and build custom lightweight browser to replace `chromium` slot (`D12`)
    3. Stage optional out-of-core modules (compositor-agnostic VRAM/LLM governor, optional game hub) if within feature budget (`D2`, `D12`)

### Open Questions

*(None active — all Phase 1–6 architectural and RC1 -> RC2 remediation decisions D1–D18 resolved.)*

- **Resolved in Post-RC1 Project Plan (D13–D18):**
  - VPN listing (`BUG-0183`): `org.tycho.network.list-vpn` (`allow_active = yes`) + `--no-elevate` startup guard (`D13`).
  - `network_tui` slot (`BUG-0181`/`BUG-0184`): rebind to `tycho-control tui --tab network` (`D14`).
  - Removable media mount root (`BUG-0190`): default Debian `/media` (`/media/$USER`) while scanning both `/media` and `/run/media` (`D15`).
  - RC2 scope & stage: stay in `post_production` across Phases `5C`–`5I` covering all 50 confirmed audit items toward `v1.0.0-rc2` (`D16`).
  - WirePlumber idle-suspend (`TASK-0175`): `5s` default suspend timeout with opt-in `0` gaming/Performance override (`D17`).
  - `Carbon` phase isolation: Phases `5C` and `5D` run as dedicated whole-phase `Carbon` / standalone `Carbon` runs without mid-phase Orrery implementation-agent swaps (`D18`).

- **Resolved in Phase 1–3C Planning:**
  - `tycho-tiler` ↔ `tycho-compositor` boundary: direct pure-Rust library crate dependency (`path = "../tycho-tiler"`, zero root Cargo workspace); `CLAUDE.md` retired into self-contained `AGENTS.md`.
  - Adaptive lattice profiles: `32:9` (`5120×1440` primary, `12×6`, default `3×3`, min `2×2`), `21:9` (`12×6`, default `4×3`, min `2×2`), and `16:9`/`16:10` (`6×6`, default `3×3`, min `2×2`), with monotonic edge-consistent pixel seam rounding and 0-based map-order `StartupRule` matching.
  - Screencast & screenshot capture contract (Phase 2–3): standardize on `zwlr_screencopy_manager_v1` v3 (SHM + `linux_dmabuf`) + `zwp_linux_dmabuf_v1` inside `tycho-compositor` so Phase 3 `portals-polkit` pairs `xdg-desktop-portal-gtk` with off-the-shelf `xdg-desktop-portal-wlr` and `screenshot-capture` works directly with `grim`/standard wlr capture clients ("Integrate Before Inventing").
  - System tools & settings UI (D7–D12): `tycho-control` ships **both** GTK 4 (`sway-settings` port, zero animations) and `ratatui` Control Deck; `network` (`systemd-networkd`+`iwd`+WireGuard/OpenVPN+`bluetui`), `sharing` (`systemd-resolved`+`wsdd`+`wayvnc`+SSH/SFTP+optional pluggable `vsftpd` FTP/FTPS+SMB+confirmed `ufw`), and `tycho-files` (stripped Yazi-style Rust TUI + Kitty Graphics) live as replaceable components under `components/`; `notifications` builds a custom GTK 4 daemon (`org.freedesktop.Notifications`, avoiding external daemon repos); `rio`, Debian `chromium`, and `btop` are pinned Phase 4 slots; VRR/`wp-tearing-control-v1`, dynamic PipeWire clock rates, and power profiles are core gaming priorities; custom `alacritty_terminal`-based terminal and custom browser are queued in Phase 6 post-DE v1.0.

---

### STEP 0A: M2 Repository & Phased Onboarding (COMPLETED)

- **Goal:** Initialize `Project-Tycho` git repository, author project-specific governance docs, scaffold `tycho-control`, align `.rocket/` and `nebulous.component.toml` manifests with `TILER_SPEC.md` (draft 2) and `TUI_DESKTOP_SUMMARY.md`, deduplicate and sync `.tracker/` via `neb` CLI, and onboard `.orrery/` with `step_marker = "### STEP "`.
- **Outcome:** Completed on 2026-12-02; `### Up Next` remains empty pending Hydrogen `phase-plan` after **Spike S1** (`TASK-0026`).

---

### STEP 0B: Scaffold 5 New D1–D4 Components (Manifests & READMEs)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 0B: Create `.rocket/components/*.toml`, `components/*/nebulous.component.toml`, and `components/*/README.md` for `tycho-compositor`, `greeter`, `audio-media`, `notifications`, and `osd` so all 5 new D1–D4 components pass `rktb audit --strict`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - .rocket/components/tycho-compositor.toml (NEW)
  - .rocket/components/greeter.toml (NEW)
  - .rocket/components/audio-media.toml (NEW)
  - .rocket/components/notifications.toml (NEW)
  - .rocket/components/osd.toml (NEW)
  - components/tycho-compositor/nebulous.component.toml (NEW)
  - components/tycho-compositor/README.md (NEW)
  - components/greeter/nebulous.component.toml (NEW)
  - components/greeter/README.md (NEW)
  - components/audio-media/nebulous.component.toml (NEW)
  - components/audio-media/README.md (NEW)
  - components/notifications/nebulous.component.toml (NEW)
  - components/notifications/README.md (NEW)
  - components/osd/nebulous.component.toml (NEW)
  - components/osd/README.md (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:21-153 (D1-D6, Modular Component Catalog, Protocol Matrix, Dependency Matrix, Alignment Plan)
  - .rocket/components/tycho-tiler.toml:1-40 (schema reference for .rocket/components/*.toml)
  - components/tycho-tiler/nebulous.component.toml:1-20 (schema reference for nebulous.component.toml)
  - CLAUDE.md:14-41 (non-workspace isolation and architecture invariants)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.rocket/project.toml`, existing `.rocket/components/*.toml`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Do not create any root or component `Cargo.toml` in this step.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Register and document the 5 new D1–D4 architecture components (`tycho-compositor`, `greeter`, `audio-media`, `notifications`, `osd`) with matching `.rocket/` and `nebulous.component.toml` manifests and non-colliding board positions while leaving existing components untouched so `rktb audit --strict` remains green.

Contract & Behavior:
  1. Create each component's `.rocket/components/<id>.toml` (with `pushed = false` on every `[[features]]` entry, no `external_id`, and no `[[external_tasks]]`) and matching `components/<id>/nebulous.component.toml` (matching `id`, `name`, `relative_path`, `description`, `tech_stack`, `tags`, `flags`, `files`):
     - `tycho-compositor`: `kind = "service_core"`, `component_type = "rust_crate"`, `relative_path = "components/tycho-compositor"`, `position = { col = 1, row = 3 }`, `tech_stack = ["rust", "smithay", "wayland", "drm"]`, `tags = ["core", "compositor", "wayland", "smithay", "phase-1", "phase-2"]`, `files = ["docs/DE_ARCHITECTURE.md"]`, `flags = []`. Features: `tycho_compositor_f1` (minimal Smithay DRM/KMS + nested winit backend, `xdg-shell`, `wlr-layer-shell`, `tycho-tiler` instant-snap integration, Unix-socket IPC), `tycho_compositor_f2` (unified virtual input/seat, screencopy/image-copy-capture + DMA-BUF hooks, session-lock, idle-notify, data-control, optional XWayland).
     - `greeter`: `kind = "integration"`, `component_type = "custom"`, `relative_path = "components/greeter"`, `position = { col = 0, row = 2 }`, `tech_stack = ["rust", "gtk4", "pam", "wayland"]`, `tags = ["login", "greeter", "greetd", "regreet", "phase-3"]`, `files = []`, `flags = ["placeholder"]`. Feature: `greeter_f1` (decoupled `greetd` + `ReGreet` pre-login session with PAM handoff to `session-entry` and `keyring-secrets`).
     - `audio-media`: `kind = "service_core"`, `component_type = "custom"`, `relative_path = "components/audio-media"`, `position = { col = 3, row = 3 }`, `tech_stack = ["pipewire", "wireplumber", "dbus"]`, `tags = ["plumbing", "audio", "media", "pipewire", "phase-3"]`, `files = []`, `flags = ["placeholder"]`. Feature: `audio_media_f1` (PipeWire + WirePlumber user session routing, compat bridges, and volume/sink control contract).
     - `notifications`: `kind = "ui_view"`, `component_type = "ui_crate"`, `relative_path = "components/notifications"`, `position = { col = 3, row = 1 }`, `tech_stack = ["rust", "gtk4", "dbus", "wayland"]`, `tags = ["ui", "notifications", "dbus", "phase-4"]`, `files = []`, `flags = ["placeholder"]`. Feature: `notifications_f1` (D-Bus `org.freedesktop.Notifications` daemon rendered on `wlr-layer-shell`, GTK 4 first or slot-swappable).
     - `osd`: `kind = "ui_view"`, `component_type = "ui_crate"`, `relative_path = "components/osd"`, `position = { col = 5, row = 1 }`, `tech_stack = ["rust", "gtk4", "wayland"]`, `tags = ["ui", "osd", "layer-shell", "phase-4"]`, `files = []`, `flags = ["placeholder"]`. Feature: `osd_f1` (transient `wlr-layer-shell` overlay pop-ups for volume, brightness, and Caps Lock driven by PipeWire/backlight/`tycho-compositor` IPC).
  2. Create concise `components/<id>/README.md` for all 5 components covering: component responsibility, out-of-scope boundary (explicitly noting zero animations / zero media codecs inside `tycho-compositor`, standalone non-workspace isolation, and target phase from `docs/DE_ARCHITECTURE.md`), protocol/IPC interfaces, and system/crate dependencies.
  3. Preserve every existing `.rocket/components/*.toml` and `.rocket/project.toml` file untouched; verify all 5 new `[position]` cells do not collide with any existing component position on the 8x6 grid.

Must still work:
  - `rktb --path . audit --strict` must exit `0` with all existing components and connections still intact alongside the 5 new components.

Drops: none

Tests:
  - `rktb_audit_strict`: run `rktb --path . audit --strict` -> exits `0` with no audit findings.
  - `manifest_and_readme_presence`: verify all 5 `.rocket/components/<id>.toml`, `components/<id>/nebulous.component.toml`, and `components/<id>/README.md` files exist and contain matching `id` and `relative_path` values.

[POST_GATE]
rktb --path . audit --strict && for id in tycho-compositor greeter audio-media notifications osd; do test -f ".rocket/components/${id}.toml" && test -f "components/${id}/nebulous.component.toml" && test -f "components/${id}/README.md" && grep -qE "^id = \"${id}\"$" ".rocket/components/${id}.toml" && grep -qE "^id = \"${id}\"$" "components/${id}/nebulous.component.toml" || exit 1; done

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 0C: Reconcile Core & Shell Chrome Manifests to D1–D6

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 0C: Update `.rocket/components/*.toml` and `components/*/nebulous.component.toml` for `desktop`, `tycho-tiler`, `tycho-control`, `bar`, `launcher`, and `power-session` to match D1–D6 in `docs/DE_ARCHITECTURE.md`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - .rocket/components/desktop.toml
  - .rocket/components/tycho-tiler.toml
  - .rocket/components/tycho-control.toml
  - .rocket/components/bar.toml
  - .rocket/components/launcher.toml
  - .rocket/components/power-session.toml
  - components/tycho-tiler/nebulous.component.toml
  - components/tycho-control/nebulous.component.toml
  - components/bar/nebulous.component.toml
  - components/launcher/nebulous.component.toml
  - components/power-session/nebulous.component.toml
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:21-83 (D1-D6 and Modular Component Catalog)
  - docs/DE_ARCHITECTURE.md:109-153 (Dependency Matrix, sway-tools Adaptation Map, Alignment Plan)
  - CLAUDE.md:14-41 (component isolation and retired paths)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.rocket/project.toml`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Do not drop existing committed `[[external_tasks]]` (`TASK-*`) entries in `.rocket/components/*.toml`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Align the 6 core and shell chrome component manifests (`desktop`, `tycho-tiler`, `tycho-control`, `bar`, `launcher`, `power-session`) with D1–D6 (`tycho-compositor`, GTK 4 first shell chrome, zero animations / instant snaps, SNI tray inside `bar`, and `sway-tools` GTK 3 -> GTK 4 ports) while keeping `.rocket/components/<id>.toml` and `components/<id>/nebulous.component.toml` strictly synchronized.

Contract & Behavior:
  1. `desktop` (`.rocket/components/desktop.toml` only — `relative_path = "."`):
     - Update `description` to reference `tycho-compositor` (`smithay`), `tycho-tiler` (instant snaps, zero animations), decoupled `greetd`+`ReGreet`, GTK 4 first shell chrome, `tycho-control` slot architecture, and `amd64`/`arm64` `NovOS` consumption.
     - Set `files = ["docs/DE_ARCHITECTURE.md", "TILER_SPEC.md", "TUI_DESKTOP_SUMMARY.md"]`.
     - Update `desktop_f1` title accordingly; preserve existing `[position]` (`col = 7, row = 0`) and existing `TASK-0003`, `TASK-0022`, `TASK-0024` `[[external_tasks]]`.
  2. `tycho-tiler` (`.rocket/components/tycho-tiler.toml` + `components/tycho-tiler/nebulous.component.toml`):
     - Update `description` to state instant snaps (zero move animations per D3), Slippery + Sticky adaptive grid layout engine consumed by `tycho-compositor`, and strictly zero Wayland/Smithay/Cosmic dependencies.
     - Keep `kind = "logic"`, `component_type = "rust_crate"`, `tech_stack = ["rust"]`, `files = ["TILER_SPEC.md"]`, `[position]` (`col = 1, row = 4`), and `TASK-0009`.
  3. `tycho-control` (`.rocket/components/tycho-control.toml` + `components/tycho-control/nebulous.component.toml`):
     - Update `description` and `tycho_control_f1`/`tycho_control_f2` to cover the declarative slot registry (`bar`, `launcher`, `notifications`, `osd`, `greeter`, `display-wallpaper`, optional `tui-suite`), `user.d/`-preserving config compiler, `ratatui` Control Deck, and optional GTK 4 settings UI (`sway-settings` GTK 3 -> GTK 4 port, zero animations per D2/D6).
     - Set `tags = ["control", "slots", "config", "gtk4", "tui", "phase-4"]`, `tech_stack = ["rust", "toml", "ratatui", "gtk4"]`, `files = ["docs/DE_ARCHITECTURE.md", "TUI_DESKTOP_SUMMARY.md"]`; preserve `[position]` (`col = 4, row = 0`) and `TASK-0025`.
  4. `bar` (`.rocket/components/bar.toml` + `components/bar/nebulous.component.toml`):
     - Update `description` and `bar_f1` to GTK 4 first `wlr-layer-shell` panel/status bar displaying workspaces via `tycho-compositor` IPC, clock, and built-in D-Bus `StatusNotifierItem` (SNI) system tray (folded from retired `system-tray` per D4; slot-swappable, pure-Rust UI evaluated in Phase 5).
     - Set `tech_stack = ["rust", "gtk4", "dbus", "wayland"]`, `tags = ["ui", "bar", "sni", "gtk4", "phase-4"]`; preserve `[position]` (`col = 0, row = 1`) and `TASK-0001`.
  5. `launcher` (`.rocket/components/launcher.toml` + `components/launcher/nebulous.component.toml`):
     - Update `description` and `launcher_f1` to GTK 4 port of `sway-apps-menu` (categorized App Menu + `--spotlight` App/Action/Run Launcher reading XDG `.desktop` files, `$XDG_CURRENT_DESKTOP`, Unix toggle socket, `gtk4-layer-shell`, `tycho-control` slot config, zero animations per D2/D6).
     - Set `tech_stack = ["rust", "gtk4", "wayland"]`, `tags = ["ui", "launcher", "gtk4", "phase-4"]`; preserve `[position]` (`col = 2, row = 1`) and `TASK-0004`.
  6. `power-session` (`.rocket/components/power-session.toml` + `components/power-session/nebulous.component.toml`):
     - Update `description`, `power_session_f1`, and `power_session_f2` to GTK 4 port of `sway-power-menu` (`gtk4-layer-shell`, `systemd-logind`, `tycho-compositor` IPC session exit) and hardware volume/brightness/media key bindings feeding `osd` (not `osd-notifications`) per D4/D6.
     - Set `component_type = "rust_crate"`, `tech_stack = ["rust", "gtk4", "systemd", "wayland"]`, `tags = ["plumbing", "session", "power", "hotkeys", "gtk4", "phase-3"]`, `flags = []`; preserve `[position]` (`col = 6, row = 1`) and `TASK-0017`.
  7. Keep every `[[features]]` entry at `pushed = false` (no `external_id` added) and ensure `description`, `tech_stack`, `tags`, `flags`, and `files` match identically between `.rocket/components/<id>.toml` and `components/<id>/nebulous.component.toml`.

Must still work:
  - `rktb --path . audit --strict` must exit `0`.
  - Existing `[position]` coordinates and committed `TASK-*` `[[external_tasks]]` entries on all 6 components remain intact.

Drops:
  - `bar`, `launcher`, `tycho-control`: drop `panel-host` / `ratatui`-hosted layer-shell assumptions in favor of GTK 4 first (Phase 5 pure-Rust UI evaluation) per D2.
  - `tycho-tiler`: drop tile move animation expectation in favor of instant snaps per D3.
  - `power-session`: drop `osd-notifications` combined target in favor of dedicated `osd` component per D4.

Tests:
  - `rktb_audit_strict`: run `rktb --path . audit --strict` -> exits `0` with no audit findings.
  - `d1_d6_core_chrome_markers`: verify `bar.toml` references `StatusNotifierItem` and `gtk4`, `launcher.toml` references `sway-apps-menu` and `gtk4`, `power-session.toml` references `sway-power-menu` and `osd`, `tycho-tiler.toml` references `instant snaps`, and `desktop.toml` includes `docs/DE_ARCHITECTURE.md`.

[POST_GATE]
rktb --path . audit --strict && grep -q 'StatusNotifierItem' .rocket/components/bar.toml && grep -q 'sway-apps-menu' .rocket/components/launcher.toml && grep -q 'sway-power-menu' .rocket/components/power-session.toml && grep -q 'docs/DE_ARCHITECTURE.md' .rocket/components/desktop.toml && grep -q 'gtk4' components/bar/nebulous.component.toml && grep -q 'gtk4' components/launcher/nebulous.component.toml && grep -q 'gtk4' components/power-session/nebulous.component.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 0D: Reconcile Plumbing Manifests, Rewire `.rocket/project.toml` & Retire 5 Obsolete Components

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 0D: Update the 11 remaining plumbing/session manifests to D1–D5, rewire `.rocket/project.toml` connections for the 21 active functional components, and delete the 5 retired components (`river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`, `osd-notifications`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - .rocket/project.toml
  - .rocket/components/session-entry.toml
  - .rocket/components/portals-polkit.toml
  - .rocket/components/lock-idle.toml
  - .rocket/components/keyring-secrets.toml
  - .rocket/components/clipboard.toml
  - .rocket/components/display-wallpaper.toml
  - .rocket/components/input-config.toml
  - .rocket/components/desktop-compat.toml
  - .rocket/components/screenshot-capture.toml
  - .rocket/components/removable-media.toml
  - .rocket/components/tui-suite.toml
  - components/session-entry/nebulous.component.toml
  - components/portals-polkit/nebulous.component.toml
  - components/lock-idle/nebulous.component.toml
  - components/keyring-secrets/nebulous.component.toml
  - components/clipboard/nebulous.component.toml
  - components/display-wallpaper/nebulous.component.toml
  - components/input-config/nebulous.component.toml
  - components/desktop-compat/nebulous.component.toml
  - components/screenshot-capture/nebulous.component.toml
  - components/removable-media/nebulous.component.toml
  - components/tui-suite/nebulous.component.toml
  - .rocket/components/river-adapter.toml
  - .rocket/components/cosmic-adapter.toml
  - .rocket/components/panel-host.toml
  - .rocket/components/system-tray.toml
  - .rocket/components/osd-notifications.toml
  - components/river-adapter/nebulous.component.toml
  - components/cosmic-adapter/nebulous.component.toml
  - components/panel-host/nebulous.component.toml
  - components/system-tray/nebulous.component.toml
  - components/osd-notifications/nebulous.component.toml
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:48-153 (Modular Component Catalog, Retired Components, Protocol Matrix, Alignment Plan)
  - .rocket/components/tycho-compositor.toml:1-30 (verified new compositor component ID)
  - .rocket/components/greeter.toml:1-30 (verified new greeter component ID)
  - .rocket/components/audio-media.toml:1-30 (verified new audio-media component ID)
  - .rocket/components/notifications.toml:1-30 (verified new notifications component ID)
  - .rocket/components/osd.toml:1-30 (verified new osd component ID)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Keep `active_adapters = []` in `.rocket/project.toml` until `[USER] 0F` runs `rktb push`.

[PRE_GATE]
test -f .rocket/components/tycho-compositor.toml && test -f .rocket/components/greeter.toml && test -f .rocket/components/audio-media.toml && test -f .rocket/components/notifications.toml && test -f .rocket/components/osd.toml

[MUTATION_SPEC]
Goal: Complete `.rocket/` and `components/` topology reconciliation so exactly the 22 active nodes (`desktop` + 21 functional components from `docs/DE_ARCHITECTURE.md` §4) exist, all connections point to active D1–D6 interfaces, and all 5 retired components are removed cleanly.

Contract & Behavior:
  1. Update the 11 retained plumbing/session manifests (keeping `.rocket/components/<id>.toml` and `components/<id>/nebulous.component.toml` fields identical, keeping `pushed = false`, and preserving existing `[position]` and committed `TASK-*` `[[external_tasks]]`):
     - `session-entry`: handoff from `greeter` (`greetd`+`ReGreet`), launch `tycho-compositor` + `audio-media` + plumbing services, `systemd --user`/D-Bus env propagation, startup profile launcher via `tycho-compositor` IPC; tag `phase-3`.
     - `portals-polkit`: `xdg-desktop-portal` + `xdg-desktop-portal-gtk` (GTK 4) + screencast capture backend for `tycho-compositor` + Polkit auth agent; tag `phase-3`.
     - `lock-idle`: `ext-session-lock-v1` locker + `ext-idle-notify-v1` idle/DPMS daemon over `tycho-compositor`; tag `phase-3`.
     - `keyring-secrets`: `org.freedesktop.secrets` (`gnome-keyring`/`oo7`) + `SSH_AUTH_SOCK` unlocked via PAM/`greetd` handoff; tag `phase-3`.
     - `clipboard`: `wlr-data-control-v1`/`ext-data-control-v1` clipboard persistence & history picker over `tycho-compositor`; tag `phase-3`.
     - `display-wallpaper`: multi-aspect output profiles (`32:9`, `21:9`, `16:9`/`16:10`) + `wlr-layer-shell` background surface over `tycho-compositor`; tag `phase-3`.
     - `input-config`: `tycho-control` -> `tycho-compositor` XKB keymap, repeat rate, `libinput` pointer accel/sensitivity, optional `fcitx5` IME (removing `river` / multi-adapter references); tag `phase-3`.
     - `desktop-compat`: optional `XWayland` + GLAMOR bridge in `tycho-compositor`, cursor/GTK/Qt dark-mode portal, font stack, `xdg-mime` defaults; tag `phase-3`.
     - `screenshot-capture`: `zwlr_screencopy_manager_v1`/`ext-image-copy-capture-v1` + `PipeWire` region/window/full-screen capture over `tycho-compositor`; tag `phase-3`.
     - `removable-media`: headless `udisks2` + Polkit USB/external drive automount & safe ejection; tag `phase-3`.
     - `tui-suite`: optional keyboard-first TUI companion slots compiled by `tycho-control` (unpinned defaults); tag `phase-4`.
  2. Rewire `.rocket/project.toml`:
     - Update top-level `description` to reflect `tycho-compositor` (`smithay`), `tycho-tiler` (instant snaps), decoupled `greetd`+`ReGreet`, GTK 4 first shell chrome, and `NovOS` `amd64`/`arm64` consumption. Keep `active_adapters = []` and `[grid]` (`cols = 8`, `rows = 6`).
     - Replace all `[[connections]]` to remove every edge referencing `river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`, or `osd-notifications`, and wire all 21 active functional components per `docs/DE_ARCHITECTURE.md`:
       - `tycho-compositor -> tycho-tiler` (`depends_on`, `layout-engine`)
       - `greeter -> session-entry` (`invokes`, `pam-wayland-handoff`), `greeter -> keyring-secrets` (`data_flow`, `pam-unlock`)
       - `session-entry -> tycho-compositor`, `tycho-control`, `audio-media`, `portals-polkit`, `lock-idle`, `clipboard`, `display-wallpaper`, `keyring-secrets` (`depends_on`), and `session-entry -> tui-suite` (`invokes`, `startup-slots`)
       - `tycho-control -> tycho-compositor`, `tui-suite`, `bar`, `launcher`, `notifications`, `osd`, `display-wallpaper`, `input-config` (`data_flow`)
       - `input-config -> tycho-compositor` (`data_flow`)
       - `bar -> tycho-compositor` (`depends_on`), `bar -> tui-suite` (`invokes`)
       - `launcher -> tycho-compositor` (`depends_on`), `launcher -> tui-suite` (`invokes`)
       - `notifications -> tycho-compositor` (`depends_on`)
       - `osd -> tycho-compositor` (`depends_on`), `osd -> audio-media` (`data_flow`)
       - `power-session -> tycho-compositor` (`data_flow`), `power-session -> osd` (`data_flow`), `power-session -> lock-idle` (`invokes`), `power-session -> audio-media` (`data_flow`)
       - `lock-idle -> tycho-compositor`, `clipboard -> tycho-compositor`, `display-wallpaper -> tycho-compositor`, `desktop-compat -> tycho-compositor`, `desktop-compat -> portals-polkit`, `screenshot-capture -> tycho-compositor`, `screenshot-capture -> clipboard` (`data_flow`), `screenshot-capture -> audio-media`, `screenshot-capture -> portals-polkit`, `portals-polkit -> tycho-compositor`, `portals-polkit -> audio-media`, `removable-media -> portals-polkit`.
  3. Delete the 5 retired `.rocket/components/*.toml` manifests and their corresponding `components/<id>/nebulous.component.toml` files (and empty directories): `river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`, `osd-notifications`.

Must still work:
  - `rktb --path . audit --strict` must exit `0` with exactly 22 `.rocket/components/*.toml` files (`desktop` + 21 functional components) and 21 `components/*/nebulous.component.toml` files.

Drops:
  - Retire and remove `.rocket/components/` and `components/` manifests for `river-adapter` (D1), `cosmic-adapter` (D1), `panel-host` (D2), standalone `system-tray` (folded into `bar`, D4), and combined `osd-notifications` (split into `notifications` + `osd`, D4).
  - `input-config`: drop `river` / multi-adapter phrasing in favor of `tycho-compositor` IPC per D1.

Tests:
  - `rktb_audit_strict`: run `rktb --path . audit --strict` -> exits `0` with no audit findings.
  - `active_component_count_and_retirement`: verify 22 `.rocket/components/*.toml` files exist, 21 `components/*/nebulous.component.toml` files exist, none of the 5 retired manifests or directories remain, and `.rocket/project.toml` connects `tycho-compositor`, `greeter`, `audio-media`, `notifications`, and `osd`.

[POST_GATE]
rktb --path . audit --strict && test "$(ls -1 .rocket/components/*.toml | wc -l)" -eq 22 && test "$(ls -1 components/*/nebulous.component.toml | wc -l)" -eq 21 && for id in river-adapter cosmic-adapter panel-host system-tray osd-notifications; do test ! -e ".rocket/components/${id}.toml" && test ! -e "components/${id}/nebulous.component.toml" || exit 1; done && grep -q 'tycho-compositor' .rocket/project.toml && grep -q 'greeter' .rocket/project.toml && grep -q 'audio-media' .rocket/project.toml && grep -q 'notifications' .rocket/project.toml && grep -q '"osd"' .rocket/project.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 0E: Add Zero-Python Phase 0 RAM/VRAM Measurement Harness & Report Template (`TASK-0022`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 0E: Create a zero-Python POSIX/Bash Phase 0 RAM/VRAM measurement script (`scripts/measure-baseline.sh` with `--self-test`) and structured baseline report template (`docs/baselines/phase0-ram-vram.md`) for `TASK-0022`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - scripts/measure-baseline.sh (NEW)
  - docs/baselines/phase0-ram-vram.md (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:1-46 (vision, lean memory goals, amd64/arm64 targets)
  - TUI_DESKTOP_SUMMARY.md:1-80 (Phase 0 RAM/VRAM baseline rationale)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not invoke `python` or `python3` anywhere in `scripts/measure-baseline.sh`. Do not hardcode real hostnames, usernames, IPs, or hardware serials; use reserved placeholders (`test-host`, `testuser`) in fixtures and examples.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide a portable (`amd64`/`arm64`), zero-Python measurement helper and structured Markdown report template so the operator can capture reproducible idle RAM and VRAM baselines across stock COSMIC vs. lean Wayland tiling sessions (Steam open vs. closed) for `TASK-0022`.

Contract & Behavior:
  1. `scripts/measure-baseline.sh` (executable `chmod +x`, `#!/usr/bin/env bash`, `set -euo pipefail`, zero `python`/`python3` invocations):
     - CLI interface:
       - `--label <profile>` (required for normal capture, e.g. `cosmic-steam-closed`, `cosmic-steam-open`, `lean-steam-closed`, `lean-steam-open`)
       - `--out <path>` (optional; appends a Markdown summary row/block to `<path>` or prints to stdout when omitted)
       - `--meminfo <path>` and `--vram-file <path>` (optional input overrides for deterministic testing)
       - `--self-test` (runs built-in unit checks against temporary synthetic `/proc/meminfo` and DRM `mem_info_vram_used` fixture files in `mktemp -d`, cleans up on exit, verifies MiB math, Markdown row output, invalid-arg non-zero exit, and missing-VRAM `N/A` fallback; exits `0` on pass).
     - Metrics captured in normal mode using standard POSIX/Linux tools (`awk`, `ps`, `uname`, `/proc/meminfo`, `/sys/class/drm/card*/device/mem_info_vram_used`, optional `nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits` fallback when DRM sysfs VRAM file is absent):
       - Architecture (`uname -m`), kernel release (`uname -r`), session (`${XDG_CURRENT_DESKTOP:-unknown}` / `${WAYLAND_DISPLAY:-none}`)
       - System RAM used MiB (`MemTotal - MemAvailable` from `/proc/meminfo`, rounded to integer MiB) and swap used MiB (`SwapTotal - SwapFree`)
       - GPU VRAM used MiB (from sysfs bytes `/ 1048576` or `nvidia-smi`, or `N/A` if unavailable — never failing on headless/sandbox hosts)
       - Top 10 user processes by RSS (`ps` + `awk`, emitting `<comm>: <rss_mib> MiB`).
     - Error behavior: unknown flags or missing `--label` (outside `--self-test`) print concise usage to stderr and exit non-zero without touching any `--out` file.
  2. `docs/baselines/phase0-ram-vram.md`:
     - Contains structured sections:
       - `# Phase 0 RAM & VRAM Baseline (TASK-0022)`
       - `## 1. Test Matrix` (4-row table: `cosmic-steam-closed`, `cosmic-steam-open`, `lean-steam-closed`, `lean-steam-open` with columns `Profile`, `Arch`, `Session`, `RAM Used (MiB)`, `Swap Used (MiB)`, `VRAM Used (MiB)`, `Top Compositor/Shell RSS`, `Notes` initialized to `TBD`)
       - `## 2. Capture Protocol` (exact operator commands invoking `scripts/measure-baseline.sh`, idle settle period, display resolution/scale recording, Steam open vs. closed conditions)
       - `## 3. Raw Captures` (placeholder section where operator appends capture blocks)
       - `## 4. Takeaways & Budget Thresholds` (placeholder section for Phase 1–4 regression budget).
     - Uses reserved placeholder examples only (`test-host`, `amd64`/`arm64`).

Must still work:
  - `rktb --path . audit --strict` continues to exit `0`.
  - No permanent Python dependency or root `Cargo.toml` is introduced.

Drops: none

Tests:
  - `measure_baseline_syntax`: `bash -n scripts/measure-baseline.sh` -> exits `0`.
  - `measure_baseline_self_test`: `scripts/measure-baseline.sh --self-test` -> validates synthetic `MemTotal`/`MemAvailable` MiB calculation, synthetic DRM VRAM byte-to-MiB conversion, missing-VRAM `N/A` fallback, invalid-argument rejection, and exits `0`.
  - `baseline_doc_sections`: `docs/baselines/phase0-ram-vram.md` contains `## 1. Test Matrix`, all 4 profile labels (`cosmic-steam-closed`, `cosmic-steam-open`, `lean-steam-closed`, `lean-steam-open`), and `## 2. Capture Protocol`.

[POST_GATE]
rktb --path . audit --strict && bash -n scripts/measure-baseline.sh && test -x scripts/measure-baseline.sh && scripts/measure-baseline.sh --self-test && grep -qE '^## 1\. Test Matrix$' docs/baselines/phase0-ram-vram.md && grep -q 'cosmic-steam-closed' docs/baselines/phase0-ram-vram.md && grep -q 'lean-steam-open' docs/baselines/phase0-ram-vram.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 0F: Operator / `phase-review` Tracker Sync & Obsolete Task Retirement

- **Owner:** Operator (or executed by `phase-review` after operator approval; never by `neon-coder` inside Orrery because `.tracker/` mutations on existing items are forbidden during Neon execution).
- **Waits on:** `STEP 0C`, `STEP 0D`.
- **Actions:**
  1. Set `active_adapters = ["nebulous"]` in `.rocket/project.toml` and run `rktb --path /srv/devshare/Project-Tycho push` so `.tracker/` creates scopes/features for the reconciled 21 functional components (`tycho-compositor`, `greeter`, `audio-media`, `notifications`, `osd`, etc.).
  2. Close/supersede obsolete pre-pivot `neb` items referencing retired components/spikes (`TASK-0002` `cosmic-adapter`, `TASK-0005` `osd-notifications`, `TASK-0006` `river-adapter`, `TASK-0020` `system-tray`, `TASK-0026` Spike S1, `TASK-0027` Spike S4) via `neb` CLI/MCP (never hand-editing `.tracker/`).
  3. Verify `rktb --path /srv/devshare/Project-Tycho audit --strict` exits `0` and commit `.rocket/` + `.tracker/`.

### [USER] 0G: Operator Hardware Baseline Capture (`TASK-0022`)

- **Owner:** Operator (real hardware / desktop session capture).
- **Waits on:** `STEP 0E`.
- **Actions:**
  1. Boot stock COSMIC and capture `scripts/measure-baseline.sh --label cosmic-steam-closed` and `--label cosmic-steam-open` after 60s idle.
  2. Boot lean Wayland tiling session and capture `scripts/measure-baseline.sh --label lean-steam-closed` and `--label lean-steam-open` after 60s idle.
  3. Populate `docs/baselines/phase0-ram-vram.md` and close `TASK-0022` in `neb` during `phase-review`.

### STEP 0H: Sync Root `nebulous.component.toml` to `.rocket/components/desktop.toml` (`BUG-0003`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0003`

```text
[STEP_ID]
STEP 0H: Update root `nebulous.component.toml` (`description`, `files`) to match `.rocket/components/desktop.toml` so all 22 components have 100% manifest parity (`BUG-0003`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - nebulous.component.toml
READ_ONLY_REFS:
  - .rocket/components/desktop.toml:1-26 (authoritative desktop component manifest)
  - docs/DE_ARCHITECTURE.md:1-46 (D1-D6 architecture summary)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.rocket/components/desktop.toml`, `.rocket/project.toml`, any `components/*/nebulous.component.toml`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Eliminate metadata drift between root `nebulous.component.toml` and `.rocket/components/desktop.toml` so `desktop` reflects the custom Smithay `tycho-compositor` / GTK 4 / `greetd`+`ReGreet` architecture and tracks `docs/DE_ARCHITECTURE.md`.

Contract & Behavior:
  1. `nebulous.component.toml`:
     - Set `description` identically to `.rocket/components/desktop.toml`:
       `"Umbrella Project-Tycho desktop architecture: custom smithay tycho-compositor, pure-Rust tycho-tiler (instant snaps, zero animations), decoupled greetd+ReGreet greeter, GTK 4 first shell chrome, tycho-control slot architecture, and amd64/arm64 NovOS consumption."`
     - Set `files` identically to `.rocket/components/desktop.toml`:
       `["docs/DE_ARCHITECTURE.md", "TILER_SPEC.md", "TUI_DESKTOP_SUMMARY.md"]`
     - Preserve `id = "desktop"`, `name = "Desktop"`, `relative_path = "."`, `component_type = "custom"`, `tech_stack = []`, `tags = ["desktop", "top-level"]`, and `flags = []`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - All other 21 `components/*/nebulous.component.toml` files remain untouched and synchronized with `.rocket/components/*.toml`.

Drops: none

Tests:
  - `rktb_audit_strict`: run `rktb --path . audit --strict` -> exits `0`.
  - `desktop_manifest_parity`: compare `description` and `files` in `nebulous.component.toml` against `.rocket/components/desktop.toml` -> identical values, including `docs/DE_ARCHITECTURE.md`, `tycho-compositor`, and `GTK 4 first shell chrome`.

[POST_GATE]
rktb --path . audit --strict && grep -qF 'description = "Umbrella Project-Tycho desktop architecture: custom smithay tycho-compositor, pure-Rust tycho-tiler (instant snaps, zero animations), decoupled greetd+ReGreet greeter, GTK 4 first shell chrome, tycho-control slot architecture, and amd64/arm64 NovOS consumption."' nebulous.component.toml && grep -qF '"docs/DE_ARCHITECTURE.md"' nebulous.component.toml && grep -qF '"TILER_SPEC.md"' nebulous.component.toml && grep -qF '"TUI_DESKTOP_SUMMARY.md"' nebulous.component.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 0I: Fix Baseline Report Append Order & `Top Compositor/Shell RSS` Metric (`BUG-0001`, `BUG-0002`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0001`, `BUG-0002`

```text
[STEP_ID]
STEP 0I: Reorder `docs/baselines/phase0-ram-vram.md` so `Raw Captures` is the final EOF-appendable section and update `scripts/measure-baseline.sh` so `Top Compositor/Shell RSS` filters known compositor/shell processes with deterministic `--ps-file` test coverage (`BUG-0001`, `BUG-0002`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - docs/baselines/phase0-ram-vram.md
  - scripts/measure-baseline.sh
READ_ONLY_REFS:
  - .phased/reviews/phase-0.md:7-16,83-98 (F1 and F2 findings and fix sketches)
  - docs/DE_ARCHITECTURE.md:21-83 (compositor and shell component names)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not invoke `python` or `python3` in `scripts/measure-baseline.sh`. Do not hardcode real hostnames, usernames, or IPs; use reserved placeholders (`test-host`, `testuser`). Do not modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Ensure `scripts/measure-baseline.sh --out docs/baselines/phase0-ram-vram.md` appends `### Capture:` blocks under the `Raw Captures` section (not inside `Takeaways & Budget Thresholds`), and ensure the `Top Compositor/Shell RSS` table cell reports the highest-RSS running Wayland compositor or desktop shell process rather than unrelated heavy apps such as `steamwebhelper`.

Contract & Behavior:
  1. `docs/baselines/phase0-ram-vram.md`:
     - Reorder Sections 3 and 4 so `## 3. Takeaways & Budget Thresholds` precedes `## 4. Raw Captures`, making `## 4. Raw Captures` the final section at EOF where `--out` appends `### Capture:` blocks.
     - Update step 5 under `## 2. Capture Protocol` so section cross-references point accurately to `## 4. Raw Captures` and `## 3. Takeaways & Budget Thresholds`.
     - Preserve `# Phase 0 RAM & VRAM Baseline (TASK-0022)`, `## 1. Test Matrix` with all 4 profile rows (`cosmic-steam-closed`, `cosmic-steam-open`, `lean-steam-closed`, `lean-steam-open`), and all existing capture commands and placeholder host/user conventions.
  2. `scripts/measure-baseline.sh` (preserve executable mode `chmod +x`, `#!/usr/bin/env bash`, `set -euo pipefail`, zero Python):
     - Add optional `--ps-file <path>` CLI override (accepting lines of `<rss_kib> <comm>`, mirroring `--meminfo` and `--vram-file`) for deterministic process-table testing; reject missing/empty `--ps-file` value with usage on stderr and non-zero exit without touching `--out`; reject unreadable `--ps-file` with error on stderr and non-zero exit without touching `--out`.
     - Scan the full user process table (`ps -u "$uid" -o rss=,comm=` fallback `ps -eo rss=,comm=`, or `--ps-file` when provided) — not just the top 10 — to select the highest-RSS process whose `comm` matches (case-insensitively) a known Wayland compositor or desktop shell process, accounting for Linux's 15-char `TASK_COMM_LEN` truncation:
       - `tycho-compositor`, `tycho-composito`, `tycho-bar`, `tycho-launcher`, `tycho-osd`, `tycho-notificat`, `tycho-notifications`, `tycho-control`
       - `cosmic-comp`, `cosmic-panel`, `cosmic-bg`, `cosmic-osd`, `cosmic-applets`, `cosmic-launcher`, `cosmic-notifica`, `cosmic-notifications`, `cosmic-workspaces`, `cosmic-greeter`
       - `sway`, `swaybg`, `swaybar`, `swaync`, `river`, `hyprland`, `niri`, `labwc`, `wayfire`, `cage`, `weston`, `kwin_wayland`, `gnome-shell`, `mutter`
       - `waybar`, `mako`, `dunst`, `fnott`, `ironbar`, `yambar`, `sfwbar`, `eww`, `ags`, `fuzzel`, `wofi`, `rofi`, `tofi`
     - Format the `Top Compositor/Shell RSS` table cell as `<comm>: <rss_mib> MiB` (rounded integer MiB) when a matching process is found, or `N/A (see top 10)` when no matching compositor/shell process is present.
     - Keep `Top 10 user processes by RSS:` listing the top 10 overall user processes sorted descending by RSS (so heavy non-shell apps like `steamwebhelper` remain visible below the summary row).
     - Update `usage()` to document `--ps-file <path>`.
  3. `--self-test` in `scripts/measure-baseline.sh`:
     - Preserve all 4 existing checks (synthetic RAM/Swap/VRAM math, missing `--vram-file` `N/A` fallback, missing `--label` error, unknown flag error).
     - Add test checks using synthetic fixtures in `mktemp -d`:
       - Compositor/shell RSS filtering when a non-compositor process has higher RSS (`steamwebhelper` at 655360 kB vs. `cosmic-comp` at 143360 kB and `cosmic-panel` at 51200 kB -> `Top Compositor/Shell RSS` cell is `cosmic-comp: 140 MiB` while `steamwebhelper: 640 MiB` still appears in `Top 10 user processes by RSS:`).
       - Truncated 15-char Linux `comm` matching (`tycho-composito` at 30720 kB alongside heavier non-shell processes -> cell is `tycho-composito: 30 MiB`).
       - No matching compositor/shell process (`steamwebhelper`, `bash` only -> cell is `N/A (see top 10)`).
       - Appending via `--out` to a copy of a multi-section report matching `docs/baselines/phase0-ram-vram.md` (`## 3. Takeaways & Budget Thresholds` followed by `## 4. Raw Captures`) -> `### Capture:` appears after `## 4. Raw Captures` and not between `## 3.` and `## 4.`.

Must still work:
  - Existing CLI flags (`--label`, `--out`, `--meminfo`, `--vram-file`, `--self-test`, `-h`/`--help`) keep identical behavior and exit codes.
  - `Top 10 user processes by RSS:` still prints up to 10 overall user processes in `- <comm>: <mib> MiB` format.
  - `rktb --path . audit --strict` exits `0`.

Drops: none

Tests:
  - `measure_baseline_syntax`: `bash -n scripts/measure-baseline.sh` -> exits `0`.
  - `measure_baseline_self_test`: `scripts/measure-baseline.sh --self-test` -> passes all original checks plus compositor/shell RSS filtering (`cosmic-comp` over `steamwebhelper`), 15-char `tycho-composito` matching, `N/A (see top 10)` fallback, and multi-section `--out` append placement under `## 4. Raw Captures`; exits `0`.
  - `baseline_doc_section_order`: `docs/baselines/phase0-ram-vram.md` contains `## 3. Takeaways & Budget Thresholds` strictly before `## 4. Raw Captures`, and retains `## 1. Test Matrix` and all 4 profile rows.

[POST_GATE]
rktb --path . audit --strict && bash -n scripts/measure-baseline.sh && test -x scripts/measure-baseline.sh && scripts/measure-baseline.sh --self-test && grep -q -- '--ps-file' scripts/measure-baseline.sh && grep -qE '^## 1\. Test Matrix$' docs/baselines/phase0-ram-vram.md && awk '/^## 3\. Takeaways & Budget Thresholds$/ { s3 = NR } /^## 4\. Raw Captures$/ { s4 = NR } END { exit !(s3 > 0 && s4 > s3) }' docs/baselines/phase0-ram-vram.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 1A: Implement `tycho-tiler` Adaptive Lattices & Slippery Tiles Core (`FEAT-0027`, `TASK-0009`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 1A: Create pure-Rust `components/tycho-tiler` implementing `32:9` (`5120×1440` primary) / `21:9` / `16:9` adaptive integer lattices, edge-consistent pixel seam rounding, and Slippery Tiles (`place`, `resize`, `move_tile`, `edge_jump`) passing T1–T12 (`Advances: FEAT-0027, TASK-0009`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-tiler/Cargo.toml (NEW)
  - components/tycho-tiler/Cargo.lock (NEW)
  - components/tycho-tiler/src/lib.rs (NEW)
  - components/tycho-tiler/src/grid.rs (NEW)
  - components/tycho-tiler/src/slippery.rs (NEW)
READ_ONLY_REFS:
  - TILER_SPEC.md:21-82 (Coordinate System, Adaptive Monitor Profiles, Data Model, Slippery Operations)
  - TILER_SPEC.md:116-163 (Crate Rules, Test Cases T1–T12, Resolved Open Items)
  - components/tycho-tiler/nebulous.component.toml:1-14 (component metadata and purity invariant)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Zero Wayland, Smithay, Cosmic, GTK, or X11 dependencies in `components/tycho-tiler/Cargo.toml`. Never create a root `Cargo.toml` or touch `.tracker/*`, `TILER_SPEC.md`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/tycho-tiler/nebulous.component.toml

[MUTATION_SPEC]
Goal: Provide a deterministic, pure-Rust `tycho-tiler` library crate implementing multi-aspect adaptive lattices (`32:9` `5120×1440` primary + `21:9` and `16:9`/`16:10` fallbacks), zero-gap pixel boundary rounding, and atomic Slippery Tiles operations (`place`, `resize`, `move_tile`, `edge_jump`) verified against all `TILER_SPEC.md` §7 cases (`Advances: FEAT-0027, TASK-0009`).

Contract & Behavior:
  1. `components/tycho-tiler/Cargo.toml`: Standalone package `name = "tycho-tiler"`, `version = "0.1.0"`, edition `2021` or `2024`. Runtime dependencies restricted to pure-Rust `serde = { version = "1", features = ["derive"] }` (plus `thiserror` if desired); zero `wayland*`, `smithay*`, `cosmic*`, `gtk*`, or `x11*` crates anywhere in `Cargo.toml` or `Cargo.lock`.
  2. `src/grid.rs` & `src/lib.rs`:
     - Public types deriving `Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize`: `TileId(pub u64)`, `GroupId(pub u64)`, half-open bottom-left Y-up `Rect { pub x0: i32, pub y0: i32, pub x1: i32, pub y1: i32 }` (`x0 < x1` and `y0 < y1`, with `new`, `width`, `height`, `overlaps`, `contains_rect`, `shifted`), `PixelRect { pub x: i32, pub y: i32, pub width: u32, pub height: u32 }`, `Tile { pub id: TileId, pub rect: Rect, pub group: Option<GroupId> }`, `Edge { Top, Left, Bottom, Right }`, `KeyModEdge { W, A, S, D }` (`to_edge`: `W => Top`, `A => Left`, `S => Bottom`, `D => Right`), `Direction { Up, Down, Left, Right }`, `MoveCause { Placed, Resized, Pushed, Slid, Settled, Moved }`, `Move { pub tile: TileId, pub from: Rect, pub to: Rect, pub cause: MoveCause }`, and `LayoutError { NoFit, Blocked, TileNotFound(TileId), InvalidRect }`.
     - `AspectProfile { SuperUltrawide32x9, Wide21x9, Standard16x9 }` with `AspectProfile::from_dimensions(width_px: u32, height_px: u32) -> Self`:
       - `width_px == 0 || height_px == 0` or `width_px * 10 >= height_px * 26` (`aspect >= 2.6`, e.g. `5120×1440`) => `SuperUltrawide32x9` (`cols = 12`, `rows = 6`, `default_rect = (0, 3, 3, 6)`, `min_span = (2, 2)`, `resize_step = (2, 2)`).
       - `height_px * 19 <= width_px * 10 < height_px * 26` (`1.9 <= aspect < 2.6`, e.g. `3440×1440`) => `Wide21x9` (`cols = 12`, `rows = 6`, `default_rect = (0, 3, 4, 6)`, `min_span = (2, 2)`, `resize_step = (2, 2)`).
       - `width_px * 10 < height_px * 19` (`aspect < 1.9`, e.g. `2560×1440`, `3840×2160`, `2560×1600`) => `Standard16x9` (`cols = 6`, `rows = 6`, `default_rect = (0, 3, 3, 6)`, `min_span = (2, 2)`, `resize_step = (2, 2)`).
     - `ZonePreset { Cockpit, TripleEqual, Dual16x9 }` returning full-height `12×6` preset rects `[(0,0,3,6),(3,0,9,6),(9,0,12,6)]`, `[(0,0,4,6),(4,0,8,6),(8,0,12,6)]`, and `[(0,0,6,6),(6,0,12,6)]`.
     - `pub fn lattice_to_pixels(rect: Rect, cols: i32, rows: i32, usable_x: i32, usable_y: i32, usable_w: u32, usable_h: u32) -> PixelRect`: converts bottom-left Y-up lattice `[x0, x1) × [y0, y1)` to top-left Y-down pixel coordinates `[x0, x1) × [rows - y1, rows - y0)` using monotonic boundary rounding `boundary(u, span, total) = ((u as i64 * total as i64 + (span as i64 / 2)) / span as i64) as i32` (exact `0` at `u = 0` and `total` at `u = span`) so adjacent tiles share exact pixel seams with zero 1 px gaps or overlaps on `5120 / 12`.
  3. `src/slippery.rs`:
     - `pub struct Layout` holding profile dimensions `(cols, rows)`, configurable `default_rect`, `min_span`, and deterministic ordered `Vec<Tile>`. Every mutating operation is pure (`&self -> Result<(Layout, Vec<Move>), LayoutError>`), atomic (commits nothing on error), and enforces postconditions (no pairwise overlaps, all tiles within `(0, 0, cols, rows)`, all tiles `>= min_span`). Also provide `Layout::from_tiles(profile, tiles) -> Result<Self, LayoutError>` and `remove(&self, id: TileId) -> Result<Layout, LayoutError>`.
     - `place(&self, id: TileId) -> Result<(Layout, Vec<Move>), LayoutError>`: rejects duplicate `id` with `Blocked`; tries `default_rect`, then scans integer positions top-row-first (`y = rows - h` down to `0`) and left-to-right (`x = 0` to `cols - w`) at default span, stepping down size ladder to `(2, 2)` before returning `Err(LayoutError::NoFit)`.
     - `resize(&self, id: TileId, edge: Edge, direction: Direction) -> Result<(Layout, Vec<Move>), LayoutError>`: snaps `edge` to the next 2-unit resize-grid line in `direction` (e.g. `3 -> 4 -> 6`), enforces `min_span` (`2×2`) and bounds (`Blocked` otherwise), never moves neighbors when shrinking, and when growing displaces overlapped tiles in strict `TILER_SPEC.md` §4.2 order: (1) cascading push in `direction` if in bounds, (2) else perpendicular sideways slide away from active tile by minimum clearance (tie-breaking toward nearest screen side per §8 #2) with recursive displacement, (3) downward `-y` settle onto `y = 0` or a supporting tile strictly for tiles moved during this operation; returns `Err(LayoutError::Blocked)` if any displaced tile has no valid placement.
     - `move_tile(&self, id: TileId, direction: Direction) -> Result<(Layout, Vec<Move>), LayoutError>` & `edge_jump(&self, id: TileId, direction: Direction) -> Result<(Layout, Vec<Move>), LayoutError>`: implements slot-jump by active tile span with `-delta` opposite-vector cascade (returning `Blocked` if any shifted tile leaves bounds or overlaps the moved active tile, without gravity/settle) and repeated move with clamped final edge step per §4.3–4.4.

Must still work:
  - `components/tycho-tiler/nebulous.component.toml` and `.rocket/components/tycho-tiler.toml` remain valid under `rktb --path . audit --strict`.

Drops: none

Tests:
  - `t1_resize_slide_and_settle` through `t12_move_blocked_at_screen_edge` in `src/slippery.rs`: setup exact `12×6` tile coordinates from `TILER_SPEC.md` §7 T1–T12 -> assert exact resulting tile rectangles or `Err(LayoutError::Blocked | LayoutError::NoFit)`.
  - `adaptive_profiles_and_5120_pixel_seam_exactness` in `src/grid.rs`: pass `5120×1440`, `3440×1440`, and `2560×1440` into `AspectProfile::from_dimensions` and convert contiguous tiles spanning `x = 0..12` on `5120×1440` via `lattice_to_pixels` -> adjacent `x + width` equals next tile's `x` and rightmost edge equals `5120`.
  - `cargo_toml_has_zero_wayland_or_smithay_deps` in `src/lib.rs`: read `Cargo.toml` via `env!("CARGO_MANIFEST_DIR")` -> assert none of `wayland`, `smithay`, `cosmic`, `gtk`, or `winit` appear as dependencies.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-tiler && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct Layout' components/tycho-tiler/src/slippery.rs && grep -qE 'fn t1_resize_slide_and_settle' components/tycho-tiler/src/slippery.rs && grep -qE 'fn t12_move_blocked_at_screen_edge' components/tycho-tiler/src/slippery.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1B: Implement `tycho-tiler` Sticky Tiles, Startup Profile Resolver & Property Tests (`FEAT-0028`, `TASK-0009`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 1B: Extend `components/tycho-tiler` with Sticky Tiles modifier-activated magnetic `snap`, `EdgeBond` coupled seam resizing, deterministic map-order `StartupRule` resolution, and `proptest` layout invariants (`Advances: FEAT-0028, TASK-0009`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-tiler/Cargo.toml
  - components/tycho-tiler/Cargo.lock
  - components/tycho-tiler/src/lib.rs
  - components/tycho-tiler/src/sticky.rs (NEW)
  - components/tycho-tiler/src/profile.rs (NEW)
READ_ONLY_REFS:
  - TILER_SPEC.md:83-96 (Sticky Tiles snap & EdgeBond, Startup Profile)
  - TILER_SPEC.md:116-121 (Crate Rules & Property Test Postconditions)
  - components/tycho-tiler/src/grid.rs:1-200 (Rect, PixelRect, TileId, GroupId, Edge, LayoutError)
  - components/tycho-tiler/src/slippery.rs:1-300 (Layout operations for proptest)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Keep runtime `[dependencies]` strictly free of Wayland, Smithay, Cosmic, GTK, or X11 crates (`proptest` allowed in `[dev-dependencies]` only).

[PRE_GATE]
test -f components/tycho-tiler/src/slippery.rs

[MUTATION_SPEC]
Goal: Complete `tycho-tiler` with floating Sticky Tiles (`snap` + optional `EdgeBond` coupled seam resize), deterministic 0-based map-order `StartupRule` resolution, and `proptest` verification of non-overlap, bounds, atomicity, and determinism (`Advances: FEAT-0028, TASK-0009`).

Contract & Behavior:
  1. `components/tycho-tiler/Cargo.toml` & `src/lib.rs`: Add `proptest = "1"` under `[dev-dependencies]` only, and export `pub mod sticky;` and `pub mod profile;` (re-exporting core Sticky and Startup types at crate root).
  2. `src/sticky.rs` (Sticky Tiles Floating Snap & `EdgeBond` Coupled Resize):
     - `SnapMode { Free, ScreenEdgesOnly, MagneticAll }` (`Free` leaves drag position untouched; `ScreenEdgesOnly` snaps within `<= threshold_px` to screen inner edges; `MagneticAll` — held Sticky modifier — snaps within `<= threshold_px` to screen inner edges, other tiled/floating window outer edges, and active grid pixel lines).
     - `SnapTargets { pub screen_bounds: PixelRect, pub window_rects: Vec<PixelRect>, pub vertical_grid_lines: Vec<i32>, pub horizontal_grid_lines: Vec<i32> }` with helper `SnapTargets::with_lattice_lines(screen_bounds: PixelRect, cols: i32, rows: i32, window_rects: Vec<PixelRect>) -> Self`.
     - `pub fn snap(rect: PixelRect, targets: &SnapTargets, threshold_px: u32, mode: SnapMode) -> PixelRect`: preserves `rect.width` and `rect.height`; per axis independently selects the candidate delta with minimal `|delta| <= threshold_px`, breaking ties deterministically (`screen_bounds` > `window_rects` > `grid_lines`, then smaller coordinate).
     - `FloatingWindow { pub id: TileId, pub rect: PixelRect, pub group: Option<GroupId> }`:
       - `pub fn bond_touching(windows: &mut [FloatingWindow], a: TileId, b: TileId, group: GroupId) -> bool`: assigns shared `group` (merging existing group IDs if one already has a `GroupId`) only when `a` and `b` share an exact collinear seam (`a.right == b.left`, `a.left == b.right`, `a.bottom == b.top`, or `a.top == b.bottom`) with positive orthogonal overlap.
       - `pub fn resize_floating_seam(windows: &[FloatingWindow], id: TileId, edge: Edge, delta_px: i32, min_size: (u32, u32), screen_bounds: PixelRect) -> Result<Vec<FloatingWindow>, LayoutError>`: moves `id`'s `edge` by `delta_px`; if `id` belongs to a `GroupId`, every window in that same `GroupId` sharing that exact pre-resize seam coordinate moves its opposing touching edge by `delta_px` so zero gap/overlap remains along the seam; aborts atomically with `Err(LayoutError::Blocked)` if `id` or any coupled neighbor violates `min_size` or leaves `screen_bounds`, leaving unbonded windows untouched.
  3. `src/profile.rs` (Startup Profile Resolver & Property Suite):
     - `StartupRule { pub app_id: String, pub title_substring: Option<String>, pub rect: Rect, pub workspace: u32, pub command: Option<String> }` and `StartupPlacement { pub rect: Rect, pub workspace: u32 }`.
     - `pub fn resolve_startup(rules: &[StartupRule], app_id: &str, title: Option<&str>, nth_window_of_app: usize) -> Option<StartupPlacement>`: matches exact `app_id` and optional `title_substring` (requires `title.is_some_and(|t| t.contains(sub))` when `Some`) and returns the `nth_window_of_app`-th matching rule's `(rect, workspace)` in slice order.
     - Property tests (`proptest!`) over sequences of `place`, `resize`, `move_tile`, `edge_jump`, and `remove` across `SuperUltrawide32x9`, `Wide21x9`, and `Standard16x9` asserting: zero pairwise overlaps, all rects in bounds and `>= min_span`, failed calls preserve original `Layout`, and repeated execution is deterministic.

Must still work:
  - All `STEP 1A` Slippery Tiles T1–T12 tests, pixel seam rounding tests, and zero-Wayland/Smithay dependency test continue to pass unchanged.

Drops: none

Tests:
  - `sticky_snap_modes_free_screen_and_magnetic`: drag floating `400×300` rect within `12 px` of screen edge, neighbor window edge, and `5120×1440` grid line (`threshold = 16`) -> `Free` keeps exact coords, `ScreenEdgesOnly` snaps only near screen border, `MagneticAll` sticks flush to neighbor edge and grid line with zero overlap.
  - `edge_bond_coupled_seam_resize_and_min_size_block`: bond two touching floating windows at `x = 1280`, resize left window's `Edge::Right` by `+120` -> left widens by `120`, right shrinks from left by `120` preserving `x = 1400` seam while third unbonded window stays unchanged; resizing past `min_size` returns `Err(LayoutError::Blocked)` without partial mutation.
  - `startup_profile_nth_window_map_order`: configure two `app_id = "org.example.Term"` rules on workspaces `1` and `2` -> `nth = 0` resolves first rect, `nth = 1` resolves second rect, `nth = 2` returns `None`.
  - `prop_slippery_sequences_preserve_invariants`: `proptest` running `>= 100` random multi-step operation sequences -> all postconditions and determinism hold.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-tiler && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn snap' components/tycho-tiler/src/sticky.rs && grep -qE 'pub fn resolve_startup' components/tycho-tiler/src/profile.rs && grep -qE 'fn prop_slippery_sequences_preserve_invariants' components/tycho-tiler/src/profile.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1C: Retire `CLAUDE.md`, Bootstrap `tycho-compositor` Package & Implement Layout Bridge + Unix-Socket IPC (`FEAT-0023`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 1C: Fold `CLAUDE.md` rules into `AGENTS.md` and remove `CLAUDE.md`, scaffold `components/tycho-compositor` linking `tycho-tiler` directly, and implement `WorkspaceSet` layout/overflow/fullscreen management plus versioned Unix-socket `IpcServer` (`Advances: FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - CLAUDE.md
  - AGENTS.md
  - README.md
  - components/tycho-compositor/README.md
  - components/tycho-compositor/Cargo.toml (NEW)
  - components/tycho-compositor/Cargo.lock (NEW)
  - components/tycho-compositor/src/lib.rs (NEW)
  - components/tycho-compositor/src/layout_bridge.rs (NEW)
  - components/tycho-compositor/src/ipc.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:10-46 (Core Principles, Principle 7 `tycho-tiler` library carve-out, Compositor Scope)
  - TILER_SPEC.md:97-115 (Fullscreen Policy, Overflow Policy, Compositor Duties)
  - components/tycho-tiler/src/lib.rs:1-120 (public `tycho-tiler` API)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Never create a root `Cargo.toml`. Do not edit `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.tracker/*`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/tycho-tiler/Cargo.toml && test -f components/tycho-tiler/src/sticky.rs

[MUTATION_SPEC]
Goal: Remove `CLAUDE.md` in favor of a self-contained `AGENTS.md`, create the standalone `components/tycho-compositor` package linking `tycho-tiler` as a Rust library, and deliver compositor-side workspace/overflow/fullscreen orchestration (`WorkspaceSet`) plus the versioned newline-delimited JSON Unix-socket IPC server (`TYCHO_COMPOSITOR_SOCK`) (`Advances: FEAT-0023`).

Contract & Behavior:
  1. Governance & documentation alignment (`CLAUDE.md`, `AGENTS.md`, `README.md`, `components/tycho-compositor/README.md`):
     - Delete `CLAUDE.md`.
     - Update `AGENTS.md` (removing `Read CLAUDE.md before making any changes.`) so it self-contains all active project invariants: zero root `Cargo.toml` workspace, `tycho-compositor` permitted to link pure-Rust `tycho-tiler = { path = "../tycho-tiler" }` directly while all separate desktop processes interact strictly via Wayland/D-Bus/IPC/`tycho-control` contracts, `tycho-tiler` zero Wayland/Smithay/Cosmic deps, per-component Rust CI gates (`fmt`, `clippy -D warnings`, `test`), `rktb --path . audit --strict`, `docs/DE_ARCHITECTURE.md` authority + retired components, and phased `neb`/`orrery` rules.
     - Update `README.md` and `components/tycho-compositor/README.md` to reflect `tycho-compositor`'s direct `tycho-tiler` library dependency (with zero root Cargo workspace).
  2. `components/tycho-compositor/Cargo.toml`:
     - Standalone package `name = "tycho-compositor"`, `version = "0.1.0"`, linking `tycho-tiler = { path = "../tycho-tiler" }`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, and `thiserror = "2"` (or `"1"`).
  3. `src/layout_bridge.rs` (`WorkspaceSet`):
     - `OverflowPolicy { NextWorkspace, FloatWindow }` and `WindowMode { Tiled, Floating(PixelRect), Fullscreen { restore: Box<WindowMode> } }` (or non-recursive restore enum `SavedMode { Tiled, Floating(PixelRect) }`).
     - `pub struct WorkspaceSet`: tracks numbered workspaces (`1..=N`), active workspace index (starting at `1`), output logical dimensions + usable area `(usable_x, usable_y, usable_w, usable_h)` (default `5120×1440`), `OverflowPolicy`, `Vec<StartupRule>`, and per-`app_id` map-order count (`nth_window_of_app`).
     - Lone windows are **never** automatically fullscreen (`TILER_SPEC.md` §4.7): mapping a single window on `5120×1440` places it at top-left `3×3` (`1280×720`). Fullscreen applies only on explicit `set_fullscreen(id, true)` or `toggle_fullscreen(id)` (covering full output dimensions and restoring prior tiled/floating geometry on exit).
     - `map_window(&mut self, id: TileId, app_id: &str, title: Option<&str>) -> Vec<(TileId, u32, PixelRect)>`: checks `resolve_startup` first (using and incrementing `nth_window_of_app` for `app_id`); falls back to `Layout::place` on the target/active workspace; on `LayoutError::NoFit` either tries existing workspaces `1..=N` in order and creates trailing workspace `N + 1` (`OverflowPolicy::NextWorkspace`) or places centered as `Floating` (`OverflowPolicy::FloatWindow`).
     - Provides instant-snap geometry methods (`unmap_window`, `set_usable_area`, `switch_workspace`, `resize_active`, `move_active`, `edge_jump_active`, `toggle_floating`, `toggle_fullscreen`, `apply_zone_preset`, `snap_floating_drag`, `resize_floating_seam`) returning immediate `PixelRect` commits.
  4. `src/ipc.rs` (`TYCHO_COMPOSITOR_SOCK` Versioned Unix-Socket Protocol):
     - `pub const IPC_PROTOCOL_VERSION: u32 = 1;`, `pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";`, `pub const MAX_IPC_LINE_BYTES: usize = 65_536;`.
     - `IpcRequest { pub version: u32, pub command: IpcCommand }` with `IpcCommand` variants: `Ping`, `GetState`, `GetWorkspaces`, `GetOutputs`, `SwitchWorkspace { index: u32 }`, `ResizeActive { edge: Edge, direction: Direction }`, `MoveActive { direction: Direction }`, `EdgeJumpActive { direction: Direction }`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset { preset: ZonePreset }`, `SubscribeEvents`, `ExitSession`.
     - `IpcResponse` (`Ok { version: u32, payload: IpcPayload }` and `Error { version: u32, code: String, message: String }`) and `IpcEvent` (`WorkspaceChanged { active: u32 }`, `FocusChanged { window_id: Option<u64>, app_id: Option<String> }`, `OutputsChanged`, `ModifiersChanged { caps_lock: bool, num_lock: bool }`).
     - `pub struct IpcServer`: binds non-blocking `UnixListener` at `socket_path` (removing an existing path only if `UnixStream::connect` refuses connection, never unlinking a regular file or directory, and setting `0o600` socket permissions), polls incoming client requests + broadcasts `IpcEvent`s to subscribers via `poll_once`, rejects `version != 1` with `code = "unsupported_version"`, and rejects frames `> MAX_IPC_LINE_BYTES` with `code = "frame_too_large"` without panicking. Include synchronous client helper `send_ipc_request`.

Must still work:
  - `components/tycho-tiler` remains completely unchanged with zero Wayland/Smithay dependencies.
  - `rktb --path . audit --strict` exits `0` after removing `CLAUDE.md` and adding `components/tycho-compositor/Cargo.toml`.

Drops:
  - Retire `CLAUDE.md` (folding active governance rules into `AGENTS.md`).
  - Drop the cross-component Cargo path-dependency prohibition specifically for `tycho-compositor -> tycho-tiler` so `tycho-compositor` links `tycho-tiler` directly as a Rust library crate (keeping zero root `Cargo.toml` workspace and process/IPC isolation for all other components).

Tests:
  - `claude_md_removed_and_agents_self_contained` in `src/lib.rs`: verify `../../CLAUDE.md` does not exist and `../../AGENTS.md` exists without mentioning `CLAUDE.md`.
  - `lone_window_not_fullscreen_and_overflow_creates_spare_workspace` in `src/layout_bridge.rs`: map 1 window on `5120×1440` -> receives `(0, 0, 1280, 720)` (not fullscreen), toggle fullscreen on/off -> covers `5120×1440` then restores `(0, 0, 1280, 720)`, fill workspace 1 to capacity and map 1 more window -> automatically lands on workspace 2.
  - `ipc_unix_socket_roundtrip_and_guards` in `src/ipc.rs`: bind `IpcServer` in a unique `std::env::temp_dir()` subdirectory, send `Ping`, `GetWorkspaces`, `version = 99`, and an oversized `> 65536`-byte line -> valid commands return `IpcResponse::Ok`, `version = 99` returns `unsupported_version`, oversized frame returns `frame_too_large`, and subscribed client receives `WorkspaceChanged`.

[POST_GATE]
rktb --path . audit --strict && test ! -e CLAUDE.md && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct WorkspaceSet' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'pub struct IpcServer' components/tycho-compositor/src/ipc.rs && grep -qE 'fn claude_md_removed_and_agents_self_contained' components/tycho-compositor/src/lib.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1D: Bootstrap `tycho-compositor` Smithay Core (`xdg-shell`, Headless & Nested `winit` Backends) (`FEAT-0023`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 1D: Add `smithay` Wayland server core (`wl_compositor`, `wl_shm`, `wl_subcompositor`, `wl_seat`, `wl_output`, `wl_data_device_manager`, `xdg-shell`, `zxdg-decoration`, `zxdg-output`, damage tracking) plus `--backend headless` and nested `--backend winit` execution (`Advances: FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/state.rs (NEW)
  - components/tycho-compositor/src/shell.rs (NEW)
  - components/tycho-compositor/src/main.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:32-45 (Compositor Scope: In Scope & Out of Scope)
  - docs/DE_ARCHITECTURE.md:93-106 (Compositor Protocol Matrix Phase 1 rows)
  - components/tycho-compositor/src/layout_bridge.rs:1-260 (WorkspaceSet)
  - components/tycho-compositor/src/ipc.rs:1-260 (IpcServer)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Zero animations, blur shaders, media codecs, or shell chrome in `tycho-compositor`. Do not enable `renderer_pixman` or `libinput`/`libseat` in default Cargo features so container and host default builds succeed without missing `.pc` headers.

[PRE_GATE]
test -f components/tycho-compositor/src/layout_bridge.rs && test -f components/tycho-compositor/src/ipc.rs

[MUTATION_SPEC]
Goal: Turn `tycho-compositor` into a working `smithay` Wayland compositor binary and library advertising core Phase 1 Wayland globals and `xdg-shell` toplevel/popup lifecycle with instant-snap `WorkspaceSet` geometry in both `--backend headless` and nested `--backend winit` modes (`Advances: FEAT-0023`).

Contract & Behavior:
  1. `components/tycho-compositor/Cargo.toml`:
     - Add `smithay` (`0.7`, `default-features = false`, `features = ["wayland_frontend", "desktop"]`), `wayland-server`, `calloop`, `tracing`, and `tracing-subscriber` (plus `wayland-client` / `wayland-protocols` in `[dev-dependencies]` if needed for round-trip tests).
     - Define Cargo features: `default = ["winit-backend"]`, `winit-backend = ["smithay/backend_winit", "smithay/backend_egl", "smithay/renderer_glow"]`, and placeholder `drm-kms = []` (populated in `STEP 1E`).
  2. `src/state.rs` & `src/shell.rs` (`TychoCompositorState` & `smithay` Delegates):
     - `pub struct TychoCompositorState` owning `DisplayHandle`, `Space<Window>`, `PopupManager`, `CompositorState`, `ShmState`, `OutputManagerState` (`with_xdg_output`), `SeatState<Self>` + `Seat<Self>` (keyboard + pointer), `DataDeviceState`, `XdgShellState`, `XdgDecorationState`, `OutputDamageTracker`, `WorkspaceSet`, `Option<IpcServer>`, `running: bool`, and monotonic `TileId` allocation per mapped `ToplevelSurface`.
     - Implement required Smithay handler traits and `delegate_compositor!`, `delegate_shm!`, `delegate_output!`, `delegate_seat!`, `delegate_data_device!`, `delegate_xdg_shell!`, `delegate_xdg_decoration!` macros in `src/shell.rs` (including subsurface commit and buffer/damage propagation).
     - On `new_toplevel`: allocate `TileId`, compute initial `PixelRect` via `WorkspaceSet::map_window` (reading `app_id` / `title` from XDG surface state when available), set pending `ToplevelSurface` size + `Activated` + server-side/borderless decoration mode, call `send_configure()`, and map `Window` into `Space<Window>` at `(rect.x, rect.y)` immediately (**zero animation timers**). On `toplevel_destroyed`, unmap from `Space<Window>` and `WorkspaceSet`.
  3. `src/main.rs` (CLI Entry Point & Backends):
     - Parse CLI flags `--backend <headless|winit|drm>` (default `winit` when `DISPLAY`/`WAYLAND_DISPLAY` is set, else `headless`), `--width <u32>` (default `5120`), `--height <u32>` (default `1440`), `--socket <PATH>`, and `--check-init` (initializes `EventLoop`, `Display`, Wayland listening socket, `Output`, and `IpcServer`, runs one non-blocking dispatch tick, and exits `0`).
     - `--backend headless`: binds Wayland socket (`ListeningSocketSource`) + `IpcServer`, creates virtual `Output` at `--width × --height @ 120_000 mHz`, logs `WAYLAND_DISPLAY` and `TYCHO_COMPOSITOR_SOCK`, and pumps `calloop::EventLoop` until `ExitSession` or signal.
     - `--backend winit` (`#[cfg(feature = "winit-backend")]`): initializes `smithay::backend::winit::init()`, creates output matching window size, handles `WinitEvent::Resized` (updating `Output` + `WorkspaceSet` usable area), `WinitEvent::Redraw` (damage-tracked `GlowRenderer` render + frame callbacks), and `WinitEvent::CloseRequested` -> clean exit.

Must still work:
  - All `STEP 1C` `layout_bridge`, `ipc`, and `claude_md_removed_and_agents_self_contained` tests continue to pass.

Drops: none

Tests:
  - `headless_compositor_advertises_core_and_xdg_globals` in `src/shell.rs`: construct `TychoCompositorState` + `Display` on `5120×1440`, connect an in-process Wayland client (`UnixStream::pair` + `DisplayHandle::insert_client` or listening socket in temp dir) and round-trip `wl_registry` -> confirm `wl_compositor`, `wl_subcompositor`, `wl_shm`, `wl_seat`, `wl_output`, `wl_data_device_manager`, `xdg_wm_base`, `zxdg_output_manager_v1`, and `zxdg_decoration_manager_v1` are all advertised.
  - `check_init_headless_bootstrap_succeeds` in `src/state.rs`: invoke headless initialization helper with temp `XDG_RUNTIME_DIR` / socket path -> binds Wayland + IPC sockets, ticks `EventLoop` once without error, and cleans up cleanly.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct TychoCompositorState' components/tycho-compositor/src/state.rs && grep -qE 'delegate_xdg_shell!' components/tycho-compositor/src/shell.rs && grep -qE 'fn headless_compositor_advertises_core_and_xdg_globals' components/tycho-compositor/src/shell.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1E: Add Multi-Output/HiDPI Config, Unified Input Routing & Feature-Gated DRM/KMS Backend (`FEAT-0023`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 1E: Implement multi-output/HiDPI configuration, zero-animation `FramePacer`, unified `Meta+WASD+Arrow` input/chord routing, and Cargo feature-gated `drm-kms` (`DRM/KMS` + `GBM/EGL` + `libseat` + `libinput` + `udev`) backend (`Advances: FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/output_config.rs (NEW)
  - components/tycho-compositor/src/input.rs (NEW)
  - components/tycho-compositor/src/drm_backend.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:34-40 (Display/Output Management, Unified Input & Seat Routing)
  - TILER_SPEC.md:54-68 (Meta + W/A/S/D + Arrow edge-selection & resize semantics)
  - components/tycho-compositor/src/state.rs:1-240 (TychoCompositorState)
  - components/tycho-compositor/src/ipc.rs:1-260 (IpcEvent::ModifiersChanged)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Keep `drm-kms` out of `default` Cargo features so `cargo clippy/test --workspace` succeeds before `[USER] 1G` installs host `libinput-dev`/`libseat-dev`. Zero animations or interpolation curves.

[PRE_GATE]
test -f components/tycho-compositor/src/state.rs && test -f components/tycho-compositor/src/shell.rs

[MUTATION_SPEC]
Goal: Deliver backend-agnostic multi-output/HiDPI layout, VBlank frame pacing, and unified `Meta+WASD+Arrow` / Sticky-modifier input translation (compiled and unit-tested unconditionally), plus the `#[cfg(feature = "drm-kms")]` Smithay `DRM/KMS + GBM/EGL + libseat + libinput + udev` TTY session backend (`Advances: FEAT-0023`).

Contract & Behavior:
  1. `components/tycho-compositor/Cargo.toml`:
     - Populate optional feature `drm-kms = ["smithay/backend_drm", "smithay/backend_gbm", "smithay/backend_egl", "smithay/backend_udev", "smithay/backend_libinput", "smithay/backend_session_libseat", "smithay/renderer_glow"]` (remaining non-default).
  2. `src/output_config.rs` (Always Compiled — Multi-Output, HiDPI & Frame Pacing):
     - `OutputProfileConfig { pub connector: String, pub physical_px: (u32, u32), pub refresh_mhz: u32, pub scale: f64, pub position: Option<(i32, i32)> }`: rejects non-finite or `<= 0.0` scale with structured error, computes logical size `((w as f64 / scale).round().max(1.0) as u32, (h as f64 / scale).round().max(1.0) as u32)`, resolves `AspectProfile::from_dimensions(logical_w, logical_h)`, and `arrange_outputs(configs) -> Result<Vec<ResolvedOutput>, OutputConfigError>` auto-places `position: None` outputs left-to-right with zero logical overlap while rejecting overlapping explicit positions.
     - `pub struct FramePacer`: computes VBlank period from `refresh_mhz` (clamped `>= 1_000 mHz`), tracks `pending_vblank: bool` and monotonic frame counter, and decides immediate commit vs wait-for-VBlank with **zero** geometry interpolation.
  3. `src/input.rs` (Always Compiled — Unified Input Pipeline & Chord State):
     - `CompositorAction` enum covering `ResizeEdge(Edge, Direction)`, `MoveTile(Direction)`, `EdgeJump(Direction)`, `SwitchWorkspace(u32)`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset(ZonePreset)`, and `ExitSession`.
     - `pub struct InputRouter`: single backend-agnostic state machine accepting key press/release (`Keysym` / keycode + modifier booleans `logo/meta`, `shift`, `ctrl`, `alt`, `caps_lock`, `num_lock`) and pointer motion/button events:
       - Tracks held `W`/`A`/`S`/`D` keys while `Meta` (`logo`) is down: pressing `Up`/`Down`/`Left`/`Right` while `Meta + W/A/S/D` is held emits `CompositorAction::ResizeEdge(edge, dir)` (`W => Top`, `A => Left`, `S => Bottom`, `D => Right`).
       - Without `W/A/S/D` held: `Meta + Arrow` emits `MoveTile(dir)`, `Meta + Shift + Arrow` emits `EdgeJump(dir)`, `Meta + F` emits `ToggleFullscreen`, `Meta + Space` emits `ToggleFloating`, `Meta + 1..=9` emits `SwitchWorkspace(1..=9)`, `Meta + Shift + Q` emits `ExitSession`.
       - Exposes `snap_mode(&self) -> SnapMode`: returns `SnapMode::MagneticAll` when the Sticky modifier (`Meta + Shift` or explicit `sticky_mod_active`) is held during floating drag, else `SnapMode::Free`.
       - Detects `caps_lock` / `num_lock` transitions and returns `Option<IpcEvent::ModifiersChanged>` so OSD/IPC subscribers stay in sync.
  4. `src/drm_backend.rs` (Mode Selection + `#[cfg(feature = "drm-kms")]` Hardware Backend):
     - Always-compiled `DrmModeCandidate { pub size_px: (u32, u32), pub refresh_mhz: u32, pub preferred: bool }` and `pub fn select_best_drm_mode(modes: &[DrmModeCandidate], target_px: Option<(u32, u32)>, target_mhz: Option<u32>) -> Option<DrmModeCandidate>`.
     - Under `#[cfg(feature = "drm-kms")]`: `pub fn run_drm_compositor(...) -> Result<(), DrmBackendError>` initializing `LibSeatSession`, `UdevBackend` primary GPU discovery, `LibinputInputBackend` (handling `SessionEvent::PauseSession` / `ActivateSession`), `DrmDevice` + `GbmDevice` + `EGLDisplay` + `GlowRenderer`, and VBlank callback scheduling via `FramePacer`. Under `#[cfg(not(feature = "drm-kms"))]`, `run_drm_compositor` returns a structured `DrmBackendError::FeatureDisabled` explaining how to build with `--features drm-kms`.

Must still work:
  - Default `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` succeed cleanly without `libinput-dev` or `libseat-dev` installed.

Drops: none

Tests:
  - `multi_output_hidpi_arrangement_and_frame_pacer` in `src/output_config.rs`: arrange primary `DP-1` (`5120×1440@120000mHz`, `scale = 1.0`) + secondary `DP-2` (`3840×2160@60000mHz`, `scale = 2.0`, `position = None`) -> `DP-1` resolves `SuperUltrawide32x9` at `(0, 0, 5120, 1440)` (`8_333_333 ns` period) and `DP-2` resolves `Standard16x9` at `(5120, 0, 1920, 1080)`; `scale = 0.0` returns error.
  - `meta_wasd_arrow_chords_and_caps_lock_events` in `src/input.rs`: drive `InputRouter` with `Meta + W + Up` -> `ResizeEdge(Top, Up)`, release `W` then `Meta + Right` -> `MoveTile(Right)`, `Meta + Shift + Right` -> `EdgeJump(Right)`, floating drag modifier check -> `SnapMode::MagneticAll`, and `caps_lock` flip -> emits `IpcEvent::ModifiersChanged { caps_lock: true, .. }`.
  - `drm_mode_selection_prefers_requested_5120x1440_120hz` in `src/drm_backend.rs`: pass multiple `DrmModeCandidate` entries -> selects exact `5120×1440@120000` over `60000` fallback, and falls back to `preferred = true` when no target is requested.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE '^drm-kms\s*=' components/tycho-compositor/Cargo.toml && grep -qE 'pub struct FramePacer' components/tycho-compositor/src/output_config.rs && grep -qE 'pub struct InputRouter' components/tycho-compositor/src/input.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1F: Add `zwlr_layer_shell_v1` Exclusive Zones & Wire Live `tycho-tiler` Instant-Snap Loop (`FEAT-0023`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 1F: Register `zwlr_layer_shell_v1` (`Background`, `Bottom`, `Top`, `Overlay` + exclusive zones) in `tycho-compositor` and wire `InputRouter`, Sticky pointer drag/resize, and live `TYCHO_COMPOSITOR_SOCK` commands into instant-snap `WorkspaceSet` commits (`Advances: FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/shell.rs
  - components/tycho-compositor/src/main.rs
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:96-106 (Shell layers `zwlr_layer_shell_v1` & Compositor IPC rows)
  - components/tycho-compositor/src/layout_bridge.rs:1-280 (WorkspaceSet usable area & instant-snap actions)
  - components/tycho-compositor/src/input.rs:1-240 (InputRouter & CompositorAction)
  - components/tycho-compositor/src/ipc.rs:1-280 (IpcServer, IpcCommand, IpcEvent)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Zero layout animations, zero shell widget UI inside the compositor, and zero edits to `components/tycho-tiler/*`.

[PRE_GATE]
test -f components/tycho-compositor/src/input.rs && test -f components/tycho-compositor/src/output_config.rs

[MUTATION_SPEC]
Goal: Complete Phase 1 `tycho-compositor` integration by adding `zwlr_layer_shell_v1` layer surfaces with automatic usable-area exclusive-zone recalculation and wiring keyboard `InputRouter` chords, floating Sticky pointer snap/`EdgeBond` resize, and live `TYCHO_COMPOSITOR_SOCK` IPC requests/events to instant-snap `tycho-tiler` commits (`Advances: FEAT-0023`).

Contract & Behavior:
  1. `src/shell.rs` & `src/state.rs` (`zwlr_layer_shell_v1` & Exclusive Zone Re-Snap):
     - Add `WlrLayerShellState` to `TychoCompositorState` and implement `WlrLayerShellHandler` + `delegate_layer_shell!(TychoCompositorState)` in `src/shell.rs` supporting `Layer::Background`, `Layer::Bottom`, `Layer::Top`, and `Layer::Overlay`.
     - Whenever a layer surface maps, commits updated anchor/size/`exclusive_zone`, or unmaps on an `Output`: call `layer_map_for_output(&output).arrange()`, read `non_exclusive_zone()`, update `WorkspaceSet::set_usable_area`, and immediately commit updated `PixelRect` positions and `ToplevelSurface` pending sizes to all tiled windows on that output (**zero animation frames**).
     - Honor `KeyboardInteractivity::Exclusive` on `Overlay` and `Top` layer surfaces when assigning keyboard focus so future `launcher` and `lock` surfaces receive keys cleanly.
  2. `src/state.rs` & `src/main.rs` (Unified Action Dispatcher, Sticky Pointer Drag & Live IPC):
     - Own `InputRouter` on `TychoCompositorState` and expose `pub fn apply_action(&mut self, action: CompositorAction) -> Vec<(TileId, u32, PixelRect)>` shared by both `winit`/`drm` input handlers and `IpcServer` command dispatch (`ResizeActive`, `MoveActive`, `EdgeJumpActive`, `SwitchWorkspace`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset`, `ExitSession`).
     - Every geometry-changing action updates `Space<Window>` element locations + `ToplevelSurface` pending size configures immediately and broadcasts `IpcEvent::WorkspaceChanged` / `FocusChanged` to subscribed IPC clients; `ExitSession` sets `running = false` for clean loop termination.
     - Provide pointer floating move/resize helpers on `TychoCompositorState` calling `WorkspaceSet::snap_floating_drag` with `self.input_router.snap_mode()` (`MagneticAll` when Sticky modifier held, `Free` otherwise) and `WorkspaceSet::resize_floating_seam` for `EdgeBond`-grouped floating windows.
     - Wire `IpcServer::poll_once` into the `calloop` event loop in `src/main.rs` (`headless`, `winit`, and `drm` runners) so external clients can query live workspaces/outputs/focus and dispatch actions over `TYCHO_COMPOSITOR_SOCK`.

Must still work:
  - All `STEP 1C`–`1E` unit and Wayland global tests pass unchanged; `--check-init` still exits `0`.

Drops: none

Tests:
  - `layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles` in `src/shell.rs`: verify `zwlr_layer_shell_v1` global is advertised to a Wayland client on `5120×1440`, apply a top `32 px` exclusive zone (`usable = (0, 32, 5120, 1408)`), confirm a mapped top-left `3×3` window instantly snaps from `(0, 0, 1280, 720)` to `(0, 32, 1280, 704)` with zero overlap into `y = 0..32`, and restores `(0, 0, 1280, 720)` when the exclusive zone clears.
  - `live_keybind_and_ipc_resize_commit_instant_snap` in `src/state.rs`: map 3 windows matching `TILER_SPEC.md` T1 (`a`, `b`, `c`) on `5120×1440`, trigger `Meta + W + Up` through `InputRouter` -> `apply_action` AND query/dispatch via `IpcServer` -> verify all 3 windows immediately settle to T1 pixel coordinates (`a` `(0, 720, 1707, 720)` / bottom-left `(0,0,4,4)` mapped to `5120×1440` Y-down) and subscribed IPC client receives `WorkspaceChanged`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'delegate_layer_shell!' components/tycho-compositor/src/shell.rs && grep -qE 'fn layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles' components/tycho-compositor/src/shell.rs && grep -qE 'fn live_keybind_and_ipc_resize_commit_instant_snap' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 1G: Install Host DRM/Seat/Input Dev Headers & Run `--all-features` Verification (`FEAT-0023`)

* **Operator Action (`manual`, after `STEP 1F`):**
  1. Install missing host C headers required by `smithay`'s `drm-kms` feature (`libinput`, `libseat`, `libdisplay-info`):
     ```bash
     sudo apt install -y libinput-dev libseat-dev libdisplay-info-dev
     ```
  2. Run full-feature `tycho-compositor` CI gates (compiling and testing `#[cfg(feature = "drm-kms")]` hardware FFI glue):
     ```bash
     cd /srv/devshare/Project-Tycho/components/tycho-compositor
     cargo fmt --all -- --check
     cargo clippy --workspace --all-targets --all-features -- -D warnings
     cargo test --workspace --all-features
     ```
  3. Optional nested `winit` smoke run inside active Wayland session:
     ```bash
     cargo run --manifest-path /srv/devshare/Project-Tycho/components/tycho-compositor/Cargo.toml -- --backend winit --width 1920 --height 1080
     ```

### STEP 1I: Close Transitive Collinear Seam Component in `tycho-tiler` `resize_floating_seam` (`BUG-0015`, `TASK-0009`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 1I: Traverse the full transitive connected seam component in `tycho_tiler::resize_floating_seam` so 3+ bonded floating windows forming a T-junction or staircase seam resize atomically with zero overlap and zero gap (`BUG-0015`, `TASK-0009`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-tiler/src/sticky.rs
READ_ONLY_REFS:
  - components/tycho-tiler/src/sticky.rs:240-339 (apply_edge_delta, shares_opposing_seam, resize_floating_seam)
  - components/tycho-tiler/src/sticky.rs:412-462 (edge_bond_coupled_seam_resize_and_min_size_block)
  - components/tycho-tiler/Cargo.toml:1-20 (zero Wayland/Smithay/Cosmic purity invariant)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-tiler/Cargo.toml`, `components/tycho-compositor/*`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Guarantee `tycho_tiler::resize_floating_seam` preserves the Sticky Tiles zero-gap / zero-overlap coupled-seam invariant across 3+ bonded windows in a `GroupId` forming T-junctions or multi-segment seams, aborting atomically if any transitive seam member violates `min_size` or `screen_bounds`.

Contract & Behavior:
  1. `components/tycho-tiler/src/sticky.rs` (`pub fn resize_floating_seam(windows: &[FloatingWindow], id: TileId, edge: Edge, delta_px: i32, min_size: (u32, u32), screen_bounds: PixelRect) -> Result<Vec<FloatingWindow>, LayoutError>`):
     - Preserve the exact public function signature, `FloatingWindow` / `GroupId` types, and ungrouped behavior (`target.group == None` resizes `id` alone).
     - When `target.group` is `Some(group)`: discover the **transitive connected seam component** of windows in `windows` having `w.group == Some(group)` along `target.rect`'s pre-resize `edge` coordinate line (`S`):
       - Seed BFS/DFS with `(target_idx, edge)`.
       - From each visited `(curr_idx, curr_edge)`, visit every unvisited window `other_idx` with `w.group == Some(group)` where `shares_opposing_seam(windows[curr_idx].rect, curr_edge, windows[other_idx].rect)` returns `Some(opposing_edge)`, recording `(other_idx, opposing_edge)` in the component and pushing it onto the worklist so both opposing-side neighbors and same-side collinear split siblings connected through an opposing neighbor are discovered.
       - Do NOT include windows with `group != Some(group)` or same-group windows on the same infinite line `S` whose orthogonal interval is disconnected from `target_idx`'s connected component.
       - Apply `apply_edge_delta(windows[member_idx].rect, member_edge, delta_px, min_size, screen_bounds)` to every `(member_idx, member_edge)` in the discovered component. If `id` or ANY member in the component fails `min_size` or `screen_bounds`, return `Err(LayoutError::Blocked)` without partial mutation.

Must still work:
  - Existing 2-window `edge_bond_coupled_seam_resize_and_min_size_block`, `sticky_snap_modes_free_screen_and_magnetic`, `snap_tie_breaks_screen_over_window_over_grid_then_smaller_coord`, and all `proptest` invariants in `tycho-tiler` continue to pass unchanged.

Drops: none

Tests:
  - `t_junction_transitive_seam_resize_and_atomic_block` in `components/tycho-tiler/src/sticky.rs`: construct `W1 = (0, 0, 500, 500)`, `W2 = (500, 0, 500, 250)`, `W3 = (500, 250, 500, 250)` bonded in `GroupId(9)`, plus a disconnected `W4 = (500, 700, 500, 200)` also in `GroupId(9)` on `5120×1440`:
    1. `resize_floating_seam(&windows, W2, Edge::Left, 100, (200, 150), px(0, 0, 5120, 1440))` -> `W1 = (0, 0, 600, 500)`, `W2 = (600, 0, 400, 250)`, `W3 = (600, 250, 400, 250)` (zero overlap/gap along `x = 600`), while disconnected `W4` remains `(500, 700, 500, 200)`.
    2. `resize_floating_seam(&windows, W2, Edge::Left, -100, (200, 150), px(0, 0, 5120, 1440))` -> `W1 = (0, 0, 400, 500)`, `W2 = (400, 0, 600, 250)`, `W3 = (400, 250, 600, 250)`.
    3. Shrink `W3` to `(500, 250, 250, 250)` and call `resize_floating_seam(&windows, W2, Edge::Left, 100, (200, 150), px(0, 0, 5120, 1440))` -> returns `Err(LayoutError::Blocked)` atomically because transitive sibling `W3` would shrink to width `150 < 200`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-tiler && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'fn t_junction_transitive_seam_resize_and_atomic_block' components/tycho-tiler/src/sticky.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1J: Harden `IpcServer` Framing & Write Queues and Add `WorkspaceSet` Output/Focus Helpers (`BUG-0016`, `BUG-0009`, `BUG-0010`, `BUG-0011`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 1J: Enforce hard per-client IPC read caps, accept exact `65536`-byte lines, buffer non-blocking IPC writes, emit IPC mutation events, and add `WorkspaceSet` `set_output_dimensions`, `set_window_app_id`, and `focus_window` helpers (`BUG-0016`, `BUG-0009`, `BUG-0010`, `BUG-0011`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/ipc.rs
  - components/tycho-compositor/src/layout_bridge.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/ipc.rs:140-315 (IpcServer, poll_once, broadcast_event)
  - components/tycho-compositor/src/ipc.rs:430-560 (handle_line, write_json_line)
  - components/tycho-compositor/src/layout_bridge.rs:85-355 (WorkspaceSet, map_window, set_usable_area, switch_workspace)
  - components/tycho-compositor/src/state.rs:380-396 (apply_action event ordering reference)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-compositor/src/state.rs`, `shell.rs`, `main.rs`, `input.rs`, `drm_backend.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Make `IpcServer` memory-safe against pipelined un-terminated payloads, accept exact `65536`-byte frames, survive `WouldBlock` socket backpressure without truncating JSON or dropping active subscribers, emit consistent `WorkspaceChanged`/`FocusChanged` events on IPC mutations, and expose output-dimension, `app_id`, and focus helpers on `WorkspaceSet`.

Contract & Behavior:
  1. `components/tycho-compositor/src/ipc.rs` (`BUG-0016`, `BUG-0011`):
     - Export `pub const MAX_IPC_WRITE_BUF_BYTES: usize = 262_144;` (keeping `MAX_IPC_LINE_BYTES = 65_536`).
     - **Bounded read framing (`poll_once`):**
       - Drain and handle complete `\n`-delimited lines iteratively so a pipelined valid line followed by an un-terminated payload cannot bypass the line cap.
       - A stripped line payload (after removing trailing `\n` and optional `\r`) of length `<= MAX_IPC_LINE_BYTES` (`65_536` bytes, i.e. up to `65_537` bytes with `\n` or `65_538` with `\r\n`) is valid and must be parsed normally.
       - If unparsed bytes remaining in `client.buf` without a `\n` exceed `MAX_IPC_LINE_BYTES + 2` (or a drained stripped line exceeds `MAX_IPC_LINE_BYTES`), queue/write `IpcResponse::Error { version: IPC_PROTOCOL_VERSION, code: "frame_too_large", .. }` and disconnect that client immediately so `client.buf` never grows without bound.
     - **Non-blocking outbound write buffering (`poll_once` & `broadcast_event`):**
       - Replace synchronous `stream.write_all` on non-blocking client and subscriber `UnixStream`s with per-peer outbound byte queues flushed via non-blocking `stream.write`:
         - Retain unwritten bytes on `ErrorKind::WouldBlock` / `ErrorKind::Interrupted` or partial writes (`Ok(n)` with `n < buf.len()`), flushing queued bytes at the start of subsequent `poll_once` and `broadcast_event` calls.
         - Drop a peer only on `Ok(0)`, hard I/O error, or when its queued outbound bytes exceed `MAX_IPC_WRITE_BUF_BYTES`.
     - **IPC mutation event parity (`handle_line` / `poll_once`):**
       - Record `prev_workspace = workspaces.active_workspace()` and `prev_focused = workspaces.focused_window()` before executing `SwitchWorkspace`, `ResizeActive`, `MoveActive`, `EdgeJumpActive`, `ToggleFloating`, `ToggleFullscreen`, or `ApplyZonePreset`.
       - On `Ok(commits)`: emit `IpcEvent::WorkspaceChanged { active: workspaces.active_workspace() }` first whenever `!commits.is_empty() || workspaces.active_workspace() != prev_workspace`, followed by `IpcEvent::FocusChanged { window_id: focused.map(|id| id.0), app_id }` whenever `workspaces.focused_window() != prev_focused || workspaces.active_workspace() != prev_workspace`.
  2. `components/tycho-compositor/src/layout_bridge.rs` (`BUG-0010`, `BUG-0009`, `BUG-0013` support):
     - Add `pub fn set_output_dimensions(&mut self, width: u32, height: u32) -> Vec<(TileId, u32, PixelRect)>` on `WorkspaceSet`:
       - Clamps `clamped_w = width.max(1)` and `clamped_h = height.max(1)`.
       - If `(self.usable_x, self.usable_y, self.usable_width, self.usable_height)` equaled `(0, 0, self.output_width, self.output_height)`, updates usable area to `(0, 0, clamped_w, clamped_h)`; otherwise clamps usable origin/dimensions inside `(0, 0, clamped_w, clamped_h)` with width/height `>= 1`.
       - Updates `self.output_width = clamped_w` and `self.output_height = clamped_h`, computes `new_profile = AspectProfile::from_dimensions(clamped_w, clamped_h)`, migrates empty workspaces (`Layout::new(new_profile)`) and occupied workspaces whose tile rects fit `new_profile` (`Layout::with_tiles(new_profile, ...)` while preserving incompatible occupied lattices without dropping windows), and returns updated `(TileId, u32, PixelRect)` commits for all managed windows (with `WindowMode::Fullscreen` returning `(0, 0, clamped_w, clamped_h)`).
     - Add `pub fn set_window_app_id(&mut self, id: TileId, app_id: &str) -> bool`: updates `record.app_id` if `id` exists and `record.app_id != app_id`, returning `true` when changed and `false` otherwise.
     - Add `pub fn focus_window(&mut self, id: TileId) -> bool`: if `id` is tracked on `self.active_workspace`, sets that workspace's `focused = Some(id)` and returns `true` if `focused` changed (`false` if already focused or not on `active_workspace`).

Must still work:
  - Existing `ipc_unix_socket_roundtrip_and_guards` in `src/ipc.rs`, all `layout_bridge.rs` unit tests, and `live_keybind_and_ipc_resize_commit_instant_snap` in `src/state.rs` pass unchanged.

Drops: none

Tests:
  - `ipc_exact_64k_frame_pipelined_cap_and_wouldblock_flush` in `components/tycho-compositor/src/ipc.rs`:
    1. Send a valid whitespace-padded JSON `Ping` request of exact length `MAX_IPC_LINE_BYTES` (`65_536`) bytes + `\n` -> receives `IpcResponse::Ok` (`Pong`).
    2. Send `"{\"version\":1,\"command\":{\"type\":\"ping\"}}\n"` concatenated with `MAX_IPC_LINE_BYTES + 64` non-newline bytes -> reads `Pong`, then receives `frame_too_large` error and EOF without unbounded buffer allocation.
    3. Saturate a non-blocking subscriber socket until `broadcast_event` encounters `WouldBlock`, then drain events while calling `poll_once` -> subscriber stays alive and decodes every queued JSON `IpcEvent` cleanly; verify IPC `ResizeActive` and `SwitchWorkspace` emit `WorkspaceChanged` and `FocusChanged`.
  - `set_output_dimensions_app_id_and_focus_helpers` in `components/tycho-compositor/src/layout_bridge.rs`: resize `WorkspaceSet` from `5120×1440` to `1920×1080` with a fullscreen window on workspace 1 and an empty workspace 2 -> `output_dimensions()` and fullscreen commit become `(1920, 1080)`, workspace 2 switches to `Standard16x9` (`6×6`), `set_window_app_id` updates `window_app_id`, and `focus_window` switches active-workspace focus and returns `true` then `false` on repeat.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub const MAX_IPC_WRITE_BUF_BYTES' components/tycho-compositor/src/ipc.rs && grep -qE 'pub fn set_output_dimensions' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'pub fn set_window_app_id' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'pub fn focus_window' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'fn ipc_exact_64k_frame_pipelined_cap_and_wouldblock_flush' components/tycho-compositor/src/ipc.rs && grep -qE 'fn set_output_dimensions_app_id_and_focus_helpers' components/tycho-compositor/src/layout_bridge.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1K: Defer `xdg_toplevel` Commit Mapping, Isolate Workspace `Space`, Sync Toplevel States & Add Protocol Tests (`BUG-0009`, `BUG-0010`, `BUG-0011`, `BUG-0014`, `TASK-0044`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 1K: Defer `xdg_toplevel` mapping until initial `wl_surface.commit`, sync `resize_output` dimensions, isolate active-workspace windows in `Space`, sync `Fullscreen`/`Activated` states, and add real `wayland-client` protocol round-trip tests (`BUG-0009`, `BUG-0010`, `BUG-0011`, `BUG-0014`, `TASK-0044`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/shell.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/state.rs:69-397 (TychoCompositorState, map_toplevel, apply_window_rect, refresh_keyboard_focus, apply_action)
  - components/tycho-compositor/src/state.rs:468-538 (resize_output, poll_ipc)
  - components/tycho-compositor/src/shell.rs:57-133 (CompositorHandler::commit, ensure_initial_configure)
  - components/tycho-compositor/src/shell.rs:172-301 (XdgShellHandler, WlrLayerShellHandler)
  - components/tycho-compositor/src/layout_bridge.rs:245-415 (map_window, set_output_dimensions, set_window_app_id, set_fullscreen)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `src/main.rs`, `src/input.rs`, `src/drm_backend.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn set_output_dimensions' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'pub fn set_window_app_id' components/tycho-compositor/src/layout_bridge.rs

[MUTATION_SPEC]
Goal: Ensure real Wayland `xdg_toplevel` clients populate `app_id` and `title` before initial placement/configure, isolate `Space<Window>` strictly to the active workspace across keybind and IPC transitions, keep `WorkspaceSet` dimensions in sync on `resize_output`, synchronize `xdg_toplevel::State::Fullscreen` and `State::Activated`, track dirty redraw state, and prove protocol behavior through real `wayland-client` round-trip tests.

Contract & Behavior:
  1. `components/tycho-compositor/Cargo.toml`:
     - Add `wayland-protocols-wlr = { version = "0.3", features = ["client"] }` to `[dev-dependencies]` (using the cached `0.3.12` crate) for real `zwlr_layer_shell_v1` client tests.
  2. **Dirty redraw tracking (`src/state.rs`, `src/shell.rs`):**
     - Track `needs_redraw: bool` (initialized `true` in `TychoCompositorState::new`) with `pub fn request_redraw(&mut self)`, `pub const fn needs_redraw(&self) -> bool`, and `pub fn take_needs_redraw(&mut self) -> bool`.
     - Call `self.request_redraw()` whenever client surfaces commit (`CompositorHandler::commit`), layer surfaces map/destroy, toplevels map/unmap, outputs resize, actions/drags/seam-resizes apply, or `poll_ipc` mutates workspace/geometry/focus state.
  3. **Deferred `xdg_toplevel` initial commit & `app_id` updates (`BUG-0009`, `src/state.rs`, `src/shell.rs`):**
     - `XdgShellHandler::new_toplevel` must queue the new `ToplevelSurface` as pending (do NOT call `map_toplevel` or `send_configure` inside `new_toplevel`), removing it from pending if `toplevel_destroyed` fires before initial commit.
     - In `CompositorHandler::commit`, if `surface` belongs to a pending unmapped `ToplevelSurface`, remove it from pending and invoke `self.map_toplevel(toplevel)` so `app_id` and `title` set before the initial empty commit are read into `WorkspaceSet::map_window` (triggering `StartupRule` matches) and the initial `send_configure()` carries the placed size, `ServerSide` decoration mode, and accurate `Activated`/`Fullscreen` states. Keep `pub fn map_toplevel(&mut self, surface: ToplevelSurface) -> TileId` public for direct callers.
     - On subsequent `CompositorHandler::commit` calls for an already-mapped toplevel, read `app_id` from `XdgToplevelSurfaceData`, call `self.workspaces.set_window_app_id(tile_id, &app_id)`, and if it changed while `self.workspaces.focused_window() == Some(tile_id)`, broadcast `FocusChanged`.
  4. **Output resize & active-workspace `Space` isolation (`BUG-0010`, `BUG-0011`, `src/state.rs`):**
     - In `TychoCompositorState::resize_output`, invoke `self.workspaces.set_output_dimensions(clamped_w, clamped_h)` and apply resulting window rect commits before `self.arrange_layers_and_resnap(&output)`.
     - Add `pub fn sync_active_workspace_space(&mut self)`: unmaps from `self.space` every tracked `Window` whose `window_workspace(tile_id) != Some(self.workspaces.active_workspace())`, and maps into `self.space` (at its committed `(rect.x, rect.y)`) every tracked `Window` on `self.workspaces.active_workspace()`.
     - Call `sync_active_workspace_space()` in `map_toplevel`, `apply_action`, and `poll_ipc` so inactive-workspace windows never remain stacked in `self.space`.
     - In `poll_ipc`, capture `prev_workspace` and `prev_focused` before `ipc.poll_once(&mut self.workspaces)`, apply updated rects, run `sync_active_workspace_space()` when workspace or geometry changed, and run `refresh_keyboard_focus()` whenever `geometry_changed || self.workspaces.active_workspace() != prev_workspace || self.workspaces.focused_window() != prev_focused`.
  5. **`xdg_toplevel::State::Fullscreen` & `State::Activated` sync (`BUG-0014`, `src/state.rs`, `src/shell.rs`):**
     - Synchronize `xdg_toplevel::State::Fullscreen` on `ToplevelSurface` pending state in `apply_window_rect` (and `map_toplevel` / `fullscreen_request` / `unfullscreen_request`) according to `matches!(self.workspaces.window_mode(tile_id), Some(WindowMode::Fullscreen { .. }))`.
     - Inside `refresh_keyboard_focus`, ensure `xdg_toplevel::State::Activated` is set **only** on the active workspace's focused toplevel (when no exclusive `Overlay`/`Top` layer surface holds focus) and cleared on all other mapped toplevels, calling `send_configure()` on any already-mapped toplevel whose `Activated` state changed.

Must still work:
  - `check_init_headless_bootstrap_succeeds`, `live_keybind_and_ipc_resize_commit_instant_snap`, and `advertises_core_wayland_globals_to_client` continue to pass.

Drops: none

Tests:
  - `xdg_toplevel_deferred_commit_startup_rule_and_states_roundtrip` in `components/tycho-compositor/src/shell.rs`: connect a `wayland-client` over `UnixStream::pair()` with a `StartupRule` matching `app_id = "org.example.tycho"` + `title_substring = Some("Logs")` onto workspace `2` (`Rect(4, 0, 8, 6)` on `5120×1440`); verify `get_toplevel` alone leaves `workspaces` empty before initial commit, then `set_app_id("org.example.tycho")` + `set_title("Session Logs")` + `wl_surface.commit()` maps onto workspace `2` with `window_app_id == Some("org.example.tycho")`, leaves workspace `1`'s `space.elements()` empty, maps into `space` with `State::Activated` upon `SwitchWorkspace(2)`, clears `Activated` on window 1 when a second window focuses, and toggles `State::Fullscreen` on `set_fullscreen` / `unset_fullscreen`.
  - `layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles` in `components/tycho-compositor/src/shell.rs`: bind `zwlr_layer_shell_v1` via `wayland_protocols_wlr::layer_shell::v1::client`, create a real `zwlr_layer_surface_v1` (`Layer::Top`, anchored `Top | Left | Right`, size `(0, 32)`, `exclusive_zone = 32`) and a real `xdg_toplevel` over the Wayland socket -> verify `WlrLayerShellHandler::new_layer_surface` + `commit` shrink `usable_area()` to `(0, 32, 5120, 1408)` and configure/snap the toplevel to `(0, 32, 1280, 704)`, and `layer_surface.destroy()` restores `(0, 0, 5120, 1440)` and `(0, 0, 1280, 720)`.
  - `workspace_isolation_and_resize_output_sync` in `components/tycho-compositor/src/state.rs`: verify IPC `SwitchWorkspace` updates `space.elements()` and keyboard focus across workspaces, and `resize_output(2560, 1080, 1.0)` updates `workspaces.output_dimensions()`, `GetState`, and fullscreen window geometry to `(0, 0, 2560, 1080)`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn sync_active_workspace_space' components/tycho-compositor/src/state.rs && grep -qE 'pub fn take_needs_redraw' components/tycho-compositor/src/state.rs && grep -qE 'fn xdg_toplevel_deferred_commit_startup_rule_and_states_roundtrip' components/tycho-compositor/src/shell.rs && grep -qE 'fn workspace_isolation_and_resize_output_sync' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 1L: Intercept `Meta+WASD` Chords, Wire Unified Pointer Focus/Drag & Fix `winit` Loop (`BUG-0012`, `BUG-0013`, `TASK-0044`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 1L: Intercept `Meta + W/A/S/D` chord prefix keys before client delivery, add unified seat keyboard and pointer focus/Sticky-drag handlers on `TychoCompositorState`, and fix `run_winit` idle spin, layer-shell frame callbacks, and `--width`/`--height` flags (`BUG-0012`, `BUG-0013`, `TASK-0044`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/input.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/main.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/input.rs:32-185 (InputOutcome, InputRouter::handle_key, pointer helpers)
  - components/tycho-compositor/src/state.rs:398-455 (handle_key_event, drag_floating_window, resize_floating_window_seam)
  - components/tycho-compositor/src/main.rs:150-358 (run_winit)
  - components/tycho-compositor/src/layout_bridge.rs:588-644 (snap_floating_drag, focus_window)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `src/drm_backend.rs`, `src/shell.rs`, `src/ipc.rs`, `src/layout_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn sync_active_workspace_space' components/tycho-compositor/src/state.rs && grep -qE 'pub fn take_needs_redraw' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Prevent `Meta + W/A/S/D` resize chords from leaking keystrokes to focused Wayland clients, route pointer motion/clicks/Sticky-drags through `smithay`'s seat pointer across backends, and make `tycho-compositor --backend winit` honor `--width`/`--height`, deliver layer-shell frame callbacks, and sleep when idle.

Contract & Behavior:
  1. `components/tycho-compositor/src/input.rs` (`BUG-0012`):
     - Add `pub consumed: bool` to `InputOutcome`:
       - `consumed == true` whenever `action.is_some()`, OR `keysym` is a `W`/`A`/`S`/`D` edge selector pressed while `modifiers.logo` is held, OR `keysym` is a `W`/`A`/`S`/`D` release that removes a previously held chord edge, OR `pressed && modifiers.logo && !self.held_edges.is_empty()`.
       - `consumed == false` for non-compositor keys (e.g., plain `w`, `Ctrl + w`, `Meta + c` with empty `held_edges`).
  2. `components/tycho-compositor/src/state.rs` (unified seat keyboard & pointer helpers for `winit` and `drm`):
     - Add `pub fn process_seat_key_input(&mut self, key_code: Keycode, key_state: KeyState, time_msec: u32) -> bool`:
       - Feeds `key_code`/`key_state` through `self.seat.get_keyboard()`'s `keyboard.input(...)` filter; inside the filter closure, builds `ModifierState`, calls `self.input_router.handle_key(...)`, broadcasts any `outcome.ipc_event`, and returns `FilterResult::Intercept(outcome.action)` whenever `outcome.consumed` is `true` (`FilterResult::Forward` only when `outcome.consumed` is `false`).
       - Executes `self.apply_action(action)` when `Some(action)` was intercepted, marks redraw needed on state change, and returns `true` when intercepted (`false` when forwarded).
     - Add `pub fn handle_pointer_motion_logical(&mut self, pos: (f64, f64), time_msec: u32)`, `pub fn handle_pointer_motion_delta(&mut self, delta: (f64, f64), time_msec: u32)` (clamping `pointer_position + delta` within `(0.0..output_w as f64, 0.0..output_h as f64)` and delegating to `handle_pointer_motion_logical`), and `pub fn handle_pointer_button(&mut self, button_code: u32, state: ButtonState, time_msec: u32)`:
       - Updates `self.input_router` pointer position/button state.
       - On button press: hit-tests active-workspace surfaces (`Overlay`/`Top` layer surfaces first, then `self.space.element_under(pos)`), focuses any clicked `Window`'s `TileId` via `self.workspaces.focus_window(tile_id)` + `self.space.raise_element(&window, true)` + `self.refresh_keyboard_focus()` + `FocusChanged` broadcast when focus changed, and starts an interactive floating drag grab when `self.input_router.modifiers().logo` is held over a `WindowMode::Floating(rect)` window (updating window geometry via `self.drag_floating_window(tile_id, proposed, 16)` during motion and ending the grab when all buttons release).
       - Forwards `MotionEvent` and `ButtonEvent` + `pointer.frame(self)` through `self.seat.get_pointer()`.
  3. `components/tycho-compositor/src/main.rs` (`BUG-0013`):
     - Initialize `winit` via `winit::init_from_attributes::<GlowRenderer>(WinitWindow::default_attributes().with_inner_size(LogicalSize::new(args.width as f64, args.height as f64)).with_title("Project-Tycho").with_visible(true))` so `--width` and `--height` configure the initial host window size.
     - Eliminate the unconditional `backend.window().request_redraw()` inside `WinitEvent::Redraw`; instead request a redraw only on initial start, `WinitEvent::Resized`, and at the end of each dispatch tick when `state.take_needs_redraw()` returns `true`.
     - In `WinitEvent::Redraw`, send frame callbacks to all mapped layer surfaces (`layer_map_for_output(&state.output).layers()`) in addition to `state.space.elements()`, and call `layer_map_for_output(&state.output).cleanup()`.
     - Route `WinitEvent::Input` `Keyboard`, `PointerMotionAbsolute`, and `PointerButton` through `state.process_seat_key_input`, `state.handle_pointer_motion_logical`, and `state.handle_pointer_button`.

Must still work:
  - Existing `meta_wasd_arrow_chords_and_caps_lock_events`, `workspace_fullscreen_floating_and_exit_bindings`, `--check-init`, and all `STEP 1K` protocol tests continue to pass.

Drops: none

Tests:
  - `chord_prefix_consumed_without_leaking_to_client` in `components/tycho-compositor/src/input.rs`: verify `Meta + W` press -> `consumed == true, action == None`, `Meta + Up` with `W` held -> `consumed == true, action == Some(ResizeEdge(Top, Up))`, `W` release -> `consumed == true, action == None`, plain `w` and `Ctrl + w` -> `consumed == false`.
  - `seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags` in `components/tycho-compositor/src/state.rs`: connect a `wayland-client` binding `wl_keyboard` and `wl_pointer` with two mapped windows -> feed XKB keycodes for `Super_L` press, `w` press, `Up` press, `w` release, `Super_L` release via `process_seat_key_input` and verify the client receives zero `wl_keyboard::Event::Key` events for `w` or `Up` while plain `a` IS delivered; verify `handle_pointer_motion_logical` + `handle_pointer_button` clicks transfer focus (`focused_window()` + `FocusChanged`) and `Meta` + pointer drag snaps a floating window via `drag_floating_window`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub consumed: bool' components/tycho-compositor/src/input.rs && grep -qE 'pub fn process_seat_key_input' components/tycho-compositor/src/state.rs && grep -qE 'pub fn handle_pointer_motion_delta' components/tycho-compositor/src/state.rs && grep -qE 'init_from_attributes' components/tycho-compositor/src/main.rs && grep -qE 'fn chord_prefix_consumed_without_leaking_to_client' components/tycho-compositor/src/input.rs && grep -qE 'fn seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 1M: Standalone Carbon `/boost` — Fix `drm-kms` Compilation & Wire DRM/KMS Scanout, `libinput`/`udev` Routing & VBlank Flips (`BUG-0007`, `BUG-0008`, `FEAT-0023`)

* **Recommended Command:** `/boost` in a fresh **`Carbon` (`gemini-4-carbon-medium` / `gemini-4-carbon-high`)** session **after** Orrery completes `STEP 1I`–`STEP 1L` (excluded from `### STEP ` Orrery marker so Orrery runs `1I`–`1L` end-to-end on `Neon` without mid-run model swapping):
  - Dispatch prompt: `/boost Execute STEP 1M from STEPPED_IMPLEMENTATION_PLAN.md using the neon-coder skill`
  - After `POST_GATE` exits `0`, commit `components/tycho-compositor/src/drm_backend.rs` with `[BUG-0007](tycho-compositor) STEP 1M: Fix drm-kms Compilation & Wire DRM/KMS Scanout, libinput/udev Routing & VBlank Flips (BUG-0008, FEAT-0023)`.

```text
[STEP_ID]
STEP 1M: Fix `--features drm-kms` compilation and IPC polling, and wire DRM/KMS connector/CRTC `GbmBufferedSurface` rendering, `libinput`/`udev` event routing, and VBlank page-flip pacing in `drm_backend.rs` (`BUG-0007`, `BUG-0008`, `FEAT-0023`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/drm_backend.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/drm_backend.rs:1-340 (DrmModeCandidate, DrmBackendConfig, DrmBackendError, select_best_drm_mode, run_drm_compositor)
  - components/tycho-compositor/src/state.rs:468-612 (resize_output, poll_ipc, HeadlessBootstrap, init_headless_compositor, process_seat_key_input, handle_pointer_motion_delta, handle_pointer_motion_logical, handle_pointer_button, take_needs_redraw)
  - components/tycho-compositor/src/output_config.rs:1-190 (OutputProfileConfig, arrange_outputs, FramePacer, CommitDecision)
  - components/tycho-compositor/src/main.rs:223-272 (render_output + send_frame + layer_map cleanup reference)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `src/state.rs`, `src/main.rs`, `src/shell.rs`, `src/input.rs`, `src/ipc.rs`, `src/layout_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn process_seat_key_input' components/tycho-compositor/src/state.rs && grep -qE 'pub fn handle_pointer_motion_delta' components/tycho-compositor/src/state.rs && pkg-config --exists libinput libseat

[MUTATION_SPEC]
Goal: Make `tycho-compositor` compile and pass all targets/tests cleanly under `--all-features` (`drm-kms`) and turn `run_drm_compositor` into a working TTY KMS backend with connector/CRTC mode selection, `GbmBufferedSurface` + `GlowRenderer` scanout, `libinput` keyboard/pointer routing, `udev` hotplug refresh, `poll_ipc()`, and accurate VBlank-driven `FramePacer` page-flips.

Contract & Behavior:
  1. **Error surface & pure testable helpers (`components/tycho-compositor/src/drm_backend.rs`):**
     - Add `#[error("no connected DRM connector with a compatible CRTC and mode found")] NoConnectedOutput` to `DrmBackendError`.
     - Add `pub fn resolve_drm_ipc_socket_path(explicit: Option<PathBuf>) -> PathBuf`: returns `explicit` when `Some`, otherwise `$XDG_RUNTIME_DIR/tycho-compositor.sock` when `XDG_RUNTIME_DIR` is non-empty, falling back to `std::env::temp_dir().join(format!("tycho-compositor-{}.sock", std::process::id()))`.
     - Add `pub fn select_drm_mode_index(modes: &[DrmModeCandidate], target_px: Option<(u32, u32)>, target_mhz: Option<u32>) -> Option<usize>`: selects the winning `DrmModeCandidate` via `select_best_drm_mode` and returns its exact index in `modes` so `run_drm_compositor` maps back to the corresponding `drm::control::Mode` deterministically.
  2. **`#[cfg(feature = "drm-kms")] pub fn run_drm_compositor(config: DrmBackendConfig) -> Result<(), DrmBackendError>` (`BUG-0007`, `BUG-0008`):**
     - **Compile & bootstrap fixes (`BUG-0007`):**
       - Pass `resolve_drm_ipc_socket_path(config.ipc_socket_path)` (`PathBuf`) into `init_headless_compositor`.
       - Remove nonexistent `bootstrap.display.*` calls; dispatch Wayland clients through `bootstrap.event_loop.dispatch(...)`, and on every iteration call `bootstrap.state.poll_ipc()`, `bootstrap.state.space.refresh()`, `layer_map_for_output(&bootstrap.state.output).cleanup()`, `bootstrap.state.popups.cleanup()`, and `let _ = bootstrap.state.display_handle.flush_clients();`.
     - **Connector/CRTC scan & `GbmBufferedSurface` initialization (`BUG-0008`):**
       - Scan `drm_device.resource_handles()` for a `connector::State::Connected` connector with non-empty `modes()` and a compatible encoder -> `crtc::Handle` (returning `Err(DrmBackendError::NoConnectedOutput)` if none is connected).
       - Convert the connector's hardware `drm::control::Mode` list into `Vec<DrmModeCandidate>` (`size_px` from `mode.size()`, `refresh_mhz` from `smithay::output::Mode::from(mode).refresh as u32`, `preferred` from `mode.mode_type().contains(ModeTypeFlags::PREFERRED)`), pick the target `(target_px, target_mhz)` from `config.output_profiles.first()` (`None` when `output_profiles` is empty so native monitor preferred mode wins), select the mode index via `select_drm_mode_index`, create `DrmSurface` via `drm_device.create_surface(crtc, chosen_drm_mode, &[connector_handle])`, and wrap it in `GbmBufferedSurface::new(drm_surface, GbmAllocator::new(gbm_device.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT), &[Fourcc::Abgr8888, Fourcc::Xbgr8888, Fourcc::Argb8888, Fourcc::Xrgb8888], renderer_formats)`.
       - Sync `bootstrap.state.resize_output(chosen_w, chosen_h, scale)` and initialize `FramePacer::new(chosen_refresh_mhz)`.
     - **`libinput`, `udev`, `session`, and `VBlank` event wiring (`BUG-0008`):**
       - `libinput_backend`: route `InputEvent::Keyboard` -> `bootstrap.state.process_seat_key_input(event.key_code(), event.state(), event.time_msec())`, `InputEvent::PointerMotion` -> `bootstrap.state.handle_pointer_motion_delta((event.delta_x(), event.delta_y()), event.time_msec())`, `InputEvent::PointerMotionAbsolute` -> transform to `bootstrap.state.workspaces.output_dimensions()` and call `bootstrap.state.handle_pointer_motion_logical(...)`, and `InputEvent::PointerButton` -> `bootstrap.state.handle_pointer_button(event.button_code(), event.state(), event.time_msec())`.
       - `udev_backend`: on `UdevEvent::Changed` / `UdevEvent::Added`, re-scan connectors/modes so monitor hotplug/mode changes rebuild or resize the scanout surface and mark redraw needed.
       - `drm_notifier`: on `DrmEvent::VBlank(vblank_crtc)` matching the active CRTC, call `gbm_surface.frame_submitted()` and `pacer.on_vblank()`.
       - `session_notifier`: on `SessionEvent::ActivateSession`, resume `libinput`, activate `drm` (`drm.activate(false)`), clear any stale VBlank latch (`pacer.on_vblank()`), and call `bootstrap.state.request_redraw()`.
     - **Demand-driven scanout & VBlank pacing (`BUG-0008`):**
       - Render and queue a KMS page-flip **only** when `bootstrap.state.needs_redraw()` is `true` AND `pacer.decide_commit() == CommitDecision::CommitNow`:
         - Acquire `(mut dmabuf, age) = gbm_surface.next_buffer()?`, bind `&mut dmabuf` on `GlowRenderer`, run `smithay::desktop::space::render_output` over `[&bootstrap.state.space]` + `bootstrap.state.damage_tracker`, call `gbm_surface.queue_buffer(None, damage, ())`, and ONLY upon successful `queue_buffer` call `bootstrap.state.take_needs_redraw()`, `pacer.mark_commit_scheduled()`, and send `send_frame` callbacks to `space.elements()` and `layer_map_for_output(&bootstrap.state.output).layers()`. Never call `pacer.mark_commit_scheduled()` when idle or when no flip was submitted.

Must still work:
  - Default build (`winit-backend` without `drm-kms`) and `--no-default-features` build both compile cleanly and pass `drm_backend_returns_feature_disabled_without_feature_flag` and `drm_mode_selection_prefers_requested_5120x1440_120hz`.

Drops: none

Tests:
  - `drm_frame_pacer_and_mode_index_contracts` in `components/tycho-compositor/src/drm_backend.rs` (compiled under both default and `--features drm-kms`):
    1. Verify `select_drm_mode_index` returns `Some(1)` for `5120×1440@120_000` when targeted, `Some(0)` (`preferred = true`) when untargeted (`None, None`), and `None` on `&[]`.
    2. Verify `resolve_drm_ipc_socket_path(Some(custom))` returns `custom` and `resolve_drm_ipc_socket_path(None)` resolves `<XDG_RUNTIME_DIR>/tycho-compositor.sock`.
    3. Verify `FramePacer` stays unlatched (`decide_commit() == CommitDecision::CommitNow`) across idle ticks when no flip is queued, latches to `WaitForVBlank` after a queued flip calls `mark_commit_scheduled()`, and unlatches back to `CommitNow` upon `on_vblank()`.
  - Full-feature compilation & test gate: `cargo clippy --workspace --all-targets --all-features -- -D warnings` and `cargo test --workspace --all-features` exit `0`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --all-features && cargo test --workspace) && grep -qE 'NoConnectedOutput' components/tycho-compositor/src/drm_backend.rs && grep -qE 'pub fn select_drm_mode_index' components/tycho-compositor/src/drm_backend.rs && grep -qE 'GbmBufferedSurface|DrmCompositor' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn drm_frame_pacer_and_mode_index_contracts' components/tycho-compositor/src/drm_backend.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 1H: Install Host DRM/Seat/Input Dev Headers & Warm Offline Cargo Cache (`BUG-0007`, `BUG-0008`) — COMPLETED

* **Outcome:** Completed on 2026-12-06 (`libinput` 1.25.0, `libseat` 0.8.0, `libdisplay-info` 0.1.1 installed; `input-0.9.1`, `libseat-0.2.4`, `udev-0.9.3` cached in `~/.cargo/registry`).

### STEP 2A: Suppress Orphan Key Releases, Enforce Deterministic Z-Order & Isolate `Meta+BTN_LEFT` Drag (`BUG-0020`, `BUG-0023`, `BUG-0024`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 2A: Suppress orphan `KeyState::Released` leaks for intercepted hotkeys and `Meta`-first chord releases, enforce deterministic `Tiled -> Floating -> Fullscreen` z-order with redraw-on-raise, and gate/isolate `Meta + BTN_LEFT` floating drags (`BUG-0020`, `BUG-0023`, `BUG-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/input.rs
  - components/tycho-compositor/src/state.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/input.rs:46-197 (InputRouter, update_modifiers, handle_key, handle_pointer_button)
  - components/tycho-compositor/src/state.rs:68-106 (FloatingDragState, TychoCompositorState)
  - components/tycho-compositor/src/state.rs:350-409 (apply_window_rect, sync_active_workspace_space)
  - components/tycho-compositor/src/state.rs:497-778 (apply_action, process_seat_key_input, handle_pointer_motion_logical, handle_pointer_button)
  - components/tycho-compositor/src/state.rs:867-916 (poll_ipc)
  - components/tycho-compositor/src/state.rs:2050-2220 (seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/shell.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/ipc.rs`, `src/layout_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Ensure intercepted compositor hotkeys and `Meta + W/A/S/D` chords never leak unmatched `wl_keyboard::KeyState::Released` events to clients (`BUG-0020`), active-workspace windows maintain deterministic `Tiled -> Floating -> Fullscreen` stacking across workspace switches and geometry commits (`BUG-0023`), and `Meta`-drag grabs only initiate on `BTN_LEFT`, never forward pointer events to dragged clients, and cancel cleanly on workspace switch (`BUG-0024`).

Contract & Behavior:
  1. **Orphan key-release suppression (`components/tycho-compositor/src/input.rs`, `components/tycho-compositor/src/state.rs`, `BUG-0020`):**
     - Define `pub const BTN_LEFT: u32 = 0x110;` in `components/tycho-compositor/src/input.rs`.
     - In `InputRouter`, track `W`/`A`/`S`/`D` chord prefix keys that were consumed on `pressed == true` while `modifiers.logo` was active separately from `held_edges` (which still clears on `!self.modifiers.logo` so releasing `Meta` cancels active edge selection), so releasing `W`/`A`/`S`/`D` after `Meta` was released first still returns `InputOutcome { consumed: true, .. }`, whereas releasing a `W`/`A`/`S`/`D` key that was originally pressed without `Meta` returns `consumed: false` (preventing stuck client keys).
     - Track `intercepted_keycodes: HashSet<Keycode>` on `TychoCompositorState`. In `process_seat_key_input(key_code, key_state, time_msec)`:
       - When `key_state == KeyState::Pressed` and `outcome.consumed` is `true`, insert `key_code` into `intercepted_keycodes` and return `FilterResult::Intercept(outcome.action)`.
       - When `key_state == KeyState::Released`, evaluate `input_router.handle_key(...)` (preserving `ModifiersChanged` broadcasts and edge cleanup), remove `key_code` from `intercepted_keycodes`, and intercept (`FilterResult::Intercept(outcome.action)`) whenever `outcome.consumed` is `true` OR `key_code` was present in `intercepted_keycodes`.
  2. **Deterministic `Space` z-order & redraw on raise (`components/tycho-compositor/src/state.rs`, `BUG-0023`):**
     - In `sync_active_workspace_space`, sort active-workspace windows deterministically in back-to-front order before mapping into `self.space`:
       1. `WindowMode::Tiled` (unfocused ordered by ascending `TileId`, then focused tiled window if any),
       2. `WindowMode::Floating(_)` (ordered by floating raise order / ascending `TileId`, with focused floating window above unfocused floating windows),
       3. `WindowMode::Fullscreen { .. }` (ordered by ascending `TileId`, with focused fullscreen window at the very top).
     - Ensure `apply_window_rect` updates window geometry without burying an existing `Floating` or `Fullscreen` window beneath a resized `Tiled` window (re-applying active-workspace z-order or re-raising higher-tier windows).
     - In `handle_pointer_button`, call `self.request_redraw()` unconditionally whenever a clicked `Space` window is raised (even if `focus_changed` is `false`), while keeping any active `Fullscreen` window above lower tiers unless focus moved to another fullscreen window.
  3. **`Meta + BTN_LEFT` drag gating, client pointer suppression & workspace-switch cancel (`components/tycho-compositor/src/state.rs`, `BUG-0024`):**
     - Start `floating_drag` in `handle_pointer_button` **only** when `pressed && button_code == BTN_LEFT && self.input_router.modifiers().logo` on a `WindowMode::Floating(rect)` window (non-`BTN_LEFT` buttons such as `0x111` right-click must never start `floating_drag`).
     - Suppress forwarding `pointer.button(...)` + `pointer.frame(...)` to Wayland clients while `floating_drag` is active AND on the `BTN_LEFT` release event that terminates an active `floating_drag`.
     - Suppress forwarding `pointer.motion(...)` + `pointer.frame(...)` to Wayland clients in `handle_pointer_motion_logical` while `floating_drag.is_some()`.
     - Clear `self.floating_drag = None` whenever the active workspace changes in `apply_action` or `poll_ipc`.

Must still work:
  - Normal unconsumed key presses and releases (`a`, `Return`, etc.) and non-drag pointer clicks/motions continue reaching focused Wayland clients in full.
  - `Meta + Shift + BTN_LEFT` magnetic Sticky-drag snapping to output/window edges continues snapping within `16 px`.

Drops: none

Tests:
  - `seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags` (extended in `components/tycho-compositor/src/state.rs`): verify releasing `XKB_UP` after `Meta + Up` and releasing `Super_L` **before** `W` emit zero orphan `KeyState::Released` events to the focused client, verify `Meta + 0x111` (right-click) does not start `floating_drag`, and verify active `Meta + BTN_LEFT` drag suppresses client pointer button/motion events and cancels cleanly on workspace switch.
  - `workspace_sync_preserves_tiled_floating_fullscreen_z_order` in `components/tycho-compositor/src/state.rs`: map tiled, floating, and fullscreen windows, switch workspaces away and back (plus resize a tiled window), and verify `state.space.elements()` back-to-front order places `Tiled` below `Floating` and `Floating` below `Fullscreen`, and clicking an already-focused window sets `state.needs_redraw() == true`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub const BTN_LEFT' components/tycho-compositor/src/input.rs && grep -qE 'fn workspace_sync_preserves_tiled_floating_fullscreen_z_order' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2B: Honor Pre-Commit Fullscreen, Fix HiDPI Logical `resize_output` & Verify Layer-Shell Stack (`BUG-0021`, `BUG-0022`, `BUG-0025`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 2B: Honor pre-initial-commit `xdg_toplevel.set_fullscreen`/`unset_fullscreen` requests, convert `resize_output` physical pixels to logical HiDPI `WorkspaceSet` coordinates with single-pass configure deduplication and initial `winit` scale sync, and verify `zwlr_layer_shell_v1` render order + `Bottom`/`Background` hit-testing (`BUG-0021`, `BUG-0022`, `BUG-0025`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/shell.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/main.rs
READ_ONLY_REFS:
  - components/tycho-compositor/Cargo.toml:1-26 (dev-dependencies)
  - components/tycho-compositor/src/shell.rs:188-336 (XdgShellHandler, WlrLayerShellHandler)
  - components/tycho-compositor/src/state.rs:227-325 (pending_toplevels, map_toplevel)
  - components/tycho-compositor/src/state.rs:632-664 (layer_surface_under, surface_under)
  - components/tycho-compositor/src/state.rs:833-863 (resize_output)
  - components/tycho-compositor/src/main.rs:174-293 (run_winit initial scale & render_output)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `src/lib.rs`, `src/input.rs`, `src/ipc.rs`, `src/layout_bridge.rs`, `src/drm_backend.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Preserve pre-commit client fullscreen requests across deferred `xdg_toplevel` mapping (`BUG-0021`), keep `WorkspaceSet` dimensions and configures strictly in logical coordinates with zero duplicate configures on HiDPI resize (`BUG-0022`), and prove `render_output` composites `Overlay`/`Top` > `Space` > `Bottom`/`Background` layer surfaces while routing empty-desktop pointer hits to `Bottom`/`Background` layers (`BUG-0025`).

Contract & Behavior:
  1. **Test renderer dev-dependency (`components/tycho-compositor/Cargo.toml`, `Cargo.lock`):**
     - Add `smithay = { version = "0.7", default-features = false, features = ["renderer_test"] }` under `[dev-dependencies]` (offline via `CARGO_NET_OFFLINE=true`) so headless protocol tests can inspect `smithay::desktop::space::space_render_elements` with `DummyRenderer`.
  2. **Pre-initial-commit `xdg_toplevel` fullscreen retention (`components/tycho-compositor/src/shell.rs`, `components/tycho-compositor/src/state.rs`, `BUG-0021`):**
     - Track `requested_fullscreen: Option<bool>` alongside each queued `ToplevelSurface` in `pending_toplevels`.
     - In `XdgShellHandler::fullscreen_request` and `unfullscreen_request`, when `tile_id_for_surface(&surface)` is `None` and the surface is pending initial commit, record `Some(true)` or `Some(false)` on its pending entry instead of dropping the request.
     - In `map_toplevel`, after `workspaces.map_window(...)`, apply any recorded `requested_fullscreen` via `workspaces.set_fullscreen(tile_id, want_fullscreen)` **before** building and sending the initial `xdg_toplevel.configure`, so a pre-commit `set_fullscreen` maps immediately at full logical output dimensions with `xdg_toplevel::State::Fullscreen` in its first configure.
  3. **HiDPI logical `resize_output` & configure deduplication (`components/tycho-compositor/src/state.rs`, `components/tycho-compositor/src/main.rs`, `BUG-0022`):**
     - Normalize `scale_factor` in `resize_output(width, height, scale_factor)` (`effective_scale = scale_factor` when finite and `> 0.0`, else `1.0`), apply `Scale::Fractional(effective_scale)` with physical `OutputMode { size: (clamped_w, clamped_h) }` on `self.output`, and compute logical dimensions `logical_w = ((clamped_w as f64) / effective_scale).round().max(1.0) as u32` and `logical_h = ((clamped_h as f64) / effective_scale).round().max(1.0) as u32` for `self.workspaces.set_output_dimensions(logical_w, logical_h)`.
     - Deduplicate geometry commits across `set_output_dimensions` and `arrange_layers_and_resnap` inside `resize_output` (retaining the final `PixelRect` per `TileId` in deterministic order) so every affected window receives **at most one** `apply_window_rect` / `xdg_toplevel.configure` per `resize_output` call.
     - In `run_winit` (`components/tycho-compositor/src/main.rs`), read `backend.scale_factor()` alongside `backend.window_size()` at startup and invoke `state.resize_output(initial_w, initial_h, initial_scale)` before entering the event loop so nested HiDPI `winit` sessions start with synchronized logical `WorkspaceSet` dimensions.
  4. **Layer-shell `render_output` stack verification & `Bottom`/`Background` hit-testing (`components/tycho-compositor/src/state.rs`, `components/tycho-compositor/src/main.rs`, `components/tycho-compositor/src/shell.rs`, `BUG-0025`):**
     - Extend `surface_under` in `state.rs` so pointer hit-testing checks `Overlay` -> `Top` layer surfaces first, `self.space.element_under(pos)` windows second, and `Bottom` -> `Background` layer surfaces third; if a clicked layer surface has `KeyboardInteractivity::OnDemand`, grant it seat keyboard focus when no `Exclusive` layer surface overrides focus.
     - Document on `render_output` in `main.rs` that `smithay::desktop::space::render_output` (with `wayland_frontend` enabled) already partitions and renders `layer_map_for_output(&state.output)` (`Overlay`/`Top` in front of `Space`, `Bottom`/`Background` behind `Space`) so `custom_elements` must stay `&[]` to avoid duplicate or inverted layer rendering.

Must still work:
  - Existing `StartupRule` fullscreen/floating rules continue applying when the client does not send a pre-commit `set_fullscreen` / `unset_fullscreen` override.
  - `scale_factor = 1.0` `resize_output` calls preserve `1:1` pixel-to-logical dimensions and broadcast `IpcEvent::OutputsChanged`.

Drops: none

Tests:
  - `precommit_fullscreen_hidpi_resize_and_layer_render_order` in `components/tycho-compositor/src/shell.rs`:
    1. Create an `xdg_toplevel`, call `set_fullscreen(None)` before the initial empty `wl_surface.commit()`, round-trip, and verify the first `xdg_toplevel.configure` carries `State::Fullscreen` and logical output size.
    2. Call `state.resize_output(3840, 2160, 2.0)` with mapped tiled and fullscreen windows and verify `state.workspaces.output_dimensions() == (1920, 1080)`, fullscreen size is `(1920, 1080)`, and each resized window receives **exactly 1** configure event for the resize.
    3. Map a `Layer::Background` surface, a tiled `xdg_toplevel`, and a `Layer::Overlay` surface with committed `wl_shm` buffers, run `smithay::desktop::space::space_render_elements(&mut DummyRenderer, [&state.space], &state.output, 1.0)`, and verify all 3 surfaces produce render elements in front-to-back order (`Overlay` first, `Space` window second, `Background` third), and verify `surface_under` hits `Background` in uncovered regions.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'renderer_test' components/tycho-compositor/Cargo.toml && grep -qE 'fn precommit_fullscreen_hidpi_resize_and_layer_render_order' components/tycho-compositor/src/shell.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2C: Implement Unified Virtual Keyboard, Virtual Pointer & Seat Touch Pipeline (`FEAT-0024`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 2C: Implement `zwp_virtual_keyboard_v1` (routed through `process_seat_key_input`), `zwlr_virtual_pointer_manager_v1` v2, and unified `wl_touch` seat input handlers in `tycho-compositor` (`FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/virtual_input.rs (NEW)
  - components/tycho-compositor/src/state.rs
READ_ONLY_REFS:
  - components/tycho-compositor/Cargo.toml:12-26 (dependencies & dev-dependencies)
  - components/tycho-compositor/src/lib.rs:1-35 (module declarations and re-exports)
  - components/tycho-compositor/src/state.rs:79-186 (TychoCompositorState fields & new)
  - components/tycho-compositor/src/state.rs:579-778 (process_seat_key_input, handle_pointer_motion_logical, handle_pointer_motion_delta, handle_pointer_button)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `src/input.rs`, `src/shell.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/ipc.rs`, `src/layout_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub const BTN_LEFT' components/tycho-compositor/src/input.rs

[MUTATION_SPEC]
Goal: Allow external Wayland clients and remote-session tools to inject keyboard (`zwp_virtual_keyboard_v1`), pointer (`zwlr_virtual_pointer_manager_v1`), and touch (`wl_touch`) input through the exact same unified `TychoCompositorState` seat and `InputRouter` pipeline as physical hardware (`FEAT-0024`).

Contract & Behavior:
  1. **Protocol crate dependencies (`components/tycho-compositor/Cargo.toml`, `Cargo.lock`, `src/lib.rs`):**
     - Add server protocol dependencies to `[dependencies]`: `wayland-protocols = { version = "0.32", features = ["server", "staging", "unstable"] }`, `wayland-protocols-wlr = { version = "0.3", features = ["server"] }`, and `wayland-protocols-misc = { version = "0.3", features = ["server"] }`.
     - Add `wayland-protocols-misc = { version = "0.3", features = ["client"] }` to `[dev-dependencies]` (offline via `CARGO_NET_OFFLINE=true`).
     - Export `pub mod virtual_input;` and `pub use virtual_input::VirtualInputState;` from `src/lib.rs`.
  2. **Unified `zwp_virtual_keyboard_v1` & `zwlr_virtual_pointer_manager_v1` (`components/tycho-compositor/src/virtual_input.rs`):**
     - Define `pub struct VirtualInputState` initialized via `VirtualInputState::new(display_handle: &DisplayHandle) -> Self` and stored on `TychoCompositorState` (`pub virtual_input_state: VirtualInputState`), advertising `zwp_virtual_keyboard_manager_v1` (version 1) and `zwlr_virtual_pointer_manager_v1` (version 2) globals.
     - **`zwp_virtual_keyboard_v1`:** Do **not** use Smithay's `delegate_virtual_keyboard_manager!` (which bypasses `process_seat_key_input` and writes directly to client `wl_keyboard` resources). Implement `GlobalDispatch<ZwpVirtualKeyboardManagerV1, ...>` and `Dispatch<ZwpVirtualKeyboardV1, ...>` directly:
       - Track `keymap_initialized: bool` per virtual keyboard; on `Request::Keymap { format, fd, size }`, validate `format == wl_keyboard::KeymapFormat::XkbV1 as u32` and `size > 0` (setting `keymap_initialized = true`).
       - If `Request::Key` or `Request::Modifiers` arrives when `!keymap_initialized`, post protocol error `zwp_virtual_keyboard_v1::Error::NoKeymap`.
       - On `Request::Key { time, key, state: key_state_raw }`, convert evdev `key` to `Keycode::new(key.saturating_add(8))` and `KeyState` (`1 => KeyState::Pressed`, else `KeyState::Released`) and route strictly through `TychoCompositorState::process_seat_key_input(keycode, key_state, time)` so compositor bindings (`Meta+WASD+Arrow`, `Meta+1..9`), `ModifiersChanged` IPC, and `BUG-0020` orphan-release suppression apply identically.
       - On `Request::Modifiers { mods_depressed, mods_latched, mods_locked, group }`, synchronize lock state (`caps_lock = (mods_locked & 0x02) != 0`, `num_lock = (mods_locked & 0x10) != 0`) through `input_router.update_modifiers(...)` and broadcast `IpcEvent::ModifiersChanged` if changed.
     - **`zwlr_virtual_pointer_manager_v1` (v2):** Implement `create_virtual_pointer` and `create_virtual_pointer_with_output`, routing `Request::Motion` -> `handle_pointer_motion_delta((dx, dy), time)`, `Request::MotionAbsolute` -> validate `x_extent > 0 && y_extent > 0` (posting `zwlr_virtual_pointer_v1::Error::InvalidAxis` if either is `0`) and scale `(x, y)` to `workspaces.output_dimensions()` via `handle_pointer_motion_logical`, `Request::Button` -> `handle_pointer_button(button, button_state, time)`, and `Request::Axis` / `AxisSource` / `AxisStop` / `AxisDiscrete` / `Frame` -> accumulate an `AxisFrame` and flush through `seat.get_pointer()`.
  3. **Unified `wl_touch` seat capability & handlers (`components/tycho-compositor/src/state.rs`):**
     - Call `seat.add_touch();` in `TychoCompositorState::new` so `tycho-seat-0` advertises `wl_seat::Capability::Touch` alongside `Keyboard` and `Pointer`.
     - Add unified touch entry points on `TychoCompositorState`:
       - `pub fn handle_touch_down(&mut self, slot: TouchSlot, pos: (f64, f64), time_msec: u32)` (hit-tests `surface_under`, focuses & raises any hit `Space` window when no `Overlay`/`Top` layer surface intercepts, sets `request_redraw()`, and sends `DownEvent` on `seat.get_touch()`),
       - `pub fn handle_touch_motion(&mut self, slot: TouchSlot, pos: (f64, f64), time_msec: u32)`,
       - `pub fn handle_touch_up(&mut self, slot: TouchSlot, time_msec: u32)`,
       - `pub fn handle_touch_frame(&mut self)`,
       - `pub fn handle_touch_cancel(&mut self)`.

Must still work:
  - Physical `winit` and `drm-kms` keyboard/pointer paths (`process_seat_key_input`, `handle_pointer_*`) and all Phase 1 protocol globals continue functioning unchanged.

Drops: none

Tests:
  - `virtual_keyboard_pointer_and_touch_route_through_unified_seat` in `components/tycho-compositor/src/virtual_input.rs`:
    1. Connect a Wayland client, verify `zwp_virtual_keyboard_manager_v1` and `zwlr_virtual_pointer_manager_v1` globals and `wl_seat` `Touch` capability are advertised.
    2. Initialize a `zwp_virtual_keyboard_v1` keymap, send `Super_L` + `Right` (evdev keycodes `125` and `106`) over `zwp_virtual_keyboard_v1`, and verify `InputRouter` intercepts the hotkey to move tile focus without leaking `Right` press or release to the client, while plain `a` (`30`) forwards cleanly.
    3. Create a `zwlr_virtual_pointer_v1`, send `motion_absolute` + `BTN_LEFT` click over the first window, and verify focus switches back to that window; verify `handle_touch_down` + `handle_touch_frame` + `handle_touch_up` deliver `wl_touch` `down`, `frame`, and `up` events to the target client surface.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub mod virtual_input;' components/tycho-compositor/src/lib.rs && grep -qE 'pub fn handle_touch_down' components/tycho-compositor/src/state.rs && grep -qE 'fn virtual_keyboard_pointer_and_touch_route_through_unified_seat' components/tycho-compositor/src/virtual_input.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2D: Implement Scaling, DMA-BUF & `zwlr_screencopy_manager_v1` Capture Engine (`FEAT-0024`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 2D: Implement `wp_viewporter`, `wp_fractional_scale_v1`, `zwp_linux_dmabuf_v1`, and `zwlr_screencopy_manager_v1` v3 SHM/DMA-BUF frame capture engine in `tycho-compositor` (`FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/capture.rs (NEW)
  - components/tycho-compositor/src/state.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/lib.rs:1-40 (module exports)
  - components/tycho-compositor/src/state.rs:79-190 (TychoCompositorState fields & new)
  - components/tycho-compositor/src/state.rs:833-863 (resize_output)
  - components/tycho-compositor/src/shell.rs:41-44 (BufferHandler)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/input.rs`, `src/virtual_input.rs`, `src/shell.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/ipc.rs`, `src/layout_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub mod virtual_input;' components/tycho-compositor/src/lib.rs

[MUTATION_SPEC]
Goal: Expose `wp_viewporter`, `wp_fractional_scale_v1`, `zwp_linux_dmabuf_v1`, and `zwlr_screencopy_manager_v1` (version 3, SHM + `linux_dmabuf`) on `TychoCompositorState` with both GPU (`GlowRenderer` `Offscreen`/`ExportMem`/`Bind<Dmabuf>`) and headless software SHM fulfillment (`FEAT-0024`).

Contract & Behavior:
  1. **Scaling & DMA-BUF protocol states (`components/tycho-compositor/src/capture.rs`, `src/state.rs`, `src/lib.rs`):**
     - Export `pub mod capture;` and `pub use capture::ScreencopyManagerState;` from `src/lib.rs`.
     - Add `pub viewporter_state: ViewporterState`, `pub fractional_scale_manager_state: FractionalScaleManagerState`, `pub dmabuf_state: DmabufState`, `pub dmabuf_global: Option<DmabufGlobal>`, and `pub screencopy_state: ScreencopyManagerState` to `TychoCompositorState` (initialized in `TychoCompositorState::new`).
     - Delegate `wp_viewporter` (`delegate_viewporter!`), `wp_fractional_scale_v1` (`FractionalScaleHandler` + `delegate_fractional_scale!`), and `zwp_linux_dmabuf_v1` (`DmabufHandler` + `delegate_dmabuf!`).
     - Provide `pub fn sync_surface_fractional_scale(&self, surface: &WlSurface)` and `pub fn sync_all_fractional_scales(&self)` on `TychoCompositorState` (propagating `self.output.current_scale().fractional_scale()` via `with_fractional_scale`), and invoke `self.sync_all_fractional_scales()` inside `resize_output`.
     - Provide `pub fn init_dmabuf_global(&mut self, formats: Vec<smithay::backend::allocator::Format>) -> DmabufGlobal` on `TychoCompositorState`, storing `Some(global)` in `self.dmabuf_global`; in `DmabufHandler::dmabuf_imported`, validate non-zero dimensions and mark valid imports `notifier.successful::<Self>()`.
  2. **`zwlr_screencopy_manager_v1` v3 protocol & fulfillment (`components/tycho-compositor/src/capture.rs`, `src/state.rs`):**
     - Advertise `ZwlrScreencopyManagerV1` global (version 3).
     - On `capture_output` or `capture_output_region`:
       - Intersect requested logical region (`(0, 0, out_w, out_h)` for full output, `(x, y, width, height)` for region) against `(0, 0, out_w as i32, out_h as i32)`. If `width <= 0 || height <= 0` or the clipped intersection is empty, mark the frame terminated and emit `frame.failed()` immediately.
       - Otherwise compute physical pixel capture size `(phys_w, phys_h)` (`>= 1×1`, `stride = phys_w * 4`) using `output.current_scale().fractional_scale()`, emit `frame.buffer(wl_shm::Format::Argb8888, phys_w, phys_h, stride)` and `frame.buffer(wl_shm::Format::Xrgb8888, phys_w, phys_h, stride)`, and when `frame.version() >= 3` emit `frame.linux_dmabuf(Fourcc::Argb8888 as u32, phys_w, phys_h)` followed by `frame.buffer_done()`.
     - On `copy { buffer }` or `copy_with_damage { buffer }`:
       - If the frame already received `copy`/`copy_with_damage` or already failed, post `zwlr_screencopy_frame_v1::Error::AlreadyUsed`.
       - Validate `buffer` as either a matching `wl_shm` buffer (`Argb8888` or `Xrgb8888`, `width == phys_w as i32`, `height == phys_h as i32`, `stride >= (phys_w * 4) as i32`) or a matching `Dmabuf` (`get_dmabuf(&buffer)` with matching `(phys_w, phys_h)`); otherwise post `zwlr_screencopy_frame_v1::Error::InvalidBuffer`.
       - Queue the pending capture on `TychoCompositorState` (`pub fn has_immediate_screencopy(&self) -> bool`), calling `self.request_redraw()` when `!wait_for_damage`.
     - Provide two fulfillment methods on `TychoCompositorState`:
       - `pub fn fulfill_pending_screencopies_software(&mut self, damaged: bool)`: processes queued captures (skipping `wait_for_damage == true` frames until `damaged == true`), fills background clear color `[0.08, 0.09, 0.11, 1.0]` and composites visible committed `wl_shm` client surfaces in back-to-front order (`Background`/`Bottom` layers -> active-workspace `Space` windows -> `Top`/`Overlay` layers) into the client's `wl_shm` buffer (emitting `frame.failed()` for `Dmabuf` targets when no GPU renderer is active), then sends `flags(Flags::empty())`, `damage(0, 0, phys_w, phys_h)` (for `copy_with_damage` on v2+), and `ready(tv_sec_hi, tv_sec_lo, tv_nsec)`.
       - `#[cfg(any(feature = "winit-backend", feature = "drm-kms"))] pub fn fulfill_pending_screencopies_glow(&mut self, renderer: &mut smithay::backend::renderer::glow::GlowRenderer, damaged: bool)`: renders the scene for ready pending captures via `GlowRenderer` (`Bind<Dmabuf>` for `Dmabuf` targets; offscreen `GlesRenderbuffer` + `ExportMem::copy_framebuffer` copied into `wl_shm` buffers for SHM targets) and emits `flags`, optional `damage`, and `ready` (or `failed` on renderer error).

Must still work:
  - Existing `BufferHandler` in `src/shell.rs` and all `wl_shm`, `xdg_shell`, `wlr_layer_shell`, and virtual input globals continue operating without regression.

Drops: none

Tests:
  - `screencopy_viewporter_fractional_scale_and_dmabuf_roundtrip` in `components/tycho-compositor/src/capture.rs`:
    1. Verify Wayland clients see `wp_viewporter`, `wp_fractional_scale_manager_v1`, `zwlr_screencopy_manager_v1` (v3), and (after `state.init_dmabuf_global(...)`) `zwp_linux_dmabuf_v1`.
    2. Attach a `wp_fractional_scale_v1` object to a client surface, call `state.resize_output(3840, 2160, 1.5)`, and verify the client receives `preferred_scale(180)` (`1.5 * 120`).
    3. Map a solid-color `wl_shm` `xdg_toplevel` window, request `capture_output` and `capture_output_region` on `zwlr_screencopy_manager_v1` v3, verify `buffer`, `linux_dmabuf`, and `buffer_done` events arrive, submit a `wl_shm` `copy`, call `state.fulfill_pending_screencopies_software(true)`, and verify `ready` arrives with the window's exact pixel color inside the captured SHM buffer; also verify an out-of-bounds `capture_output_region` immediately emits `failed`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub mod capture;' components/tycho-compositor/src/lib.rs && grep -qE 'pub fn fulfill_pending_screencopies_software' components/tycho-compositor/src/state.rs && grep -qE 'fn screencopy_viewporter_fractional_scale_and_dmabuf_roundtrip' components/tycho-compositor/src/capture.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2E: Wire Fractional Scale, DMA-BUF, Screencopy & Physical Touch Across `shell`, `winit`/`headless` & `drm-kms` (`FEAT-0024`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 2E: Wire commit-time `wp_fractional_scale_v1` updates in `shell.rs`, `zwp_linux_dmabuf_v1` format registration, `zwlr_screencopy_manager_v1` fulfillment, and physical touch input routing across `main.rs` (`headless` + `winit`) and `drm_backend.rs` (`drm-kms`) (`FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/shell.rs
  - components/tycho-compositor/src/main.rs
  - components/tycho-compositor/src/drm_backend.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/shell.rs:57-115 (CompositorHandler::commit)
  - components/tycho-compositor/src/main.rs:123-351 (run_headless, run_winit)
  - components/tycho-compositor/src/drm_backend.rs:1286-1373 (libinput_backend InputEvent match & DrmRuntime loop)
  - components/tycho-compositor/src/capture.rs:1-120 (init_dmabuf_global, sync_surface_fractional_scale, fulfill_pending_screencopies_software, fulfill_pending_screencopies_glow)
  - components/tycho-compositor/src/state.rs:720-815 (handle_touch_down, handle_touch_motion, handle_touch_up, handle_touch_frame, handle_touch_cancel)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/state.rs`, `src/capture.rs`, `src/virtual_input.rs`, `src/input.rs`, `src/ipc.rs`, `src/layout_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn fulfill_pending_screencopies_software' components/tycho-compositor/src/state.rs && grep -qE 'pub fn handle_touch_down' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Connect the Phase 2 scaling, DMA-BUF, screencopy, and touch primitives into live `CompositorHandler::commit`, `run_headless`, `run_winit`, and `run_drm_compositor` execution loops so external capture clients (`grim`, `xdg-desktop-portal-wlr`), fractional-scale clients, and touchscreens work end-to-end across every backend (`FEAT-0024`).

Contract & Behavior:
  1. **Commit-time fractional scale sync (`components/tycho-compositor/src/shell.rs`):**
     - In `CompositorHandler::commit`, call `self.sync_surface_fractional_scale(surface)` so newly committed surfaces immediately receive the output's current `wp_fractional_scale_v1` preferred scale without waiting for a later `resize_output` call.
  2. **`headless` & `winit` backend integration (`components/tycho-compositor/src/main.rs`):**
     - In `run_headless`, consume `let damaged = bootstrap.state.take_needs_redraw();` on each iteration and invoke `bootstrap.state.fulfill_pending_screencopies_software(damaged);` before `flush_clients()`.
     - In `run_winit`:
       - Query renderer DMA-BUF formats (`backend.borrow_mut().renderer().dmabuf_formats().into_iter().collect()`) during startup and call `state.init_dmabuf_global(formats)`.
       - Inside `WinitEvent::Redraw`, invoke `state.fulfill_pending_screencopies_glow(backend.borrow_mut().renderer(), true)` (using the bound/active `GlowRenderer`) and flush clients; in the outer `while state.running` loop, also trigger `backend.borrow().window().request_redraw()` whenever `state.has_immediate_screencopy()` is `true`.
       - Route `InputEvent::TouchDown`, `InputEvent::TouchMotion`, `InputEvent::TouchUp`, `InputEvent::TouchFrame`, and `InputEvent::TouchCancel` (transforming touch coordinates to `state.workspaces.output_dimensions()`) into `state.handle_touch_down`, `handle_touch_motion`, `handle_touch_up`, `handle_touch_frame`, and `handle_touch_cancel`.
  3. **`drm-kms` backend integration (`components/tycho-compositor/src/drm_backend.rs`):**
     - Under `#[cfg(feature = "drm-kms")]` in `run_drm_compositor`:
       - Register `renderer.dmabuf_formats().into_iter().collect()` via `bootstrap.state.init_dmabuf_global(formats)` before entering the DRM loop.
       - Route `libinput` `InputEvent::TouchDown`, `InputEvent::TouchMotion`, `InputEvent::TouchUp`, `InputEvent::TouchFrame`, and `InputEvent::TouchCancel` (using `TouchEventTrait` / `AbsolutePositionEvent::position_transformed` against `Size::<i32, Logical>` from `workspaces.output_dimensions()`) into `runtime.bootstrap.state.handle_touch_*`.
       - In the main DRM loop, capture `let damaged = runtime.bootstrap.state.needs_redraw();` before `render_and_queue_flip()` and call `runtime.bootstrap.state.fulfill_pending_screencopies_glow(&mut runtime.renderer, damaged);` whenever `damaged` or `runtime.bootstrap.state.has_immediate_screencopy()` is `true` before `flush_clients()`.

Must still work:
  - Both default (`winit-backend`), `--no-default-features`, and `--all-features` (`drm-kms`) builds compile cleanly with zero warnings, and VBlank `FramePacer` gating in `drm_backend.rs` remains unlatched when idle.

Drops: none

Tests:
  - `commit_delivers_initial_preferred_fractional_scale` in `components/tycho-compositor/src/shell.rs`: set output scale via `state.resize_output(3840, 2160, 2.0)` **before** a client creates a `wl_surface` + `wp_fractional_scale_v1` and sends its initial `wl_surface.commit()`, round-trip without calling `resize_output` again, and verify the client immediately receives `preferred_scale(240)` (`2.0 * 120`) from `CompositorHandler::commit`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'sync_surface_fractional_scale' components/tycho-compositor/src/shell.rs && grep -qE 'fulfill_pending_screencopies_glow' components/tycho-compositor/src/main.rs && grep -qE 'fulfill_pending_screencopies_glow' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn commit_delivers_initial_preferred_fractional_scale' components/tycho-compositor/src/shell.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 2F: Harden Screencopy Engine, DMA-BUF Validation & Software Subsurface/Popup Compositing (`BUG-0028`, `BUG-0032`, `BUG-0035`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 2F: Fix `--no-default-features` `dead_code` in `capture.rs` (`BUG-0028`), gate screencopy `linux_dmabuf` advertisement + validate DMA-BUF fourcc/imports + honor `TextureMapping::flipped()` (`BUG-0032`), and fix software screencopy back-to-front subsurface stacking, `SubsurfaceCachedState::location`, and `xdg_popup` compositing (`BUG-0035`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/capture.rs
  - components/tycho-compositor/src/state.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/capture.rs:30-175 (CLEAR_COLOR_F32, CaptureTarget, DmabufHandler)
  - components/tycho-compositor/src/capture.rs:241-365 (start_capture_frame, validate_capture_buffer)
  - components/tycho-compositor/src/capture.rs:465-775 (collect_software_surfaces, composite_surface_tree_software, write_bgra_pixels_to_shm, fulfill_pending_screencopies_software_impl)
  - components/tycho-compositor/src/capture.rs:776-967 (fulfill_pending_screencopies_glow_impl)
  - components/tycho-compositor/src/state.rs:125-150 (TychoCompositorState dmabuf fields)
  - components/tycho-compositor/src/state.rs:1254-1291 (init_dmabuf_global, screencopy methods)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not add `#[allow(dead_code)]` to silence `--no-default-features` warnings. Do not modify `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/drm_backend.rs`, `src/shell.rs`, `src/virtual_input.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Make `components/tycho-compositor` pass `cargo clippy --workspace --all-targets --no-default-features -- -D warnings`, prevent headless/unsupported DMA-BUF screencopy or import acceptance, produce upright Glow SHM readbacks even when `TextureMapping::flipped()` is `true`, and composite subsurfaces (with positions) and `xdg_popup`s accurately in back-to-front order during software screencopy.

Contract & Behavior:
  1. **Zero `--no-default-features` warnings (`BUG-0028`, `capture.rs`):**
     - Feature-gate `CLEAR_COLOR_F32` and the `CaptureTarget::Dmabuf` `dmabuf` field (or Glow-only capture target data) with `#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]` so `--no-default-features`, default (`winit-backend`), and `--all-features` (`drm-kms`) all compile with zero clippy warnings under `-D warnings` without using `#[allow(dead_code)]`.
  2. **DMA-BUF format tracking, screencopy `linux_dmabuf` gating, validation & Y-flip (`BUG-0032`, `state.rs`, `capture.rs`):**
     - On `TychoCompositorState` (`state.rs`): store the advertised `HashSet<DrmFormat>` populated by `init_dmabuf_global(&mut self, formats: Vec<DrmFormat>)` and expose `pub fn supports_dmabuf_format(&self, format: DrmFormat) -> bool` and `pub fn supports_dmabuf_fourcc(&self, code: Fourcc) -> bool` (both returning `false` when `self.dmabuf_global.is_none()`).
     - In `start_capture_frame` (`capture.rs`): on v3 frames, emit `frame.linux_dmabuf(Fourcc::Argb8888 as u32, geom.phys_w, geom.phys_h)` **only** when `state.dmabuf_global.is_some() && state.supports_dmabuf_fourcc(Fourcc::Argb8888)`. Always emit `frame.buffer_done()` on v3.
     - In `DmabufHandler::dmabuf_imported` (`capture.rs`): require `size.w > 0 && size.h > 0 && self.supports_dmabuf_format(dmabuf.format())` to call `notifier.successful::<Self>()`; otherwise call `notifier.failed()`.
     - In `validate_capture_buffer` (`capture.rs`): accept `&TychoCompositorState` (or equivalent DMA-BUF support flag) and for `CaptureTarget::Dmabuf` require `state.dmabuf_global.is_some() && state.supports_dmabuf_fourcc(Fourcc::Argb8888) && dmabuf.format().code == Fourcc::Argb8888 && size.w == expected_w && size.h == expected_h`; reject any other DMA-BUF buffer so `handle_copy_request` posts `zwlr_screencopy_frame_v1::Error::InvalidBuffer`.
     - In `write_bgra_pixels_to_shm` and `fulfill_pending_screencopies_glow_impl` (`capture.rs`): import `smithay::backend::renderer::TextureMapping`, inspect `let flip_y = mapping.flipped();` on both the direct `target_fourcc` and fallback `Fourcc::Abgr8888` readback paths, and pass `flip_y` to `write_bgra_pixels_to_shm(..., flip_y)` so when `flip_y == true` source rows are copied in reverse (`src_row = phys_h - 1 - row`), yielding upright BGRA SHM pixels with `ScreencopyFlags::empty()`.
  3. **Software screencopy back-to-front subsurfaces, positions & `xdg_popup`s (`BUG-0035`, `capture.rs`):**
     - In `composite_surface_tree_software`: traverse with `smithay::wayland::compositor::with_surface_tree_upward` (back-to-front painter's order: below-parent subsurfaces -> parent -> above-parent subsurfaces) instead of `with_surface_tree_downward`, and apply `view.offset` (which Smithay populates from `SubsurfaceCachedState::location` for subsurfaces) in **both** the filter closure (propagating to children) **and** the processor closure (positioning the current surface) so positioned subsurfaces render at `parent_loc + view.offset` rather than `(0, 0)`.
     - In `collect_software_surfaces`: for each mapped `Space` window (at `loc`, surface origin `loc - window.geometry().loc`) and each mapped layer surface (at `geo.loc`) in existing back-to-front order, also collect every popup returned by `smithay::desktop::PopupManager::popups_for_surface(root_surface)` immediately after its parent at logical location `parent_origin + popup_offset - popup.geometry().loc` (where `parent_origin` is `loc` for `Space` windows and `geo.loc` for layer surfaces).

Must still work:
  - Existing `wp_viewporter`, `wp_fractional_scale_v1`, `zwp_linux_dmabuf_v1`, and `zwlr_screencopy_manager_v1` v3 round-trips and Glow GPU capture paths continue working without regression.
  - `init_dmabuf_global` signature (`pub fn init_dmabuf_global(&mut self, formats: Vec<DrmFormat>) -> DmabufGlobal`) stays unchanged for `main.rs` and `drm_backend.rs`.

Drops:
  - `zwlr_screencopy_frame_v1`: drop unconditional `linux_dmabuf` advertisement in headless/software mode when `state.dmabuf_global.is_none()` (preventing clients from picking an unsupported DMA-BUF target that always fails).

Tests:
  - `screencopy_viewporter_fractional_scale_and_dmabuf_roundtrip` in `components/tycho-compositor/src/capture.rs` (strengthened for `TASK-0058`):
    1. Issue a v3 `capture_output` BEFORE `state.init_dmabuf_global(...)` and verify `buffer` + `buffer_done` arrive with `linux_dmabufs.is_empty()`; then call `state.init_dmabuf_global([Argb8888/Linear])` and verify subsequent v3 captures advertise `linux_dmabuf`.
    2. Paint a 4-quadrant non-uniform BGRA pattern onto the mapped `xdg_toplevel` SHM buffer, request full capture and a sub-region capture strictly inside the bottom-right quadrant, and assert distinct quadrant colors in full capture and the exact bottom-right quadrant color at `(0, 0)` of the region capture.
    3. Verify `AlreadyUsed` (second `copy` on an already-used frame) and `InvalidBuffer` (mismatched buffer dimensions) protocol errors, and verify `write_bgra_pixels_to_shm` flips rows when `flip_y == true`.
  - `software_screencopy_composites_positioned_subsurfaces_and_popups_back_to_front` in `components/tycho-compositor/src/capture.rs`:
    - Map a parent `wl_shm` `xdg_toplevel`, attach a child `wl_subsurface` placed above parent at `set_position(20, 15)` with a distinct solid color, attach a mapped `xdg_popup` at a distinct position with a third solid color, run `fulfill_pending_screencopies_software(true)`, and assert the captured SHM pixels show the parent color outside overlays, the subsurface color at `(20, 15)` (not `(0, 0)` and not overwritten by parent), and the popup color at the popup's positioned rect.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub fn supports_dmabuf_format' components/tycho-compositor/src/state.rs && grep -qE 'with_surface_tree_upward' components/tycho-compositor/src/capture.rs && grep -qE 'PopupManager::popups_for_surface' components/tycho-compositor/src/capture.rs && grep -qE 'fn software_screencopy_composites_positioned_subsurfaces_and_popups_back_to_front' components/tycho-compositor/src/capture.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2G: Decouple Screencopy Damage Across `capture`, `headless`/`winit` & `drm-kms` (`BUG-0029`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 2G: Decouple immediate `zwlr_screencopy_frame_v1::copy` from `request_redraw()`, propagate real `render_damage` in `run_winit`, and gate `drm-kms` screencopy on active VT session and committed flip damage so `copy_with_damage` never busy-loops during VBlank/VT pause or fires prematurely (`BUG-0029`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/capture.rs
  - components/tycho-compositor/src/main.rs
  - components/tycho-compositor/src/drm_backend.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/capture.rs:390-450 (handle_copy_request)
  - components/tycho-compositor/src/main.rs:135-152 (run_headless loop)
  - components/tycho-compositor/src/main.rs:249-315,373-389 (run_winit WinitEvent::Redraw and outer loop)
  - components/tycho-compositor/src/drm_backend.rs:470-564 (DrmScanoutTracker)
  - components/tycho-compositor/src/drm_backend.rs:1075-1185,1379-1410 (render_and_queue_flip, DRM main loop)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/state.rs`, `src/shell.rs`, `src/virtual_input.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn supports_dmabuf_format' components/tycho-compositor/src/state.rs && grep -qE 'with_surface_tree_upward' components/tycho-compositor/src/capture.rs

[MUTATION_SPEC]
Goal: Eliminate the DRM VBlank/VT-pause `copy_with_damage` spin-loop and stop immediate `copy()` or zero-damage `winit` redraws from prematurely triggering `copy_with_damage` captures or spurious KMS page-flips.

Contract & Behavior:
  1. **Decouple immediate `copy()` from scene damage (`capture.rs`):**
     - In `handle_copy_request`, do **not** call `state.request_redraw()` when `!wait_for_damage`; immediate screencopy wakeups are tracked exclusively via `state.has_immediate_screencopy()` so immediate `copy()` neither triggers spurious KMS flips nor falsely fulfills pending `copy_with_damage` frames.
  2. **Real `winit` damage propagation (`main.rs`):**
     - In `run_winit`'s `WinitEvent::Redraw`, compute `let damaged = render_damage.as_ref().is_some_and(|rects| !rects.is_empty());` and invoke `state.fulfill_pending_screencopies_glow(backend.renderer(), damaged);` instead of hardcoding `true`.
     - Retain `if state.take_needs_redraw() || state.has_immediate_screencopy() { backend.borrow().window().request_redraw(); }` in `run_winit`'s outer loop and `let damaged = bootstrap.state.take_needs_redraw(); bootstrap.state.fulfill_pending_screencopies_software(damaged);` in `run_headless`.
  3. **Active-VT and committed-flip screencopy gating (`drm_backend.rs`):**
     - On `DrmScanoutTracker` (compiled under `#[cfg(any(feature = "drm-kms", test))]`), add `fn screencopy_dispatch(&self, flip_damaged: bool, has_immediate: bool) -> Option<bool>`:
       - Returns `None` whenever `!self.session_active` (VT paused — never invoke `GlowRenderer` screencopy on an inactive VT).
       - Returns `Some(true)` when `self.session_active && flip_damaged` (a KMS flip actually rendered and consumed scene damage).
       - Returns `Some(false)` when `self.session_active && !flip_damaged && has_immediate` (allows immediate `copy()` during VBlank wait without falsely fulfilling `copy_with_damage`).
       - Returns `None` when `self.session_active && !flip_damaged && !has_immediate` (prevents `copy_with_damage` busy-looping while `pending_vblank == true`).
     - Update `DrmRuntime::render_and_queue_flip(&mut self) -> bool` to return `true` only when `queue_buffer` succeeds and `render_damage.as_ref().is_some_and(|rects| !rects.is_empty())` (consuming `take_needs_redraw()`), and `false` otherwise.
     - In `run_drm_compositor`'s main loop: compute `let flip_damaged = if runtime.tracker.can_commit(runtime.bootstrap.state.needs_redraw()) { runtime.render_and_queue_flip() } else { false };`, and invoke `runtime.bootstrap.state.fulfill_pending_screencopies_glow(&mut runtime.renderer, sc_damaged)` **only** when `runtime.tracker.screencopy_dispatch(flip_damaged, runtime.bootstrap.state.has_immediate_screencopy())` returns `Some(sc_damaged)`.

Must still work:
  - Immediate `copy()` captures still fulfill promptly across `headless`, `winit`, and active-VT `drm-kms`, and existing DRM VBlank `FramePacer` / VT-switch / hotplug unit tests continue passing.

Drops: none

Tests:
  - `screencopy_copy_with_damage_waits_for_scene_damage_and_ignores_immediate_copy` in `components/tycho-compositor/src/capture.rs`:
    - Map an SHM `xdg_toplevel`, clear `state.take_needs_redraw()`, submit both a `copy_with_damage` frame (A) and an immediate `copy` frame (B); assert `!state.needs_redraw()` after both requests; run `fulfill_pending_screencopies_software(state.take_needs_redraw())` -> assert frame B emits `ready` while frame A remains pending (neither `ready` nor `failed`); then commit new surface damage (`needs_redraw() == true`) and run `fulfill_pending_screencopies_software(state.take_needs_redraw())` -> assert frame A emits `damage` and `ready`.
  - `drm_scanout_tracker_gates_screencopy_on_vt_pause_and_vblank` in `components/tycho-compositor/src/drm_backend.rs`:
    - Verify `DrmScanoutTracker::screencopy_dispatch`: while active during an in-flight VBlank (`on_flip_queued()`), `(false, false) -> None`, `(false, true) -> Some(false)`, `(true, false) -> Some(true)`; after `on_pause_session()`, `(true, true) -> None` and `(false, true) -> None`; after `on_activate_session()`, `(true, false) -> Some(true)` and `(false, true) -> Some(false)`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'fn screencopy_dispatch' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn screencopy_copy_with_damage_waits_for_scene_damage_and_ignores_immediate_copy' components/tycho-compositor/src/capture.rs && grep -qE 'fn drm_scanout_tracker_gates_screencopy_on_vt_pause_and_vblank' components/tycho-compositor/src/drm_backend.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2H: Persist `OnDemand` Layer Focus, Enforce Already-Mapped Z-Order & Track Per-Button Drag Suppression (`BUG-0030`, `BUG-0033`, `BUG-0034`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 2H: Persist `KeyboardInteractivity::OnDemand` layer focus across commits (`BUG-0030`), add `IpcCommand::FocusWindow`, re-apply z-order in `sync_active_workspace_space` and raise floating windows on `poll_ipc` focus (`BUG-0033`), and track `suppressed_pointer_buttons` per button during `floating_drag` (`BUG-0034`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/ipc.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/shell.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/ipc.rs:34-50,378-600,621-645 (IpcCommand, IpcServer::handle_line, mutation_events)
  - components/tycho-compositor/src/layout_bridge.rs:43-55,216-243 (BridgeError::WindowNotFound, WorkspaceSet::focus_window, window_workspace)
  - components/tycho-compositor/src/state.rs:135-150 (TychoCompositorState focus/drag/z-order fields)
  - components/tycho-compositor/src/state.rs:320-441 (exclusive_layer_surface, map_toplevel_with_fullscreen, unmap_toplevel)
  - components/tycho-compositor/src/state.rs:442-696 (z-order helpers, sync_active_workspace_space, arrange_layers_and_resnap, refresh_keyboard_focus, apply_action)
  - components/tycho-compositor/src/state.rs:785-1050 (focus_on_demand_layer_surface, handle_pointer_button, handle_touch_down)
  - components/tycho-compositor/src/state.rs:1295-1348 (poll_ipc)
  - components/tycho-compositor/src/shell.rs:93-115,314-331 (CompositorHandler::commit layer hook, WlrLayerShellHandler::layer_destroyed)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/capture.rs`, `src/virtual_input.rs`, `src/main.rs`, `src/drm_backend.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn supports_dmabuf_format' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Keep `OnDemand` layer surfaces focused across subsequent `wl_surface.commit`s until explicitly cleared or overridden, keep `Tiled -> Floating -> Fullscreen` stacking deterministic when new windows map or IPC focuses floating windows, and eliminate stuck client buttons and orphan pointer releases across multi-button chords and cancelled drags.

Contract & Behavior:
  1. **`KeyboardInteractivity::OnDemand` layer focus persistence (`BUG-0030`, `state.rs`, `shell.rs`):**
     - Add `on_demand_layer_focus: Option<WlSurface>` to `TychoCompositorState` (initialized to `None`).
     - In `focus_on_demand_layer_surface(&mut self, surface: WlSurface)`: if `self.exclusive_layer_surface().is_some()`, return without modifying `on_demand_layer_focus`; otherwise set `self.on_demand_layer_focus = Some(surface)` and delegate to `self.refresh_keyboard_focus()`.
     - In `refresh_keyboard_focus(&mut self)`:
       - Validate `self.on_demand_layer_focus` against `layer_map_for_output(&self.output)`; clear it to `None` if the surface is no longer mapped on `self.output` or its cached `keyboard_interactivity != KeyboardInteractivity::OnDemand`.
       - Select keyboard focus in priority order: (1) `exclusive_layer_surface()` (`Overlay`/`Top` with `Exclusive`), (2) live `self.on_demand_layer_focus` (with all `xdg_toplevel`s deactivated), (3) active workspace's focused `xdg_toplevel` (with only that toplevel `Activated`).
     - Clear `self.on_demand_layer_focus = None` whenever desktop focus transitions away from the `OnDemand` layer: clicking or touching a `Space` window (`handle_pointer_button`, `handle_touch_down`), mapping a new `xdg_toplevel` on the active workspace (`map_toplevel_with_fullscreen`), changing active workspace or focused window in `apply_action`, or changing active workspace or focused window in `poll_ipc`. Layer unmap (`layer_destroyed` in `shell.rs`) and changing `keyboard_interactivity` away from `OnDemand` on commit clear it automatically via `arrange_layers_and_resnap` -> `refresh_keyboard_focus()`.
  2. **Deterministic already-mapped z-order & IPC floating raise (`BUG-0033`, `ipc.rs`, `state.rs`):**
     - Add `FocusWindow { window_id: u64 }` to `IpcCommand` in `components/tycho-compositor/src/ipc.rs` and handle it in `IpcServer::handle_line`: if `workspaces.window_workspace(TileId(window_id)) != Some(workspaces.active_workspace())`, return `bridge_error_response(BridgeError::WindowNotFound(window_id))` with no events; otherwise call `workspaces.focus_window(TileId(window_id))`, build events via `mutation_events(workspaces, prev_workspace, prev_focused, &[])`, and return `IpcResponse::Ok { version: IPC_PROTOCOL_VERSION, payload: IpcPayload::Ack }`.
     - Call `self.reapply_active_workspace_z_order()` at the end of `sync_active_workspace_space(&mut self)` so newly mapped `Tiled` windows never render above already-mapped `Floating` or `Fullscreen` windows on the active workspace.
     - In `poll_ipc(&mut self)`: when `focus_changed`, if `self.workspaces.focused_window()` is `Some(tile_id)` with `WindowMode::Floating(_)`, promote `tile_id` to the back (top) of `self.floating_z_order`, and call `self.reapply_active_workspace_z_order()` even when `!workspace_changed && !geometry_changed`.
  3. **Per-button `floating_drag` suppression tracking (`BUG-0034`, `state.rs`):**
     - Add `suppressed_pointer_buttons: HashSet<u32>` to `TychoCompositorState` (initialized empty).
     - In `handle_pointer_button`:
       - On `ButtonState::Pressed`: if `self.floating_drag.is_some()`, suppress delivery to clients and insert `button_code` into `self.suppressed_pointer_buttons`; else if `Meta + BTN_LEFT` starts `self.floating_drag = Some(...)`, suppress delivery to clients and insert `button_code` into `self.suppressed_pointer_buttons`; otherwise forward normally without inserting into `self.suppressed_pointer_buttons`.
       - On `ButtonState::Released`: if `self.floating_drag.is_some() && (button_code == BTN_LEFT || !self.input_router.is_pointer_dragging())`, clear `self.floating_drag = None`; then suppress the release to clients **if and only if** `self.suppressed_pointer_buttons.remove(&button_code)` returns `true`.

Must still work:
  - `Exclusive` layer surfaces (`Overlay`/`Top`) continue taking immediate priority over both `OnDemand` layers and `Space` windows.
  - Existing `seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags`, `workspace_sync_preserves_tiled_floating_fullscreen_z_order`, and `precommit_fullscreen_hidpi_resize_and_layer_render_order` tests continue passing.

Drops: none

Tests:
  - `on_demand_layer_focus_persists_across_layer_commits_until_cleared` in `components/tycho-compositor/src/shell.rs`:
    - Map a `Space` `xdg_toplevel` and an `OnDemand` `Top` layer surface, click the `OnDemand` layer surface -> verify seat keyboard focus is the layer surface and the toplevel is deactivated; send another `wl_surface.commit()` on the layer surface -> verify keyboard focus remains on the layer surface; click the `Space` toplevel -> verify focus returns to the toplevel (`Activated`); click the `OnDemand` layer again and either destroy it or change interactivity to `None` + commit -> verify focus returns to the toplevel (`Activated`).
  - `already_mapped_z_order_and_ipc_float_raise_remain_deterministic` in `components/tycho-compositor/src/state.rs`:
    - Map a `Fullscreen` window and a `Floating` window on workspace 1, then map a new `Tiled` window onto workspace 1 without switching workspaces -> assert `space.elements()` back-to-front order is `[Tiled, Floating, Fullscreen]`; then map two overlapping `Floating` windows and issue an `IpcCommand::FocusWindow { window_id }` request via `IpcServer` to focus the lower floating window -> assert `poll_ipc()` promotes it to the top of `space.elements()` (and verify an unknown/inactive `FocusWindow` returns `IpcResponse::Error`).
  - `floating_drag_tracks_suppressed_pointer_buttons_across_chords_and_cancel` in `components/tycho-compositor/src/state.rs`:
    - (a) Press `BTN_RIGHT` (forwarded to client), start `Meta + BTN_LEFT` floating drag (`BTN_LEFT` press suppressed), release `BTN_RIGHT` while still holding `BTN_LEFT` -> verify client receives `BTN_RIGHT` release (not stuck) while drag stays active, then release `BTN_LEFT` -> verify `BTN_LEFT` release is suppressed.
    - (b) Start a `Meta + BTN_LEFT` floating drag, cancel it via `CompositorAction::SwitchWorkspace(2)` (and switch back), then release `BTN_LEFT` -> verify zero orphan `BTN_LEFT` release is delivered to the client.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'FocusWindow' components/tycho-compositor/src/ipc.rs && grep -qE 'on_demand_layer_focus' components/tycho-compositor/src/state.rs && grep -qE 'suppressed_pointer_buttons' components/tycho-compositor/src/state.rs && grep -qE 'fn on_demand_layer_focus_persists_across_layer_commits_until_cleared' components/tycho-compositor/src/shell.rs && grep -qE 'fn already_mapped_z_order_and_ipc_float_raise_remain_deterministic' components/tycho-compositor/src/state.rs && grep -qE 'fn floating_drag_tracks_suppressed_pointer_buttons_across_chords_and_cancel' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2I: Virtual Keyboard XKB Keymap/Modifier Propagation & Virtual Pointer Axis Timestamp (`BUG-0031`, `BUG-0036`, `TASK-0058`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 2I: Parse and install `zwp_virtual_keyboard_v1` XKB keymap fd and propagate depressed/latched/locked/group modifiers into seat XKB + focused client + `InputRouter` (`BUG-0031`), preserve `zwlr_virtual_pointer_v1` axis timestamps when `AxisSource` arrives first (`BUG-0036`), and close remaining Phase 2 virtual-input test blind spots (`TASK-0058`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/virtual_input.rs
  - components/tycho-compositor/src/state.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/virtual_input.rs:1-370 (VirtualKeyboardData, VirtualPointerData, ZwpVirtualKeyboardV1 & ZwlrVirtualPointerV1 Dispatch impls)
  - components/tycho-compositor/src/virtual_input.rs:767-1068 (virtual_keyboard_pointer_and_touch_route_through_unified_seat)
  - components/tycho-compositor/src/state.rs:716-784 (process_seat_key_input)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not add new Cargo dependencies (`smithay::input::keyboard::xkb` is already re-exported). Do not modify `Cargo.toml`, `Cargo.lock`, `src/capture.rs`, `src/shell.rs`, `src/main.rs`, `src/drm_backend.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'on_demand_layer_focus' components/tycho-compositor/src/state.rs && grep -qE 'suppressed_pointer_buttons' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Make `zwp_virtual_keyboard_v1` honor real client-uploaded XKB keymaps and depressed/latched/locked/group modifiers end-to-end (including across subsequent `process_seat_key_input` calls) and ensure `zwlr_virtual_pointer_v1` scroll events preserve real timestamps regardless of `axis_source` ordering.

Contract & Behavior:
  1. **Parse and install `zwp_virtual_keyboard_v1` keymap fd (`BUG-0031`, `virtual_input.rs`):**
     - In `zwp_virtual_keyboard_v1::Request::Keymap { format, fd, size }`: reject `format != wl_keyboard::KeymapFormat::XkbV1 as u32`, `size == 0`, or oversized payloads (`> 4 * 1024 * 1024` bytes) without marking the virtual keyboard initialized.
     - Rewind `File::from(fd)` to offset 0 (best-effort `seek(SeekFrom::Start(0))`), read up to `size` bytes, strip trailing NUL (`\0`) bytes, decode UTF-8, and install onto the seat's `KeyboardHandle` via `keyboard.set_keymap_from_string(state, keymap_text)` (which compiles via `xkbcommon`, updates the seat XKB state, and sends the updated `wl_keyboard.keymap` to focused clients).
     - Mark `VirtualKeyboardData` initialized **only** when `set_keymap_from_string` returns `Ok(())`; malformed keymaps leave `keymap_initialized == false` so subsequent `Key`/`Modifiers` requests post `zwp_virtual_keyboard_v1::Error::NoKeymap`.
  2. **Propagate depressed, latched, locked & group modifiers (`BUG-0031`, `state.rs`, `virtual_input.rs`):**
     - Add `pub fn apply_virtual_keyboard_modifiers(&mut self, mods_depressed: u32, mods_latched: u32, mods_locked: u32, group: u32)` on `TychoCompositorState` (`state.rs`) and call it from `zwp_virtual_keyboard_v1::Request::Modifiers` (after verifying `keymap_initialized`, posting `Error::NoKeymap` if uninitialized):
       - Inside `keyboard.with_xkb_state(self, |ctx| ...)`, clamp/validate `group` against `num_layouts()` and call `xkb.state.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, effective_group)` to compute a fresh `ModifiersState` via `ModifiersState::update_with(&xkb.state)`.
       - Call `keyboard.set_modifier_state(new_mods)` and then re-apply `xkb.state.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, effective_group)` inside `with_xkb_state` so `mods_latched` and `effective_group` remain intact in the live `xkb.state` across subsequent `process_seat_key_input` calls (and `caps_lock`/`num_lock`/`logo`/`shift`/`ctrl`/`alt` are not overwritten by stale seat state).
       - Broadcast `wl_keyboard.modifiers` to `keyboard.current_focus()` via `smithay::input::keyboard::KeyboardTarget::modifiers(&focus, &seat, self, new_mods, SERIAL_COUNTER.next_serial())`.
       - Sync `self.input_router.update_modifiers(...)` from `new_mods` and broadcast any resulting `IpcEvent::ModifierLockChanged`.
  3. **Preserve `zwlr_virtual_pointer_v1` axis timestamp after `AxisSource` (`BUG-0036`, `virtual_input.rs`):**
     - In `VirtualPointerData`, track whether a real timestamp has been recorded for the pending axis frame (e.g., `has_timestamp: bool`) so `Request::AxisSource` initializes a frame without permanently freezing `frame.time = 0`; when a subsequent `Request::Axis`, `Request::AxisDiscrete`, or `Request::AxisStop` arrives before `Request::Frame`, update `frame.time = time` and mark `has_timestamp = true`.
  4. **Existing test compatibility (`virtual_input.rs`):**
     - Update `virtual_keyboard_pointer_and_touch_route_through_unified_seat` to write a real valid XKB keymap string (compiled via `smithay::input::keyboard::xkb::Keymap::new_from_names` and rewound to byte 0) into the keymap fd instead of the dummy `b"xkb_keymap { };\0"`.

Must still work:
  - Physical keyboard input via `process_seat_key_input`, `Meta + WASD` chord interception, `zwlr_virtual_pointer_v1` motion/button/frame routing, and `wl_touch` seat routing continue working without regression.

Drops:
  - `zwp_virtual_keyboard_v1`: drop placeholder acceptance of syntactically invalid dummy keymap strings (e.g. `xkb_keymap { };`); valid XKB v1 keymaps are now required per protocol.

Tests:
  - `virtual_keyboard_keymap_modifiers_no_keymap_and_pointer_axis_timestamp` in `components/tycho-compositor/src/virtual_input.rs`:
    1. Sending `vk.key(...)` or `vk.modifiers(...)` before a valid keymap (including after uploading a malformed keymap fd) triggers `zwp_virtual_keyboard_v1::Error::NoKeymap`.
    2. Uploading a valid XKB v1 keymap fd succeeds and delivers `wl_keyboard.keymap` to the focused client.
    3. Sending `vk.modifiers(logo_mask, 0, caps_lock_mask, 0)` delivers matching `wl_keyboard.modifiers` (`mods_depressed`, `mods_locked`) to the focused client, updates `state.input_router.modifiers()` (`logo == true, caps_lock == true`), and a subsequent `vk.key(time, EVDEV_RIGHT, 1)` triggers `CompositorAction::MoveTile(Right)` while preserving `caps_lock == true`.
    4. Sending `vp.axis_source(Wheel)` followed by `vp.axis(4242, VerticalScroll, 15.0)` and `vp.frame()` delivers `wl_pointer.axis` to the focused client with `time == 4242` (not `0`).

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub fn apply_virtual_keyboard_modifiers' components/tycho-compositor/src/state.rs && grep -qE 'set_keymap_from_string' components/tycho-compositor/src/virtual_input.rs && grep -qE 'fn virtual_keyboard_keymap_modifiers_no_keymap_and_pointer_axis_timestamp' components/tycho-compositor/src/virtual_input.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 2J: Session Lock, Idle Notify & Clipboard/Primary Selection Core (`FEAT-0024`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 2J: Implement `ext-session-lock-v1`, `ext-idle-notify-v1`, `zwlr_data_control_manager_v1`, `ext-data-control-v1`, and `zwp_primary_selection_device_manager_v1` in `tycho-compositor`, wire keyboard/pointer/touch idle activity notifications and selection focus tracking, and enforce session-lock input/focus isolation (`FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/session.rs (NEW)
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/shell.rs
READ_ONLY_REFS:
  - components/tycho-compositor/Cargo.toml:1-31 (existing smithay/wayland-protocols deps; zero new crates needed)
  - components/tycho-compositor/src/state.rs:115-260 (TychoCompositorState fields and constructor)
  - components/tycho-compositor/src/state.rs:600-825 (refresh_keyboard_focus, apply_action, process_seat_key_input)
  - components/tycho-compositor/src/state.rs:930-1215 (surface_under, handle_pointer_*, handle_touch_*)
  - components/tycho-compositor/src/state.rs:1270-1370,1500-1565 (resize_output, sync_all_fractional_scales, init_headless_compositor)
  - components/tycho-compositor/src/shell.rs:160-188,333-341 (SeatHandler, SelectionHandler, delegate macros)
  - docs/DE_ARCHITECTURE.md:93-106 (Protocol Matrix)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/capture.rs`, `src/ipc.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/virtual_input.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn apply_virtual_keyboard_modifiers' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Advertise and handle `ext-session-lock-v1`, `ext-idle-notify-v1`, `zwlr_data_control_manager_v1`, `ext-data-control-v1`, and `zwp_primary_selection_device_manager_v1` in `tycho-compositor` with strict lock-state input/focus/selection isolation and unified physical+virtual idle-activity tracking.

Contract & Behavior:
  1. **Session lock state & protocol handlers (`components/tycho-compositor/src/session.rs` (NEW), `lib.rs`):**
     - Export `pub mod session;` and `pub use session::SessionLockStatus;` from `lib.rs`.
     - Define `pub enum SessionLockStatus { Unlocked, Locking(SessionLocker), Locked }` (using `smithay::wayland::session_lock::SessionLocker`) with `pub fn is_locked(&self) -> bool` returning `true` for both `Locking(_)` and `Locked`.
     - Implement `SessionLockHandler`, `IdleNotifierHandler`, `PrimarySelectionHandler`, `wlr_data_control::DataControlHandler`, and `ext_data_control::DataControlHandler` for `TychoCompositorState`, and invoke `delegate_session_lock!`, `delegate_idle_notify!`, `delegate_primary_selection!`, `delegate_data_control!`, and `delegate_ext_data_control!` for `TychoCompositorState`.
     - `SessionLockHandler::lock(&mut self, confirmation: SessionLocker)`:
       - If already locked (`self.is_session_locked()`), drop `confirmation` immediately (so Smithay emits `ext_session_lock_v1.finished` to the second client) without altering the active lock or existing `LockSurface`s.
       - Otherwise transition to `SessionLockStatus::Locking(confirmation)`, clear `floating_drag` and `on_demand_layer_focus`, call `self.refresh_keyboard_focus()` (which also clears data-device and primary-selection focus), and call `self.request_redraw()`.
     - `SessionLockHandler::new_surface(&mut self, surface: LockSurface, output: WlOutput)`:
       - Ignore if `!self.is_session_locked()`.
       - Resolve target output name (`Output::from_resource(&output).unwrap_or_else(|| self.output.clone()).name()`), compute the output's current logical dimensions `(logical_w, logical_h)` from its current mode and fractional scale (matching `workspaces.output_dimensions()` for the primary output), set `surface.with_pending_state(|s| s.size = Some((logical_w, logical_h).into()))` (Smithay sends the initial configure immediately after `new_surface`), store `surface` in `lock_surfaces`, and call `self.refresh_keyboard_focus()` + `self.request_redraw()`.
     - `SessionLockHandler::unlock(&mut self)`:
       - Transition to `SessionLockStatus::Unlocked`, clear `lock_surfaces`, call `self.refresh_keyboard_focus()` to restore normal focus and `xdg_toplevel::State::Activated`, and call `self.request_redraw()`.
       - Security invariant: if a lock client disconnects or crashes without calling `unlock_and_destroy`, `SessionLockHandler::unlock` is not invoked and the session MUST remain `Locked` (dead `LockSurface`s are ignored via `surface.alive()`).
  2. **Compositor state wiring & session-lock isolation (`components/tycho-compositor/src/state.rs`):**
     - Add fields to `TychoCompositorState`: `pub session_lock_manager_state: SessionLockManagerState`, `pub primary_selection_state: PrimarySelectionState`, `pub wlr_data_control_state: wlr_data_control::DataControlState`, `pub ext_data_control_state: ext_data_control::DataControlState`, `pub idle_notifier_state: Option<IdleNotifierState<Self>>`, `session_lock_status: SessionLockStatus`, and `lock_surfaces: HashMap<String, LockSurface>`.
     - Keep `TychoCompositorState::new` signature unchanged so all existing callers continue compiling untouched: initialize `session_lock_manager_state`, `primary_selection_state`, `wlr_data_control_state` (passing `Some(&primary_selection_state)`), and `ext_data_control_state` (passing `Some(&primary_selection_state)`), with `idle_notifier_state: None`, `session_lock_status: SessionLockStatus::Unlocked`, and empty `lock_surfaces`.
     - Add public methods on `TychoCompositorState`:
       - `pub fn is_session_locked(&self) -> bool`
       - `pub fn active_lock_surface(&self) -> Option<&LockSurface>` (returns the live `LockSurface` for `self.output.name()` only when `is_session_locked()` and `surface.alive()`)
       - `pub fn confirm_pending_session_lock(&mut self) -> bool` (transitions `SessionLockStatus::Locking(locker)` -> `SessionLockStatus::Locked`, calls `locker.lock()`, returns `true`; returns `false` if not in `Locking`)
       - `pub fn attach_idle_notifier(&mut self, loop_handle: LoopHandle<'static, Self>)` (idempotent: initializes `IdleNotifierState::new(&self.display_handle, loop_handle)` only if `self.idle_notifier_state.is_none()`)
       - `pub fn notify_idle_activity(&mut self)` (calls `notifier.notify_activity(&seat)` when `idle_notifier_state` is `Some`)
     - Call `state.attach_idle_notifier(event_loop.handle())` inside `init_headless_compositor` (covering headless, `--check-init`, and `drm-kms`).
     - Call `self.notify_idle_activity()` on unified input entry points: `process_seat_key_input`, `apply_virtual_keyboard_modifiers`, `handle_pointer_motion_logical`, `handle_pointer_button`, `handle_touch_down`, `handle_touch_motion`, `handle_touch_up`.
     - Enforce lock isolation when `self.is_session_locked()`:
       - `refresh_keyboard_focus()`: unset `xdg_toplevel::State::Activated` on all mapped toplevels (sending configure if changed) and set seat keyboard focus strictly to `self.active_lock_surface().map(|s| s.wl_surface().clone())` (or `None` if no live `LockSurface` exists — never an `Overlay`/`Top` layer or `Space` window).
       - `surface_under(pos)`: hit-test only `self.active_lock_surface()` at `(0, 0)` using `under_from_surface_tree`; never hit-test `layer_map` or `space`.
       - `process_seat_key_input`: do not intercept compositor hotkeys (`Meta+Arrow`, `Meta+WASD`, `Meta+Shift+Q`, etc.) while locked; update `input_router.update_modifiers(...)` (broadcasting lock changes for OSD) and forward all keys to the seat keyboard (focused exclusively on `LockSurface` or `None`).
       - `apply_action`: return `Vec::new()` immediately without mutating workspaces, windows, or `self.running` while locked.
       - `handle_pointer_button` & `handle_touch_down`: never focus/raise `Space` windows, never focus `OnDemand` layers, and never start `floating_drag` while locked; forward button/touch events strictly to the seat pointer/touch target.
       - `resize_output`: if a live `LockSurface` exists for `self.output`, update its pending `size` to `Some((logical_w, logical_h).into())` and call `send_configure()`.
       - `sync_all_fractional_scales`: also propagate output fractional scale to `active_lock_surface()` when present.
  3. **Selection focus synchronization (`components/tycho-compositor/src/shell.rs`):**
     - In `SeatHandler::focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&Self::KeyboardFocus>)`: resolve `client = if self.is_session_locked() { None } else { focused.and_then(|s| self.display_handle.get_client(s.id()).ok()) }` and call both `set_data_device_focus(&self.display_handle, seat, client.clone())` and `set_primary_focus(&self.display_handle, seat, client)`.

Must still work:
  - All existing Phase 1–2.1 `xdg-shell`, `zwlr_layer_shell_v1`, `virtual_input`, `capture`, `ipc`, and `drm_backend` unit tests must continue passing without regression.
  - `TychoCompositorState::new` call sites across `state.rs`, `shell.rs`, `capture.rs`, `virtual_input.rs`, and `main.rs` must compile without modification.

Drops: none

Tests:
  - `session_lock_lifecycle_focus_isolation_and_duplicate_rejection` in `components/tycho-compositor/src/session.rs`:
    - Connect a normal client (`xdg_toplevel`) + locker client A + locker client B over `UnixStream::pair()`; client A calls `ext_session_lock_manager_v1.lock()` -> assert `state.is_session_locked()`, `toplevel` loses `Activated`, keyboard focus is `None`; client B calls `lock()` concurrently -> assert client B receives `ext_session_lock_v1.finished`; call `confirm_pending_session_lock()` -> assert client A receives `locked`; client A creates `get_lock_surface` -> assert configure matches logical output size and seat keyboard focus moves to the `LockSurface`; send `Meta+Shift+Q` (`ExitSession`) and `Meta+Right` through `process_seat_key_input` while locked -> assert `state.running == true`, hotkey is NOT intercepted, and workspace layout is unchanged; call `unlock_and_destroy` -> assert `!state.is_session_locked()` and focus + `Activated` return to `toplevel`; lock again and drop locker client without `unlock_and_destroy` -> assert `state.is_session_locked()` remains `true` and `active_lock_surface().is_none()`.
  - `idle_notify_fires_idled_and_resumes_on_unified_input` in `components/tycho-compositor/src/session.rs`:
    - Bootstrap via `init_headless_compositor`, connect a client binding `ext_idle_notifier_v1`, create a 30ms idle notification on the seat, dispatch the calloop event loop until `idled` fires, then inject input via `handle_pointer_motion_logical` (and repeat after a second `idled` via `handle_touch_down`) -> assert `resumed` arrives promptly each time.
  - `data_control_and_primary_selection_globals_and_offer_roundtrip` in `components/tycho-compositor/src/session.rs`:
    - Connect two clients (a clipboard manager binding `zwlr_data_control_manager_v1` / `ext_data_control_manager_v1` and a regular client binding `wl_data_device_manager` + `zwp_primary_selection_device_manager_v1`), verify all three globals are advertised, set clipboard and primary selections via data-control, focus the regular client's surface -> verify the client receives both `wl_data_device.selection` and `zwp_primary_selection_device_v1.selection` offers with the offered MIME type, then lock the session -> verify selection focus clears while locked.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub enum SessionLockStatus' components/tycho-compositor/src/session.rs && grep -qE 'pub fn is_session_locked' components/tycho-compositor/src/state.rs && grep -qE 'pub fn confirm_pending_session_lock' components/tycho-compositor/src/state.rs && grep -qE 'pub fn attach_idle_notifier' components/tycho-compositor/src/state.rs && grep -qE 'pub fn notify_idle_activity' components/tycho-compositor/src/state.rs && grep -qE 'set_primary_focus' components/tycho-compositor/src/shell.rs && grep -qE 'fn session_lock_lifecycle_focus_isolation_and_duplicate_rejection' components/tycho-compositor/src/session.rs && grep -qE 'fn idle_notify_fires_idled_and_resumes_on_unified_input' components/tycho-compositor/src/session.rs && grep -qE 'fn data_control_and_primary_selection_globals_and_offer_roundtrip' components/tycho-compositor/src/session.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2K: Enforce Session-Lock Render & Screencopy Blackout + Attach `IdleNotifierState` to `winit` (`FEAT-0024`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 2K: Enforce `ext-session-lock-v1` `LockSurface`-only rendering and solid-black blackout across `capture`, `headless`, `winit`, and `drm-kms`, confirm pending session locks after cleared frames, and attach `IdleNotifierState` to the `winit` event loop (`FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/capture.rs
  - components/tycho-compositor/src/main.rs
  - components/tycho-compositor/src/drm_backend.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/state.rs:115-260 (TychoCompositorState lock & idle methods from STEP 2J)
  - components/tycho-compositor/src/capture.rs:501-537,750-955 (collect_software_surfaces, fulfill_pending_screencopies_software_impl, fulfill_pending_screencopies_glow_impl)
  - components/tycho-compositor/src/main.rs:123-152,194-395 (run_headless, run_winit)
  - components/tycho-compositor/src/drm_backend.rs:1087-1200 (DrmRuntime::render_and_queue_flip)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/state.rs`, `src/shell.rs`, `src/session.rs`, `src/ipc.rs`, `src/virtual_input.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn is_session_locked' components/tycho-compositor/src/state.rs && grep -qE 'pub fn confirm_pending_session_lock' components/tycho-compositor/src/state.rs && grep -qE 'pub fn attach_idle_notifier' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Guarantee that while `ext-session-lock-v1` is active, neither display scanout (`winit` / `drm-kms`) nor `zwlr_screencopy_manager_v1` (GPU or software) ever exposes normal windows, popups, or layer-shell surfaces, and ensure `winit` runs `ext-idle-notify-v1` timers on its event loop.

Contract & Behavior:
  1. **Software & GPU lock blackout (`components/tycho-compositor/src/capture.rs`):**
     - Define pure black blackout clear colors (`[0u8, 0, 0, 255]` BGRA for software and `[0.0f32, 0.0, 0.0, 1.0]` RGBA for GPU).
     - In `collect_software_surfaces(state)`: when `state.is_session_locked()` is `true`, do **not** include any `layer_map` surfaces, `Space` windows, or `xdg_popup`s; return only `state.active_lock_surface()` positioned at `(0, 0)` (or an empty `Vec` if no live `LockSurface` exists).
     - In `fulfill_pending_screencopies_software_impl`: fill the software canvas with pure black `[0, 0, 0, 255]` when `state.is_session_locked()` is `true` (preserving `CLEAR_BGRA` when unlocked).
     - Add a shared public GPU render helper (compiled under `#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]`) `pub fn render_output_or_lock_glow(...)` that renders either:
       - When `state.is_session_locked()` is `true`: build `WaylandSurfaceRenderElement<GlowRenderer>` strictly from `state.active_lock_surface()` via `render_elements_from_surface_tree` (or empty slice when none) and call `damage_tracker.render_output(renderer, framebuffer, age, &elements, [0.0, 0.0, 0.0, 1.0])` (zero `Space` windows, zero `layer_map` surfaces).
       - When `state.is_session_locked()` is `false`: delegate to `smithay::desktop::space::render_output` with `[&state.space]` and `&[]` for `custom_elements` using the desktop clear color.
     - Use `render_output_or_lock_glow` across all three GPU capture branches (full DMA-BUF, sub-region DMA-BUF, SHM offscreen) inside `fulfill_pending_screencopies_glow_impl`.
  2. **`headless` & `winit` lock blackout, confirmation & idle attachment (`components/tycho-compositor/src/main.rs`):**
     - In `run_headless`: after `fulfill_pending_screencopies_software(damaged)` on each tick, call `bootstrap.state.confirm_pending_session_lock()` and, when locked with an active `LockSurface`, send frame callbacks via `send_frames_surface_tree` to the lock surface.
     - In `run_winit`:
       - Call `state.attach_idle_notifier(event_loop.handle())` immediately after `TychoCompositorState::new(...)`.
       - In `WinitEvent::Redraw`, render through `tycho_compositor::capture::render_output_or_lock_glow(...)` instead of calling `space::render_output` directly.
       - After `backend.submit(render_damage.as_deref())` succeeds, call `state.confirm_pending_session_lock()` so `ext_session_lock_v1.locked` is emitted only after a cleared/lock frame is presented.
       - Frame callbacks in `WinitEvent::Redraw`: when `state.is_session_locked()`, send `wl_surface` frame callbacks ONLY to `state.active_lock_surface()` via `send_frames_surface_tree` (skipping `state.space` windows and `layer_map` layers); when unlocked, retain existing `space` + `layer_map` frame callbacks.
  3. **`drm-kms` lock blackout & confirmation (`components/tycho-compositor/src/drm_backend.rs`):**
     - In `DrmRuntime::render_and_queue_flip`, render through `crate::capture::render_output_or_lock_glow(...)` instead of calling `space::render_output` directly.
     - On successful `queue_buffer(...)`, call `self.bootstrap.state.confirm_pending_session_lock()`, and when `self.bootstrap.state.is_session_locked()`, send frame callbacks ONLY to `active_lock_surface()` via `send_frames_surface_tree` (skipping `space` windows and `layer_map` layers).

Must still work:
  - Unlocked rendering, damage propagation, immediate `copy()` vs `copy_with_damage` behavior, and `--no-default-features` / default / `--all-features` compilation with zero `dead_code` warnings must remain intact.

Drops: none

Tests:
  - `software_screencopy_blackout_hides_windows_and_layers_while_locked` in `components/tycho-compositor/src/capture.rs`:
    - Map an `xdg_toplevel` filled with solid red BGRA and a `zwlr_layer_shell_v1` `Top` surface filled with solid green BGRA; capture unlocked -> assert red and green pixels are present.
    - Lock the session via `ext_session_lock_manager_v1.lock()` without attaching a `LockSurface` yet, capture -> assert every pixel in the captured SHM buffer is solid black `[0, 0, 0, 255]` (zero red or green pixels).
    - Confirm lock, attach/ack/commit a full-output solid blue `LockSurface`, capture -> assert blue pixels are present and zero red or green pixels appear.
    - Call `unlock_and_destroy`, capture -> assert red and green desktop pixels reappear.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub fn render_output_or_lock_glow' components/tycho-compositor/src/capture.rs && grep -qE 'attach_idle_notifier' components/tycho-compositor/src/main.rs && grep -qE 'confirm_pending_session_lock' components/tycho-compositor/src/main.rs && grep -qE 'confirm_pending_session_lock' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn software_screencopy_blackout_hides_windows_and_layers_while_locked' components/tycho-compositor/src/capture.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2L: Fix `BUG-0037` Focus Clear & Extend `TYCHO_COMPOSITOR_SOCK` With Lock State + `InjectTouch` (`BUG-0037`, `FEAT-0024`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 2L: Clear `on_demand_layer_focus` when IPC `FocusWindow` or window-targeting `apply_action` targets the already-focused window (`BUG-0037`), expose `caps_lock`/`num_lock`/`locked` in `CompositorStateSnapshot`, gate mutating IPC commands while locked, and add `IpcCommand::InjectTouch` routed through the unified seat touch pipeline (`FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/ipc.rs
  - components/tycho-compositor/src/state.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/ipc.rs:27-160,204-225,379-620 (IpcRequest, IpcCommand, CompositorStateSnapshot, IpcServer, handle_line)
  - components/tycho-compositor/src/state.rs:668-740 (apply_action)
  - components/tycho-compositor/src/state.rs:1106-1216 (handle_touch_*)
  - components/tycho-compositor/src/state.rs:1416-1488 (poll_ipc)
  - components/tycho-compositor/src/input.rs:24-34,65-68 (ModifierState, InputRouter::modifiers)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/shell.rs`, `src/session.rs`, `src/capture.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/virtual_input.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn is_session_locked' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Eliminate the `OnDemand` layer focus trap when IPC `FocusWindow` or window-targeting `apply_action` targets the already-focused window (`BUG-0037`), surface `caps_lock`/`num_lock`/`locked` in `GetState`, reject mutating IPC commands during session lock, and allow virtual touch injection over `TYCHO_COMPOSITOR_SOCK`.

Contract & Behavior:
  1. **IPC types & server runtime flags (`components/tycho-compositor/src/ipc.rs`, `lib.rs`):**
     - Define `pub enum TouchAction` (`Debug, Clone, Copy, PartialEq, Serialize, Deserialize`) with variants `Down { slot: u32, x: f64, y: f64, time_msec: u32 }`, `Motion { slot: u32, x: f64, y: f64, time_msec: u32 }`, `Up { slot: u32, time_msec: u32 }`, `Frame`, and `Cancel`. Re-export `TouchAction` from `lib.rs`.
     - Add `InjectTouch { action: TouchAction }` to `IpcCommand` (dropping `Eq` on `IpcCommand` and `IpcRequest` while keeping `Debug, Clone, PartialEq, Serialize, Deserialize`).
     - Extend `CompositorStateSnapshot` with `#[serde(default)] pub caps_lock: bool`, `#[serde(default)] pub num_lock: bool`, and `#[serde(default)] pub locked: bool`.
     - Preserve `IpcServer::poll_once(&mut self, workspaces: &mut WorkspaceSet) -> Result<Vec<IpcEvent>, IpcError>` signature unchanged so existing callers and unit tests keep working.
     - Add methods on `IpcServer`:
       - `pub fn sync_runtime_flags(&mut self, caps_lock: bool, num_lock: bool, locked: bool)` (stores flags reported in `GetState` and checked by lock gating).
       - `pub fn take_focus_window_requested(&mut self) -> bool` (returns and clears a flag set to `true` whenever `IpcCommand::FocusWindow` succeeds, even if the target window was already focused).
       - `pub fn take_pending_touch_actions(&mut self) -> Vec<TouchAction>` (drains queued `InjectTouch` actions accepted during `poll_once`).
     - In `IpcServer::handle_line`:
       - Populate `caps_lock`, `num_lock`, and `locked` in `IpcCommand::GetState`.
       - When `self.locked` is `true`, reject mutating session/workspace/window commands (`SwitchWorkspace`, `FocusWindow`, `ResizeActive`, `MoveActive`, `EdgeJumpActive`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset`, `ExitSession`) with `IpcResponse::Error { version: IPC_PROTOCOL_VERSION, code: "session_locked".to_string(), message: ... }` without mutating `workspaces` or setting `exit_requested`. Keep read-only queries (`Ping`, `GetState`, `GetWorkspaces`, `GetOutputs`, `SubscribeEvents`) and `InjectTouch` allowed.
       - For `IpcCommand::InjectTouch { action }`: validate that `x.is_finite() && y.is_finite()` on `Down`/`Motion` (returning `IpcResponse::Error` with code `"invalid_request"` otherwise); queue valid actions into `pending_touch_actions` and return `IpcPayload::Ack`.
       - For `IpcCommand::FocusWindow { window_id }`: on success, set `focus_window_requested = true` regardless of whether `tile_id == prev_focused`.
  2. **`BUG-0037` clear & IPC dispatch (`components/tycho-compositor/src/state.rs`):**
     - In `TychoCompositorState::apply_action`: when unlocked, clear `self.on_demand_layer_focus = None` whenever `active_workspace != prev_workspace || focus_changed || !commits.is_empty()` (covering `ToggleFullscreen`, `ToggleFloating`, `ResizeEdge`, `MoveTile`, `EdgeJump`, and `ApplyZonePreset` even when targeting the already-focused window).
     - In `TychoCompositorState::poll_ipc`:
       - Before `ipc.poll_once(&mut self.workspaces)`, call `ipc.sync_runtime_flags(mods.caps_lock, mods.num_lock, self.is_session_locked())` using `self.input_router.modifiers()`.
       - After `ipc.poll_once(...)`, drain `let focus_requested = ipc.take_focus_window_requested();` and `let touch_actions = ipc.take_pending_touch_actions();`.
       - Clear `self.on_demand_layer_focus = None` whenever `workspace_changed || focus_changed || focus_requested || geometry_changed`.
       - If `focus_changed || focus_requested`, promote the focused window to the top of `self.floating_z_order` when it is `WindowMode::Floating(_)`, and call `self.reapply_active_workspace_z_order()`.
       - Call `self.refresh_keyboard_focus()` and `self.request_redraw()` whenever `geometry_changed || workspace_changed || focus_changed || focus_requested`.
       - Dispatch each drained `TouchAction` through `handle_touch_down` (`TouchSlot::from(Some(slot))`), `handle_touch_motion`, `handle_touch_up`, `handle_touch_frame`, or `handle_touch_cancel` (so IPC touch uses the exact unified seat pipeline, including idle activity and session-lock isolation).

Must still work:
  - All existing `ipc.rs` framing/backpressure/mutation-event tests and `state.rs` `FocusWindow` / `OnDemand` layer tests must keep passing unchanged.

Drops: none

Tests:
  - `ipc_same_window_focus_and_action_clear_on_demand_layer_focus` in `components/tycho-compositor/src/state.rs`:
    - Map `tile1` on workspace 1 and an `OnDemand` `Top` layer surface, click the `OnDemand` layer so `tile1` loses keyboard focus and `Activated` state while `workspaces.focused_window() == Some(tile1)`.
    - Send `IpcCommand::FocusWindow { window_id: tile1.0 }` over `IpcServer` and call `poll_ipc()` -> assert `Ok(Ack)`, seat keyboard focus returns to `tile1`, and `tile1` receives `xdg_toplevel::State::Activated`.
    - Click the `OnDemand` layer again and invoke `state.apply_action(CompositorAction::ToggleFullscreen)` -> assert `on_demand_layer_focus` clears and keyboard focus + `Activated` return to `tile1`.
  - `ipc_state_snapshot_locks_session_gate_and_inject_touch_roundtrip` in `components/tycho-compositor/src/state.rs`:
    - Toggle `caps_lock = true, num_lock = true` in `input_router`, query `IpcCommand::GetState` -> assert `snapshot.caps_lock == true`, `snapshot.num_lock == true`, `snapshot.locked == false`.
    - Send `IpcCommand::InjectTouch` (`Down` + `Frame` + `Up` + `Frame`) over a mapped client surface (plus verify non-finite `NaN` returns `Error`) -> assert the Wayland client receives `wl_touch.down`, `frame`, and `up` at the injected logical coordinates.
    - Lock the session via `ext_session_lock_manager_v1.lock()`, query `GetState` -> assert `snapshot.locked == true`; send `SwitchWorkspace { index: 2 }`, `FocusWindow`, and `ExitSession` -> assert each returns `IpcResponse::Error` with `code == "session_locked"` and `state.running == true`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub enum TouchAction' components/tycho-compositor/src/ipc.rs && grep -qE 'InjectTouch' components/tycho-compositor/src/ipc.rs && grep -qE 'pub fn take_focus_window_requested' components/tycho-compositor/src/ipc.rs && grep -qE 'fn ipc_same_window_focus_and_action_clear_on_demand_layer_focus' components/tycho-compositor/src/state.rs && grep -qE 'fn ipc_state_snapshot_locks_session_gate_and_inject_touch_roundtrip' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2M: Optional Rootless `XWayland` Bridge (`--features xwayland`, `X11Wm`, HiDPI `Xft/DPI`) (`FEAT-0024`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 2M: Add the optional `xwayland` Cargo feature (`smithay/xwayland`), implement `XWaylandShellState`, `X11Wm`/`XwmHandler`, HiDPI `client_scale` + `Xft/DPI` XSETTINGS sync, `WorkspaceSet`/`Space` X11 window integration, and safe `XWaylandClientData` handling in `tycho-compositor` (`FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/xwayland_bridge.rs (NEW)
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/shell.rs
READ_ONLY_REFS:
  - components/tycho-compositor/Cargo.toml:1-31 (existing feature flags and smithay 0.7 dep)
  - components/tycho-compositor/src/state.rs:122-287,538-775,1145-1322,1430-1540 (TychoCompositorState, apply_window_rect, refresh_keyboard_focus, pointer/touch focus, resize_output, sync_all_fractional_scales)
  - components/tycho-compositor/src/shell.rs:47-117 (CompositorHandler::client_compositor_state and commit)
  - docs/DE_ARCHITECTURE.md:37,65,104 (optional XWayland rootless bridge)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not enable `xwayland` in `default` features in `Cargo.toml`. Do not add any new direct `[dependencies]` in `Cargo.toml` (`smithay/xwayland` resolves its pre-cached transitive crates from `CARGO_HOME` offline). Do not modify `src/main.rs`, `src/drm_backend.rs`, `src/capture.rs`, `src/ipc.rs`, `src/session.rs`, `src/virtual_input.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn render_output_or_lock_glow' components/tycho-compositor/src/capture.rs && grep -qE 'InjectTouch' components/tycho-compositor/src/ipc.rs

[MUTATION_SPEC]
Goal: Provide a clean, feature-gated rootless `XWayland` subsystem (`--features xwayland`) that maps managed X11 windows into `WorkspaceSet`/`Space` with instant-snap tiling, keeps override-redirect popups untiled at their requested coordinates, propagates output HiDPI scaling to `XWayland` (`client_scale` + `Xft/DPI`), and leaves default/minimal builds completely free of XWayland overhead.

Contract & Behavior:
  1. **Feature gate (`components/tycho-compositor/Cargo.toml`, `Cargo.lock`):**
     - Add `xwayland = ["smithay/xwayland"]` under `[features]` without adding `xwayland` to `default`. Keep `Cargo.lock` resolved strictly offline (`CARGO_NET_OFFLINE=true`) against pre-cached `CARGO_HOME` crates.
  2. **XWayland bridge module (`components/tycho-compositor/src/xwayland_bridge.rs` (NEW), `lib.rs`):**
     - Export `pub mod xwayland_bridge;` and `pub use xwayland_bridge::xft_dpi_for_scale;` from `lib.rs`.
     - Always compile `pub fn xft_dpi_for_scale(scale: f64) -> i32`: clamps non-finite or `<= 0.0` scales to `1.0` and returns `(96.0 * effective_scale * 1024.0).round() as i32` (XSETTINGS 1024-scaled DPI: `98304` at `1.0`, `147456` at `1.5`, `196608` at `2.0`).
     - Under `#[cfg(feature = "xwayland")]`:
       - Define `XWaylandRuntime` holding the spawned `XWayland` client, `Option<X11Wm>`, `Option<u32>` display number, and pending/override-redirect `X11Surface` tracking.
       - Implement `XWaylandShellHandler` (`delegate_xwayland_shell!(TychoCompositorState)`) and `XwmHandler` for `TychoCompositorState`:
         - Handle both ordering sequences of `XwmHandler::map_window_request` and `XWaylandShellHandler::surface_associated`: once a managed (non-override-redirect) `X11Surface` has both a map request and an associated `WlSurface`, allocate a `TileId`, map into `WorkspaceSet` (using `x11.class()` / `x11.instance()` as `app_id`), configure instant-snap geometry via `x11.configure(...)` and `x11.set_mapped(true)`, wrap in `Window::new_x11_window(x11)`, insert into `tile_to_window` + `surface_to_tile` + `x11_window_to_tile` + `Space`, apply z-order, refresh keyboard focus, and request redraw.
         - `mapped_override_redirect_window`: map `Window::new_x11_window(window)` into `Space` at `window.geometry().loc` without inserting into `WorkspaceSet` tiling, and unmap cleanly on `unmapped_window` / `destroyed_window`.
         - `unmapped_window` & `destroyed_window`: cleanly unmap managed or override-redirect X11 windows from `Space`, `WorkspaceSet`, `tile_to_window`, `surface_to_tile`, and `x11_window_to_tile`, refresh keyboard focus, and request redraw.
         - `configure_request`: for managed tiled windows, enforce the committed `WorkspaceSet` rect via `window.configure(rect)`; for floating or override-redirect windows, honor requested position/size.
         - `fullscreen_request` & `unfullscreen_request`: route through `WorkspaceSet::set_fullscreen` and `apply_window_rect`.
         - `new_selection` / `send_selection`: handle cleanly without panicking.
       - Provide **`pub fn spawn_xwayland(&mut self, loop_handle: LoopHandle<'static, Self>) -> Result<(), String>`** on `TychoCompositorState` inside `components/tycho-compositor/src/xwayland_bridge.rs` (must be `pub` so `main.rs` binary target can invoke it in `STEP 2N` and `-D warnings` has zero `dead_code` in `STEP 2M`): spawns `XWayland::spawn(&self.display_handle, None, ..., Stdio::null(), Stdio::null(), |_| {})`, initializes `XWaylandClientData`'s `compositor_state.set_client_scale(...)`, registers the `XWayland` calloop source (storing `client` in `XWaylandRuntime`); on `XWaylandEvent::Ready { x11_socket, display_number }`, starts `X11Wm::start_wm(...)`, stores `display_number`, best-effort sets `let _ = wm.set_randr_primary_output(Some(&self.output));` (ignoring `OutputUnknown` before RandR output sync), and applies `Xft/DPI` via `set_xsettings` (`std::iter::once((String::from("Xft/DPI"), Value::Integer(xft_dpi_for_scale(scale))))`).
       - Provide **`pub fn sync_xwayland_scale(&mut self)`** on `TychoCompositorState` inside `components/tycho-compositor/src/xwayland_bridge.rs`: updates `XWaylandClientData`'s `compositor_state.set_client_scale(scale)` and `xwm.set_xsettings(std::iter::once((String::from("Xft/DPI"), Value::Integer(xft_dpi_for_scale(scale)))))`.
  3. **Unified `Window` & `ClientState` support (`components/tycho-compositor/src/state.rs`, `shell.rs`):**
     - On `TychoCompositorState`: under `#[cfg(feature = "xwayland")]`, add `pub xwayland_shell_state: XWaylandShellState`, `xwayland_runtime: XWaylandRuntime`, and `x11_window_to_tile: HashMap<u32, TileId>`.
     - Always expose `pub fn xwayland_display(&self) -> Option<u32>` (returns `self.xwayland_runtime.display_number` under `#[cfg(feature = "xwayland")]`, else `None`).
     - Update `apply_window_rect`, `refresh_keyboard_focus` (including deactivating `x11_surface()` when `is_session_locked()` is `true`), `handle_pointer_button`, `handle_touch_down`, and `sync_all_fractional_scales` in `state.rs` so `Window` handles both `window.toplevel()` (Wayland) and `#[cfg(feature = "xwayland")] window.x11_surface()` (sending `x11.configure(...)`, `x11.set_fullscreen(...)`, `x11.set_activated(...)`, extracting `x11.wl_surface()` for seat focus, and resolving `TileId` on pointer/touch click).
     - Call `self.sync_xwayland_scale()` in `resize_output` under `#[cfg(feature = "xwayland")]`.
     - In `shell.rs` (`CompositorHandler::client_compositor_state`): under `#[cfg(feature = "xwayland")]`, check `client.get_data::<XWaylandClientData>().map(|d| &d.compositor_state)` before falling back to `ClientState` so XWayland clients never panic.

Must still work:
  - Builds and tests under `--no-default-features`, default (`winit-backend`), `--features xwayland`, and `--all-features` must all compile with zero warnings under `-D warnings` and pass all existing Wayland/DRM/IPC/capture tests.

Drops: none

Tests:
  - `xft_dpi_for_scale_computes_xsettings_fixed_point` in `components/tycho-compositor/src/xwayland_bridge.rs`:
    - Assert `xft_dpi_for_scale(1.0) == 98_304`, `xft_dpi_for_scale(1.5) == 147_456`, `xft_dpi_for_scale(2.0) == 196_608`, and invalid scales (`0.0`, `-1.0`, `f64::NAN`, `f64::INFINITY`) clamp safely to `98_304`.
  - `xwayland_shell_global_hidden_from_regular_clients_and_defaults_inactive` in `components/tycho-compositor/src/xwayland_bridge.rs` (under `#[cfg(feature = "xwayland")]`):
    - Construct `TychoCompositorState`, verify `state.xwayland_display() == None` prior to spawn, connect a regular Wayland client (`ClientState`) over `UnixStream::pair()`, and verify `xwayland_shell_v1` is NOT advertised to regular non-XWayland clients (enforcing Smithay's `XWaylandClientData` filter) while all other Phase 1–2B globals remain advertised.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features xwayland -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --features xwayland && cargo test --workspace --all-features) && grep -qE '^xwayland = \["smithay/xwayland"\]' components/tycho-compositor/Cargo.toml && grep -qE 'pub fn xft_dpi_for_scale' components/tycho-compositor/src/xwayland_bridge.rs && grep -qE 'pub fn spawn_xwayland' components/tycho-compositor/src/xwayland_bridge.rs && grep -qE 'pub fn xwayland_display' components/tycho-compositor/src/state.rs && grep -qE 'XWaylandClientData' components/tycho-compositor/src/shell.rs && grep -qE 'fn xft_dpi_for_scale_computes_xsettings_fixed_point' components/tycho-compositor/src/xwayland_bridge.rs && grep -qE 'fn xwayland_shell_global_hidden_from_regular_clients_and_defaults_inactive' components/tycho-compositor/src/xwayland_bridge.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2N: Wire `--xwayland` CLI Flag Across Backends & X11 Software Screencopy (`FEAT-0024`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 2N: Add the `--xwayland` CLI flag to `tycho-compositor` across `headless`, `winit`, and `drm-kms` backends (with clear feature-disabled errors when built without `--features xwayland`) and include X11 `Window` surfaces in software screencopy (`FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/main.rs
  - components/tycho-compositor/src/drm_backend.rs
  - components/tycho-compositor/src/capture.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/xwayland_bridge.rs:1-120 (spawn_xwayland signature)
  - components/tycho-compositor/src/main.rs:19-165,168-255,422-473 (CliArgs, parse_args, run_headless, run_winit, main)
  - components/tycho-compositor/src/drm_backend.rs:17-55,945-965,1917-1934 (DrmBackendConfig, DrmBackendError, run_drm_compositor bootstrap, DrmBackendConfig struct literal in test)
  - components/tycho-compositor/src/capture.rs:508-553 (collect_software_surfaces)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/state.rs`, `src/shell.rs`, `src/xwayland_bridge.rs`, `src/ipc.rs`, `src/session.rs`, `src/virtual_input.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn xft_dpi_for_scale' components/tycho-compositor/src/xwayland_bridge.rs && grep -qE 'pub fn spawn_xwayland' components/tycho-compositor/src/xwayland_bridge.rs && grep -qE 'pub fn xwayland_display' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Allow operators and `session-entry` to opt in to rootless `XWayland` at runtime via `--xwayland` on any backend (`headless`, `winit`, `drm`), fail fast with an actionable error if `--xwayland` is requested without the `xwayland` Cargo feature, and ensure software screencopy composites mapped X11 windows alongside Wayland windows.

Contract & Behavior:
  1. **CLI `--xwayland` option & backend wiring (`components/tycho-compositor/src/main.rs`):**
     - Add `enable_xwayland: bool` to `CliArgs` (default `false`).
     - Extract a testable `parse_args_from<I, S>(iter: I) -> Result<Option<CliArgs>, String>` helper used by `parse_args()`.
     - Accept `--xwayland` (setting `enable_xwayland = true`) and update `--help` usage text to include `[--xwayland]`.
     - In `run_headless` and `run_winit`: when `args.enable_xwayland` is `true`:
       - Under `#[cfg(feature = "xwayland")]`: call `state.spawn_xwayland(event_loop.handle())` and return any error cleanly.
       - Under `#[cfg(not(feature = "xwayland"))]`: return `Err("XWayland support is not compiled in (rebuild tycho-compositor with `--features xwayland`)".to_string())`.
     - Pass `enable_xwayland: args.enable_xwayland` in `DrmBackendConfig` when launching `Backend::Drm`.
  2. **DRM backend XWayland wiring (`components/tycho-compositor/src/drm_backend.rs`):**
     - Add `pub enable_xwayland: bool` to `DrmBackendConfig` (default `false` via `#[derive(Default)]`).
     - Add `XWayland(String)` variant to `DrmBackendError`.
     - In `run_drm_compositor`: when `config.enable_xwayland` is `true`, spawn XWayland on `bootstrap.event_loop.handle()` under `#[cfg(feature = "xwayland")]` (mapping errors to `DrmBackendError::XWayland`), or return `Err(DrmBackendError::XWayland("XWayland support is not compiled in (rebuild tycho-compositor with `--features xwayland`)".to_string()))` under `#[cfg(not(feature = "xwayland"))]`.
  3. **Software screencopy X11 surface extraction (`components/tycho-compositor/src/capture.rs`):**
     - In `collect_software_surfaces`: for each unlocked `window` in `state.space.elements()`, obtain the root `WlSurface` via `window.toplevel().map(|t| t.wl_surface().clone())` or, under `#[cfg(feature = "xwayland")]`, `window.x11_surface().and_then(|x| x.wl_surface())`, so mapped X11 windows composite identically to Wayland windows during software screencopy while remaining completely hidden when `state.is_session_locked()` is `true`.

Must still work:
  - Invoking `tycho-compositor` without `--xwayland` (including `--check-init`, `--backend headless`, `--backend winit`, and `--backend drm`) never spawns `Xwayland` and incurs zero X11 overhead.
  - All existing `main.rs`, `drm_backend.rs`, and `capture.rs` unit tests continue passing across `--no-default-features`, default, `--features xwayland`, and `--all-features`.

Drops: none

Tests:
  - `parse_args_accepts_xwayland_flag_and_defaults_false` in `components/tycho-compositor/src/main.rs`:
    - Call `parse_args_from(["--backend", "headless"])` -> assert `enable_xwayland == false`.
    - Call `parse_args_from(["--backend", "winit", "--xwayland", "--width", "1920", "--height", "1080"])` -> assert `enable_xwayland == true`, `width == 1920`, `height == 1080`.
    - Call `parse_args_from(["--help"])` -> assert `Ok(None)`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features xwayland -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --features xwayland && cargo test --workspace --all-features) && grep -qE 'enable_xwayland' components/tycho-compositor/src/drm_backend.rs && grep -qE -- '--xwayland' components/tycho-compositor/src/main.rs && grep -qE 'x11_surface' components/tycho-compositor/src/capture.rs && grep -qE 'fn parse_args_accepts_xwayland_flag_and_defaults_false' components/tycho-compositor/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2O: Clear Pointer Focus, Active Touch Contacts & Suppressed Input on Session Lock (`BUG-0042`, `FEAT-0024`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 2O: Clear seat pointer focus, active touch contacts, `suppressed_pointer_buttons`, `intercepted_keycodes`, and `InputRouter` chord state on `ext-session-lock-v1` lock/unlock so no pointer, touch, or stale suppressed input leaks across lock boundaries (`BUG-0042`, `FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/input.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/session.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/input.rs:49-160 (InputRouter held_edges, consumed_edge_keys, handle_key)
  - components/tycho-compositor/src/state.rs:340-373,960-1009,1155-1435 (clear_session_lock_interrupted_state, process_seat_key_input, pointer & touch handlers)
  - components/tycho-compositor/src/state.rs:2874-2905 (wl_shm test buffer creation pattern for hit-testable xdg_toplevel)
  - components/tycho-compositor/src/session.rs:44-103,192-623 (SessionLockHandler, TestClient)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/ipc.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/capture.rs`, `src/shell.rs`, `src/virtual_input.rs`, `src/xwayland_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'fn clear_session_lock_interrupted_state' components/tycho-compositor/src/state.rs && grep -qE 'impl SessionLockHandler for TychoCompositorState' components/tycho-compositor/src/session.rs

[MUTATION_SPEC]
Goal: Guarantee complete `ext-session-lock-v1` input isolation across pointer, touch, and keyboard chord/button tracking so locking the session immediately detaches pointer focus and active touch slots from unlocked desktop clients and prevents stuck suppressed keys/buttons from swallowing post-unlock input.

Contract & Behavior:
  1. **`InputRouter::clear_chords` (`components/tycho-compositor/src/input.rs`):**
     - Add `pub fn clear_chords(&mut self)` on `InputRouter` that clears both `self.held_edges` and `self.consumed_edge_keys` (leaving `modifiers`, `sticky_mod_active`, `pointer_position`, and `pressed_buttons` intact).
  2. **Session-lock input/focus teardown (`components/tycho-compositor/src/state.rs`, `session.rs`):**
     - Extend `TychoCompositorState::clear_session_lock_interrupted_state(&mut self)` so it performs all of the following atomically:
       1. Clears `self.floating_drag = None` and `self.on_demand_layer_focus = None`.
       2. Clears `self.suppressed_pointer_buttons.clear()` and `self.intercepted_keycodes.clear()`.
       3. Calls `self.input_router.clear_chords()`.
       4. Clears seat pointer focus via `pointer.motion(self, None, &MotionEvent { location, serial, time })` followed by `pointer.frame(self)` (using `self.input_router.pointer_position()` and `SERIAL_COUNTER.next_serial()`) so `wl_pointer.leave` is delivered immediately and `pointer.current_focus()` becomes `None`.
       5. Cancels all active seat touch contacts via `touch.cancel(self)` (delivering `wl_touch.cancel` and clearing active touch slots in Smithay's `TouchHandle`).
     - Invoke `self.clear_session_lock_interrupted_state()` in BOTH `SessionLockHandler::lock` and `SessionLockHandler::unlock` in `components/tycho-compositor/src/session.rs` so neither pre-lock desktop input nor in-flight lock-screen pointer/touch state can leak across lock transitions.

Must still work:
  - Existing `session_lock_lifecycle_focus_isolation_and_duplicate_rejection`, `idle_notify_fires_idled_and_resumes_on_unified_input`, `data_control_and_primary_selection_globals_and_offer_roundtrip`, and all `input.rs` / `state.rs` chord and floating-drag tests must remain passing unchanged.
  - Pointer motion over a `LockSurface` while locked still enters and delivers clicks/touch to the `LockSurface` via `surface_under`.

Drops: none

Tests:
  - `session_lock_clears_pointer_focus_touch_contacts_and_suppressed_input` in `components/tycho-compositor/src/session.rs`:
    - Connect an `app` client (binding `wl_compositor`, `wl_shm`, `xdg_wm_base`, and `wl_seat` with `wl_pointer` + `wl_touch`) and a `locker` client (`ext_session_lock_manager_v1`).
    - Map an `xdg_toplevel` on `app` with an attached `wl_shm` buffer so `surface_under` hits it at `(100.0, 100.0)`.
    - Move pointer onto `(100.0, 100.0)` (asserting `seat.get_pointer().current_focus().is_some()` and `wl_pointer.enter` received), press a touch contact at `(100.0, 100.0)` (`handle_touch_down` + `handle_touch_frame`, asserting `wl_touch.down` received), press `Meta + W` (populating `intercepted_keycodes` and `InputRouter` chord state), toggle floating and start a `Meta + BTN_LEFT` drag (populating `suppressed_pointer_buttons` and `floating_drag`).
    - Have `locker` request `ext_session_lock_manager_v1.lock()` and roundtrip -> assert `state.is_session_locked()`, `seat.get_pointer().current_focus().is_none()`, `app` received `wl_pointer.leave` and `wl_touch.cancel`.
    - While locked (without moving pointer), send `handle_pointer_button(BTN_LEFT, Pressed/Released, ...)` and `handle_touch_motion`/`handle_touch_up` + `handle_touch_frame` for slot 0 -> assert `app` receives zero additional `wl_pointer.button`, `wl_touch.motion`, or `wl_touch.up` events. Release `W` and `Meta` while locked.
    - Have `locker` call `unlock_and_destroy()` and roundtrip -> move pointer onto `app` and send a normal `BTN_LEFT` press + release (asserting `app` receives both press and release, proving `suppressed_pointer_buttons` did not swallow release), and send a normal unlocked `W` press + release via `process_seat_key_input` (asserting neither press nor release is intercepted, proving `intercepted_keycodes` and `InputRouter` chords were cleared).

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub fn clear_chords' components/tycho-compositor/src/input.rs && grep -qE 'suppressed_pointer_buttons\.clear' components/tycho-compositor/src/state.rs && grep -qE 'fn session_lock_clears_pointer_focus_touch_contacts_and_suppressed_input' components/tycho-compositor/src/session.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2P: Evict Dead `LockSurface` & Request Blackout Redraw on Locker Disconnect (`BUG-0043`, `FEAT-0024`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 2P: Add `TychoCompositorState::cleanup_dead_lock_surfaces()` to evict disconnected `LockSurface` entries while keeping the session locked and request an immediate solid-black blackout redraw across `headless`, `winit`, and `drm-kms` (`BUG-0043`, `FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/main.rs
  - components/tycho-compositor/src/drm_backend.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/state.rs:340-404 (session lock accessors and redraw flags)
  - components/tycho-compositor/src/main.rs:164-193,434-452 (run_headless and run_winit event loops)
  - components/tycho-compositor/src/drm_backend.rs:1420-1458 (run_drm_compositor event loop)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/session.rs`, `src/input.rs`, `src/ipc.rs`, `src/capture.rs`, `src/shell.rs`, `src/virtual_input.rs`, `src/xwayland_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'suppressed_pointer_buttons\.clear' components/tycho-compositor/src/state.rs && grep -qE 'fn session_lock_clears_pointer_focus_touch_contacts_and_suppressed_input' components/tycho-compositor/src/session.rs

[MUTATION_SPEC]
Goal: Ensure that if an active `ext-session-lock-v1` locker client crashes or disconnects without unlocking, the compositor remains locked, immediately evicts the dead `LockSurface`, clears seat focus, and triggers a blackout redraw on the next tick in `headless`, `winit`, and `drm-kms` so stale locker frames never remain frozen on screen.

Contract & Behavior:
  1. **`cleanup_dead_lock_surfaces` (`components/tycho-compositor/src/state.rs`):**
     - Add `pub fn cleanup_dead_lock_surfaces(&mut self) -> bool` on `TychoCompositorState`:
       - Retains only entries in `self.lock_surfaces` where `surface.alive()` is `true`.
       - When at least one dead `LockSurface` entry was removed:
         - Keeps `self.session_lock_status` unchanged (MUST remain locked per `ext-session-lock-v1` fail-closed semantics).
         - Calls `self.clear_session_lock_interrupted_state()` (clearing any pointer focus / active touch contacts on the dead lock surface), `self.refresh_keyboard_focus()` (clearing keyboard focus to `None`), and `self.request_redraw()`.
         - Returns `true`.
       - When no entry was removed, returns `false` without mutating `needs_redraw`.
  2. **Backend event-loop integration (`components/tycho-compositor/src/main.rs`, `drm_backend.rs`):**
     - In `run_headless` (`src/main.rs`): call `bootstrap.state.cleanup_dead_lock_surfaces();` each iteration after `popups.cleanup()` and BEFORE `let damaged = bootstrap.state.take_needs_redraw();` so software screencopy sees `damaged == true` and captures blackout immediately.
     - In `run_winit` (`src/main.rs`): call `state.cleanup_dead_lock_surfaces();` each iteration after `popups.cleanup()` and BEFORE `if state.take_needs_redraw() || state.has_immediate_screencopy()` so `winit` immediately schedules a blackout redraw.
     - In `run_drm_compositor` (`src/drm_backend.rs`): call `runtime.bootstrap.state.cleanup_dead_lock_surfaces();` each iteration after `poll_ipc()` and BEFORE `runtime.tracker.can_commit(runtime.bootstrap.state.needs_redraw())` so DRM immediately queues a blackout page-flip on that tick.

Must still work:
  - Normal lock/unlock flows, `run_winit` idle behavior (zero spurious redraws when `LockSurface` is alive and unchanged), and `drm-kms` VT-pause/VBlank gating must remain completely unaffected.

Drops: none

Tests:
  - `cleanup_dead_lock_surfaces_evicts_crashed_locker_and_requests_blackout_redraw` in `components/tycho-compositor/src/state.rs`:
    - Connect a locker client via `UnixStream::pair`, request `ext_session_lock_manager_v1.lock()`, confirm via `confirm_pending_session_lock()`, create a `LockSurface`, and verify `active_lock_surface().is_some()` and seat keyboard focus points to it.
    - Drain `take_needs_redraw()` and assert `cleanup_dead_lock_surfaces() == false` and `!state.needs_redraw()` while the locker is alive.
    - Drop/disconnect the locker client and dispatch server clients until the `LockSurface` resource is no longer alive.
    - Call `state.cleanup_dead_lock_surfaces()` -> assert it returns `true` (and a second call returns `false`), `state.is_session_locked()` remains `true`, `state.active_lock_surface()` is `None`, `state.needs_redraw()` is `true`, and both seat keyboard focus and pointer focus are `None`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features xwayland -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --features xwayland && cargo test --workspace --all-features) && grep -qE 'pub fn cleanup_dead_lock_surfaces' components/tycho-compositor/src/state.rs && grep -qE 'cleanup_dead_lock_surfaces\(\)' components/tycho-compositor/src/main.rs && grep -qE 'cleanup_dead_lock_surfaces\(\)' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn cleanup_dead_lock_surfaces_evicts_crashed_locker_and_requests_blackout_redraw' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2Q: Fix XWayland Mapping Deadlock, Override-Redirect Commit/Z-Order, Floating Configure Sync & Disconnect Cleanup (`BUG-0041`, `BUG-0044`, `BUG-0045`, `FEAT-0024`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 2Q: Fix the XWayland `map_window_request` ↔ `surface_associated` mapping deadlock (`BUG-0041`), invoke `Window::on_commit()` and preserve top z-order for override-redirect X11 windows (`BUG-0044`), sync floating X11 `configure_request` geometry into `WorkspaceSet` with `>= 1` clamping, and clean up all tracked X11 state on `XwmHandler::disconnected` (`BUG-0045`, `FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/layout_bridge.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/xwayland_bridge.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/layout_bridge.rs:672-730 (snap_floating_drag and WorkspaceSet floating geometry updates)
  - components/tycho-compositor/src/state.rs:419-427,617-695,809-842 (window_for_wl_surface, reapply_active_workspace_z_order, sync_active_workspace_space, refresh_keyboard_focus)
  - components/tycho-compositor/src/shell.rs:86-95 (CompositorHandler::commit calls window_for_wl_surface(&root) -> window.on_commit())
  - components/tycho-compositor/src/xwayland_bridge.rs:1-470 (XWaylandRuntime, XWaylandShellHandler, XwmHandler)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/shell.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/capture.rs`, `src/ipc.rs`, `src/session.rs`, `src/input.rs`, `src/virtual_input.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn cleanup_dead_lock_surfaces' components/tycho-compositor/src/state.rs && grep -qE 'pub fn spawn_xwayland' components/tycho-compositor/src/xwayland_bridge.rs

[MUTATION_SPEC]
Goal: Make rootless `XWayland` managed windows map reliably without deadlocking on `WL_SURFACE_SERIAL`, keep override-redirect popups/menus hit-testable and stacked above all managed windows, keep floating X11 `ConfigureRequest` geometry synchronized with `WorkspaceSet`, and purge all X11 state cleanly if `Xwayland` disconnects.

Contract & Behavior:
  1. **Floating rect setter (`components/tycho-compositor/src/layout_bridge.rs`):**
     - Add `pub fn set_floating_rect(&mut self, id: TileId, rect: PixelRect) -> Result<PixelRect, BridgeError>` on `WorkspaceSet`:
       - Returns `Err(BridgeError::WindowNotFound(id.0))` if `id` is unknown, and `Err(BridgeError::NotFloating(id.0))` if `id` is not currently `WindowMode::Floating(_)`.
       - Clamps `width = rect.width.max(1)` and `height = rect.height.max(1)` while preserving `(rect.x, rect.y)`.
       - Updates both `ws.floating` entry (`fw.rect = clamped`) and `self.windows[id].mode = WindowMode::Floating(clamped)`, returning `Ok(clamped)`.
  2. **Override-redirect commit lookup & top z-order (`components/tycho-compositor/src/state.rs`):**
     - In `TychoCompositorState::window_for_wl_surface(&self, surface: &WlSurface) -> Option<Window>`: after checking `tile_id_for_wl_surface` -> `tile_to_window`, under `#[cfg(feature = "xwayland")]` fall back to `self.xwayland_runtime.override_redirect_window_for_surface(surface)` so `CompositorHandler::commit` in `shell.rs` automatically invokes `Window::on_commit()` on override-redirect X11 windows and their subsurfaces.
     - Promote `reapply_active_workspace_z_order(&mut self)` to `pub(crate)` and, after raising `Tiled -> Floating -> Fullscreen` managed windows in `Space`, under `#[cfg(feature = "xwayland")]` raise every override-redirect window returned by `self.xwayland_runtime.override_redirect_windows_in_order()` via `self.space.raise_element(&window, false)` so override-redirect X11 menus/popups are never buried behind managed windows.
  3. **XWayland bridge fixes (`components/tycho-compositor/src/xwayland_bridge.rs`):**
     - Add unconditionally compiled `pub fn clamp_x11_dimension(value: u32) -> i32` clamping `value.clamp(1, i32::MAX as u32) as i32` and use it for every requested `w`/`h` in `XwmHandler::configure_request` (override-redirect, floating, and untracked branches).
     - Under `#[cfg(feature = "xwayland")]`:
       - Remove the deadlocking `pending_map_requests` map from `XWaylandRuntime`. Track deterministic override-redirect stacking order (`override_redirect_order: Vec<u32>`) alongside `override_redirect_windows: HashMap<u32, Window>`, and expose `pub(crate) fn override_redirect_window_for_surface(&self, surface: &WlSurface) -> Option<Window>` and `pub(crate) fn override_redirect_windows_in_order(&self) -> Vec<Window>`.
       - **Fix `BUG-0041` (`XwmHandler::map_window_request` & `XWaylandShellHandler::surface_associated`):**
         - In `map_window_request`: for any managed (non-override-redirect) `X11Surface`, immediately allocate a `TileId` (or reuse existing `x11_window_to_tile` entry), map into `WorkspaceSet` (using `class` or fallback `instance` as `app_id`, non-empty `title`), configure instant-snap geometry via `window.configure(rect)` and `window.set_fullscreen(is_fullscreen)`, and call **`window.set_mapped(true)`** immediately (WITHOUT waiting for `window.wl_surface()`). Wrap in `Window::new_x11_window(window)`, insert into `x11_window_to_tile` and `tile_to_window` (and `surface_to_tile` immediately if `window.wl_surface()` is already `Some`), apply rects to other moved tiles, and call `sync_active_workspace_space()`, `refresh_keyboard_focus()`, `broadcast_focus_changed()`, and `request_redraw()`.
         - In `surface_associated`:
           - If `surface.is_override_redirect()`: if an entry exists in `override_redirect_windows`, call `window.on_commit()`, and `request_redraw()`.
           - Otherwise (managed): look up `tile_id` in `x11_window_to_tile`, insert `(wl_surface.id(), tile_id)` into `surface_to_tile`, call `desktop_window.on_commit()` if found in `tile_to_window`, call `refresh_keyboard_focus()` (transferring seat keyboard & selection focus to the newly associated `wl_surface`), and `request_redraw()`.
       - **Fix `BUG-0044` (`mapped_override_redirect_window`, `configure_notify`, `unmap_x11_window`):**
         - In `mapped_override_redirect_window`: create `desktop_window = Window::new_x11_window(window)`, call `desktop_window.on_commit()`, map in `self.space`, insert into `override_redirect_windows`, update `override_redirect_order` (deduping and pushing to top), call `self.reapply_active_workspace_z_order()`, and `request_redraw()`.
         - In `configure_notify`: for tracked override-redirect windows, update location in `self.space`, call `desktop_window.on_commit()`, call `self.reapply_active_workspace_z_order()`, and `request_redraw()`.
         - In `unmap_x11_window`: remove `x11_id` from both `override_redirect_windows` and `override_redirect_order`.
       - **Fix `BUG-0045` (`configure_request` & `disconnected` / `XWaylandEvent::Error`):**
         - In `configure_request` for `Some(WindowMode::Floating(current_rect))`: clamp `w`/`h` via `clamp_x11_dimension`, commit the requested `PixelRect` into `WorkspaceSet` via `self.workspaces.set_floating_rect(tile_id, proposed)`, send `window.configure(...)` with the committed rect, and when on the active workspace update `self.space.map_element(...)`, call `self.reapply_active_workspace_z_order()`, and `self.request_redraw()`.
         - Add `pub(crate) fn cleanup_xwayland_state(&mut self)` and call it from BOTH `XwmHandler::disconnected` and `XWaylandEvent::Error`: clear `wm`, `display_number`, and `client`; drain and `space.unmap_elem` all `override_redirect_windows` + clear `override_redirect_order`; drain all `x11_window_to_tile` entries (purging matching `surface_to_tile` entries, clearing matching `floating_drag`, removing from `floating_z_order`, removing and `space.unmap_elem`ing from `tile_to_window`, and calling `workspaces.unmap_window(tile_id)`); then call `sync_active_workspace_space()`, `refresh_keyboard_focus()`, `broadcast_focus_changed()`, and `request_redraw()`.

Must still work:
  - All `--no-default-features`, default (`winit-backend`), `--features xwayland`, and `--all-features` builds must compile cleanly under `-D warnings` and pass all existing Wayland, DRM, capture, session-lock, and layout tests.
  - Regular non-XWayland clients must still NOT see `xwayland_shell_v1`.

Drops: none

Tests:
  - `set_floating_rect_clamps_dimensions_and_rejects_non_floating` in `components/tycho-compositor/src/layout_bridge.rs`:
    - Map a window, assert `set_floating_rect` returns `Err(BridgeError::NotFloating(_))` while tiled and `Err(BridgeError::WindowNotFound(_))` for an unknown ID.
    - Toggle the window to floating, call `set_floating_rect(id, PixelRect { x: 120, y: 140, width: 0, height: 0 })` -> assert it returns `Ok(PixelRect { x: 120, y: 140, width: 1, height: 1 })`, `window_rect(id)` reflects `(120, 140, 1, 1)`, and switching workspaces away and back preserves `(120, 140, 1, 1)`.
  - `clamp_x11_dimension_enforces_positive_i32_bounds` in `components/tycho-compositor/src/xwayland_bridge.rs`:
    - Assert `clamp_x11_dimension(0) == 1`, `clamp_x11_dimension(1) == 1`, `clamp_x11_dimension(640) == 640`, and `clamp_x11_dimension(u32::MAX) == i32::MAX`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features xwayland -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --features xwayland && cargo test --workspace --all-features) && grep -qE 'pub fn set_floating_rect' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'pub fn clamp_x11_dimension' components/tycho-compositor/src/xwayland_bridge.rs && grep -qE 'fn cleanup_xwayland_state' components/tycho-compositor/src/xwayland_bridge.rs && grep -qE 'override_redirect_windows_in_order' components/tycho-compositor/src/state.rs && grep -qE 'fn set_floating_rect_clamps_dimensions_and_rejects_non_floating' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'fn clamp_x11_dimension_enforces_positive_i32_bounds' components/tycho-compositor/src/xwayland_bridge.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 2R: End-to-End XWayland Window Mapping, Floating Configure, Override-Redirect & Disconnect Tests (`TASK-0072`, `FEAT-0024`)

* **Recommended Command:** `/goal`
* **Restaged:** 2

```text
[STEP_ID]
STEP 2R: Add an end-to-end rootless `XWayland` + `X11Wm` + `x11rb` lifecycle test in `xwayland_bridge.rs` proving managed X11 window mapping (`BUG-0041`), floating `configure_request` `WorkspaceSet` sync (`BUG-0045`), override-redirect `Window::on_commit()` + top z-order (`BUG-0044`), and `XwmHandler::disconnected` cleanup (`BUG-0045`, `TASK-0072`, `FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/xwayland_bridge.rs
READ_ONLY_REFS:
  - components/tycho-compositor/Cargo.toml:1-32 (dev-dependencies and xwayland feature)
  - components/tycho-compositor/src/state.rs:1772-1840 (init_headless_compositor and TEST_ENV_LOCK)
  - components/tycho-compositor/src/xwayland_bridge.rs:1-470 (spawn_xwayland, XWaylandShellHandler, XwmHandler, cleanup_xwayland_state)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not add `x11rb` to `[dependencies]` (strictly `[dev-dependencies]` using the already-locked `x11rb` `0.13` crate offline). Do not modify `src/state.rs`, `src/shell.rs`, `src/layout_bridge.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/capture.rs`, `src/ipc.rs`, `src/session.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn set_floating_rect' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'fn cleanup_xwayland_state' components/tycho-compositor/src/xwayland_bridge.rs

[MUTATION_SPEC]
Goal: Close the XWayland CI blind spot (`TASK-0072`) with a real end-to-end `XWayland` + `X11Wm` + `x11rb` integration test covering every managed, floating, override-redirect, and disconnect lifecycle invariant fixed in `STEP 2Q`.

Contract & Behavior:
  1. **Offline dev-dependency (`components/tycho-compositor/Cargo.toml`, `Cargo.lock`):**
     - Add `x11rb = { version = "0.13", default-features = false }` under `[dev-dependencies]` (resolving offline from the already-locked `x11rb 0.13.2` in `Cargo.lock` without modifying `[dependencies]` or `[features]`).
  2. **End-to-end XWayland lifecycle test (`components/tycho-compositor/src/xwayland_bridge.rs`):**
     - Add `#[cfg(feature = "xwayland")] #[test] fn xwayland_managed_floating_override_redirect_and_disconnect_lifecycle()`:
       - Acquires `crate::state::TEST_ENV_LOCK`, creates a unique temporary `XDG_RUNTIME_DIR` and IPC socket path (cleaned up before return), initializes a headless compositor via `init_headless_compositor(1920, 1080, ipc_sock)`, and spawns rootless `XWayland` via `bootstrap.state.spawn_xwayland(bootstrap.event_loop.handle())`.
       - Drives `event_loop.dispatch(...)` + `display_handle.flush_clients()` until `bootstrap.state.xwayland_display()` returns `Some(display_num)` (bounded timeout, failing loudly if `Xwayland` does not become ready).
       - Connects a real X11 client using `x11rb::rust_connection::RustConnection::connect(Some(&format!(":{display_num}")))`.
       - **Managed window map (`BUG-0041`):** Creates a normal managed X11 window (`override_redirect` unset, `background_pixel` set), maps it (`map_window` + `flush`), and drives the event loop until BOTH `x11_window_to_tile.contains_key(&managed_win)` AND the window's associated `wl_surface` is registered in `surface_to_tile`. Asserts the allocated `TileId` exists in `workspaces` and `space` and that `seat.get_keyboard().current_focus()` equals that X11 window's `wl_surface`.
       - **Floating `configure_request` (`BUG-0045`):** Toggles the managed X11 window to floating via `apply_action(CompositorAction::ToggleFloating)`, sends X11 `configure_window` requesting `(x=120, y=140, width=640, height=480)` + `flush`, and drives the loop until `workspaces.window_rect(tile_id) == Some(PixelRect { x: 120, y: 140, width: 640, height: 480 })`. Calls `sync_active_workspace_space()` and asserts `workspaces.window_rect(tile_id)` still equals `(120, 140, 640, 480)` (no snap-back).
       - **Override-redirect `on_commit` & z-order (`BUG-0044`):** Creates an override-redirect X11 window (`override_redirect = 1`, `background_pixel` set) at `(200, 200, 160, 120)`, maps + flushes, and drives the loop until tracked in `override_redirect_windows` with a committed `wl_surface` and non-empty `bbox()` (`bbox.size.w > 0 && bbox.size.h > 0`). Asserts `window_for_wl_surface(&or_wl_surface).is_some()`, invokes `reapply_active_workspace_z_order()`, and asserts that the override-redirect window sits strictly above (later in `space.elements()`) the managed X11 window and is hit first by `space.element_under((220.0, 220.0).into())`.
       - **Disconnect cleanup (`BUG-0045`):** Obtains the active `XwmId` (from `xwayland_runtime.wm.as_ref().unwrap().id()`), invokes `XwmHandler::disconnected(&mut bootstrap.state, xwm_id)`, and asserts `xwayland_display().is_none()`, `x11_window_to_tile.is_empty()`, `override_redirect_windows` is empty, `tile_to_window.is_empty()`, `surface_to_tile.is_empty()`, `workspaces.focused_window().is_none()`, and `space.elements().count() == 0`. Drops the X11 client cleanly and removes the temporary runtime dir.

Must still work:
  - `--no-default-features`, default (`winit-backend`), `--features xwayland`, and `--all-features` builds all compile with zero warnings under `-D warnings` and pass all existing tests (including `xwayland_shell_global_hidden_from_regular_clients_and_defaults_inactive`).

Drops: none

Tests:
  - `xwayland_managed_floating_override_redirect_and_disconnect_lifecycle` in `components/tycho-compositor/src/xwayland_bridge.rs`: exercises real `XWayland` + `X11Wm` + `x11rb` managed mapping, floating `configure_request` sync, override-redirect `Window::on_commit()` + top z-order + hit-testing, and `XwmHandler::disconnected` full state cleanup.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features xwayland -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --features xwayland && cargo test --workspace --all-features) && grep -qE '^x11rb =' components/tycho-compositor/Cargo.toml && grep -qE 'fn xwayland_managed_floating_override_redirect_and_disconnect_lifecycle' components/tycho-compositor/src/xwayland_bridge.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3A: Unset Active Pointer `ClickGrab` on `ext-session-lock-v1` Lock, Unlock & Dead-Locker Cleanup (`BUG-0048`, `FEAT-0024`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3A: Call `pointer.unset_grab` before clearing seat pointer focus in `TychoCompositorState::clear_session_lock_interrupted_state()` so active `ClickGrab`s cannot leak pointer events across `ext-session-lock-v1` lock/unlock boundaries (`BUG-0048`, `FEAT-0024`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/session.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/state.rs:444-525 (clear_session_lock_interrupted_state, cleanup_dead_lock_surfaces)
  - components/tycho-compositor/src/session.rs:44-66,1330-1460 (SessionLockHandler::lock/unlock, existing session-lock isolation test)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/ipc.rs`, `src/main.rs`, `src/drm_backend.rs`, `src/input.rs`, `src/shell.rs`, `src/capture.rs`, `src/virtual_input.rs`, `src/xwayland_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Guarantee that locking or unlocking an `ext-session-lock-v1` session (or evicting a dead `LockSurface`) while a normal unsuppressed pointer button is held immediately terminates any active Smithay pointer grab (including `ClickGrab`), delivers `wl_pointer.leave` to the prior surface, blocks pointer leaks to unlocked clients while locked, and allows pointer entry onto the `LockSurface`.

Contract & Behavior:
  1. **Unset active pointer grab (`components/tycho-compositor/src/state.rs`):**
     - In `TychoCompositorState::clear_session_lock_interrupted_state(&mut self)`: inside `if let Some(pointer) = self.seat.get_pointer()`, call `pointer.unset_grab(self, unset_serial, 0)` (with a fresh `SERIAL_COUNTER.next_serial()`) immediately BEFORE calling `pointer.motion(self, None, &MotionEvent { location, serial: motion_serial, time: 0 })` and `pointer.frame(self)`.
     - All three callers (`SessionLockHandler::lock`, `SessionLockHandler::unlock`, and `cleanup_dead_lock_surfaces`) continue routing through `clear_session_lock_interrupted_state()`.
  2. **Held unsuppressed `BTN_LEFT` protocol test (`components/tycho-compositor/src/session.rs`):**
     - Add `session_lock_unsets_active_click_grab_and_blocks_leaks` verifying both lock and unlock transitions while a normal (non-`Meta`, unsuppressed) `BTN_LEFT` press is held.

Must still work:
  - Existing `session_lock_clears_pointer_focus_touch_contacts_and_suppressed_input` (`Meta + BTN_LEFT` drag + chords + touch cancel), normal unlocked `ClickGrab` behavior, and `cleanup_dead_lock_surfaces_evicts_crashed_locker_and_requests_blackout_redraw` must all pass without weakening any assertions.

Drops: none

Tests:
  - `session_lock_unsets_active_click_grab_and_blocks_leaks` in `components/tycho-compositor/src/session.rs`:
    - Map an unlocked `xdg_toplevel` (`app`), move pointer onto `app`, send an unsuppressed `BTN_LEFT` press (`handle_pointer_button(BTN_LEFT, ButtonState::Pressed, ...)`), roundtrip, and assert `app` received `BTN_LEFT Pressed` and `seat.get_pointer().unwrap().is_grabbed()` is `true`.
    - Request `ext_session_lock_manager_v1.lock(...)` from `locker` -> assert `!pointer.is_grabbed()`, `pointer.current_focus().is_none()`, and `app.state.pointer_leave_count == 1`.
    - While locked, move pointer, release `BTN_LEFT`, and press/release `BTN_LEFT` again -> assert `app` receives zero additional `wl_pointer.button` events and zero new `wl_pointer.enter` events.
    - Confirm lock, attach a `LockSurface` from `locker`, move pointer over `LockSurface`, and assert `locker` receives `wl_pointer.enter` and pointer focus moves to `LockSurface`.
    - Send an unsuppressed `BTN_LEFT` press onto the `LockSurface` (confirming `pointer.is_grabbed()` is `true`), then call `lock.unlock_and_destroy()` -> assert `!pointer.is_grabbed()`, `pointer.current_focus().is_none()`, and `locker` receives `wl_pointer.leave`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features xwayland -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --features xwayland && cargo test --workspace --all-features) && grep -qE 'unset_grab' components/tycho-compositor/src/state.rs && grep -qE 'fn session_lock_unsets_active_click_grab_and_blocks_leaks' components/tycho-compositor/src/session.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3B: Expose Bound `wayland_display` in `CompositorStateSnapshot` for Race-Free Session Readiness (`FEAT-0020`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3B: Add backwards-compatible `wayland_display: Option<String>` to `CompositorStateSnapshot` (`IpcCommand::GetState`) and populate it across `headless`, `drm-kms`, and `winit` backends so `greeter` and `session-entry` discover `WAYLAND_DISPLAY` directly over `TYCHO_COMPOSITOR_SOCK` (`FEAT-0020`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/ipc.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/main.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/ipc.rs:95-195,470-500 (CompositorStateSnapshot, IpcServer, GetState handling)
  - components/tycho-compositor/src/state.rs:1950-2005 (init_headless_compositor, also used by drm_backend.rs:949)
  - components/tycho-compositor/src/main.rs:235-270 (run_winit ListeningSocketSource binding)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not bump `IPC_PROTOCOL_VERSION` (keep `1`, using `#[serde(default)]` for backwards compatibility). Do not modify `Cargo.toml`, `Cargo.lock`, `src/drm_backend.rs`, `src/session.rs`, `src/shell.rs`, `src/capture.rs`, `src/xwayland_bridge.rs`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'unset_grab' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Allow `session-entry` and `greeter` launchers to poll `TYCHO_COMPOSITOR_SOCK` with `IpcCommand::GetState` and read the exact bound `WAYLAND_DISPLAY` socket name without scraping stderr logs or guessing `wayland-*` filenames.

Contract & Behavior:
  1. **IPC snapshot field (`components/tycho-compositor/src/ipc.rs`):**
     - Add `#[serde(default)] pub wayland_display: Option<String>` to `CompositorStateSnapshot`.
     - Add `wayland_display: Option<String>` field to `IpcServer` (initialized to `None`), expose `pub fn set_wayland_display(&mut self, display: impl Into<String>)` and `pub fn wayland_display(&self) -> Option<&str>`, and populate `snapshot.wayland_display = self.wayland_display.clone()` in `IpcCommand::GetState`.
  2. **Compositor state wiring (`components/tycho-compositor/src/state.rs`, `src/main.rs`):**
     - Store `wayland_display: Option<String>` on `TychoCompositorState` (initialized to `None`), expose `pub fn set_wayland_display(&mut self, display: impl Into<String>)` (storing locally and forwarding to `self.ipc_server` when present) and `pub fn wayland_display(&self) -> Option<&str>`.
     - In `init_headless_compositor` (`src/state.rs`, which serves both `headless` and `drm-kms` backends), call `state.set_wayland_display(wayland_socket_name.clone())` immediately after binding `ListeningSocketSource::new_auto()`.
     - In `run_winit` (`src/main.rs`), call `state.set_wayland_display(wayland_socket_name.clone())` immediately after binding `ListeningSocketSource::new_auto()`.

Must still work:
  - Existing `IpcCommand::GetState` callers and serialized JSON snapshots without `wayland_display` must deserialize cleanly (`wayland_display == None`).
  - `check_init_headless` and all existing IPC, DRM, winit, session-lock, capture, and XWayland tests must pass unchanged.

Drops: none

Tests:
  - `ipc_get_state_reports_wayland_display_and_defaults_none` in `components/tycho-compositor/src/ipc.rs`:
    - Bind an `IpcServer`, send `IpcCommand::GetState` -> assert `wayland_display == None`.
    - Call `server.set_wayland_display("wayland-7")`, send `IpcCommand::GetState` -> assert `wayland_display.as_deref() == Some("wayland-7")`.
    - Deserialize a legacy JSON `CompositorStateSnapshot` object omitting `wayland_display` -> assert `Ok` with `wayland_display == None`.
  - `init_headless_compositor_populates_ipc_wayland_display` in `components/tycho-compositor/src/state.rs`:
    - Acquire `TEST_ENV_LOCK`, initialize a headless compositor via `init_headless_compositor` with a unique temp `XDG_RUNTIME_DIR` and socket path, send `IpcCommand::GetState` from a client thread while polling `bootstrap.state.poll_ipc()`, and assert the returned `CompositorStateSnapshot.wayland_display` equals `Some(bootstrap.wayland_socket_name.clone())` and `bootstrap.state.wayland_display() == Some(bootstrap.wayland_socket_name.as_str())`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && export CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp && cargo fmt --all -- --check && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features xwayland -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --no-default-features && cargo test --workspace && cargo test --workspace --features xwayland && cargo test --workspace --all-features) && grep -qE 'pub wayland_display: Option<String>' components/tycho-compositor/src/ipc.rs && grep -qE 'pub fn set_wayland_display' components/tycho-compositor/src/state.rs && grep -qE 'set_wayland_display' components/tycho-compositor/src/main.rs && grep -qE 'fn ipc_get_state_reports_wayland_display_and_defaults_none' components/tycho-compositor/src/ipc.rs && grep -qE 'fn init_headless_compositor_populates_ipc_wayland_display' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3C: Implement Decoupled `greeter` (`greetd` + `ReGreet` + PAM Keyring Handoff & Verifier) (`FEAT-0008`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3C: Add decoupled `greetd` + `ReGreet` (GTK 4, zero animations) configuration, PAM `keyring-secrets` unlock handoff, `tycho-greeter-session` launcher wrapper, and zero-Python `--self-test` verification script in `components/greeter/` (`FEAT-0008`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/greeter/config/greetd.toml (NEW)
  - components/greeter/config/regreet.toml (NEW)
  - components/greeter/pam/greetd (NEW)
  - components/greeter/bin/tycho-greeter-session (NEW)
  - components/greeter/bin/tycho-greeter-verify.sh (NEW)
READ_ONLY_REFS:
  - components/greeter/README.md:1-29 (greeter scope, out-of-scope boundaries, and interfaces)
  - .rocket/components/greeter.toml:1-35 (component metadata and FEAT-0008)
  - docs/DE_ARCHITECTURE.md:26,55,117 (D4 decoupled greetd + ReGreet, PAM handoff to session-entry and keyring-secrets)
  - components/tycho-compositor/src/main.rs:58-125 (CLI flags: --backend drm|winit|headless, --socket)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not introduce any Python (`python`/`python3`) invocations. Do not hardcode real usernames, hostnames, or personal home paths (use standard FHS `/usr/bin/...`, `/etc/greetd/...`, `/usr/share/wayland-sessions`, and system user `greeter`). Do not modify `.rocket/*`, `.tracker/*`, `components/greeter/README.md`, `components/greeter/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide complete, install-ready `greetd` + `ReGreet` pre-login session configuration and launcher plumbing for `amd64`/`arm64` `NovOS` and standalone Linux hosts, with zero login UI inside `tycho-compositor`, PAM keyring unlock handoff, and an automated `--self-test` harness.

Contract & Behavior:
  1. **Declarative `greetd` & `ReGreet` configs (`components/greeter/config/greetd.toml`, `config/regreet.toml`, `pam/greetd`):**
     - `config/greetd.toml`: configure `[terminal]` with `vt = 1` and `[default_session]` with `command = "/usr/bin/tycho-greeter-session"` and `user = "greeter"`.
     - `config/regreet.toml`: configure GTK 4 `ReGreet` with `[GTK]` disabling animations (`gtk_enable_animations = false`, `application_prefer_dark_theme = true`), `[env]` setting `GDK_BACKEND = "wayland"`, `[commands]` defining `reboot = ["systemctl", "reboot"]` and `poweroff = ["systemctl", "poweroff"]`, and session discovery pointing at `/usr/share/wayland-sessions`.
     - `pam/greetd`: PAM service file wiring standard `auth`, `account`, `password`, and `session` stacks including `pam_unix.so`, `pam_systemd.so`, and optional `-auth optional pam_gnome_keyring.so` + `-session optional pam_gnome_keyring.so auto_start` so login unlocks `keyring-secrets` seamlessly without failing if keyring is absent.
  2. **Pre-login greeter session launcher (`components/greeter/bin/tycho-greeter-session`, executable `chmod +x`):**
     - Strict `#!/usr/bin/env bash` (`set -euo pipefail`, zero Python).
     - Supports `--help`/`-h` and `--dry-run` (prints the resolved compositor command, socket path, and `regreet` command without executing them and exits `0`).
     - Configurable via env vars with sane FHS defaults: `TYCHO_GREETER_COMPOSITOR` (`tycho-compositor`), `TYCHO_GREETER_BACKEND` (`drm`), `TYCHO_GREETER_REGREET` (`regreet`), `TYCHO_GREETER_CONFIG` (`/etc/greetd/regreet.toml`), `TYCHO_GREETER_SESSION_CLI` (`tycho-session`), `TYCHO_GREETER_TIMEOUT_SECS` (`10`).
     - Requires a writable `XDG_RUNTIME_DIR` (creating a `0700` fallback under `${TMPDIR:-/tmp}` only if unset in dry-run/test contexts), allocates an isolated IPC socket `"$XDG_RUNTIME_DIR/tycho-greeter-compositor.sock"`, starts `"$TYCHO_GREETER_COMPOSITOR" --backend "$TYCHO_GREETER_BACKEND" --socket "$GREETER_SOCK"` in the background, and registers an `EXIT`/`INT`/`TERM` trap that gracefully terminates the compositor PID (bounded wait before `KILL`) and removes only the greeter IPC socket.
     - Discovers `WAYLAND_DISPLAY` without scraping compositor logs: if `$TYCHO_GREETER_SESSION_CLI` is executable, invokes `"$TYCHO_GREETER_SESSION_CLI" wait-ready --socket "$GREETER_SOCK" --timeout-ms "$((TYCHO_GREETER_TIMEOUT_SECS * 1000))"`; otherwise polls `$XDG_RUNTIME_DIR` for a newly created Wayland socket (`wayland-*`) bounded by `TYCHO_GREETER_TIMEOUT_SECS`, failing with a clear non-zero error if the compositor dies early or times out.
     - Exports `WAYLAND_DISPLAY` and `TYCHO_COMPOSITOR_SOCK="$GREETER_SOCK"` and executes `"$TYCHO_GREETER_REGREET" --config "$TYCHO_GREETER_CONFIG"`; when `regreet` exits, tears down the greeter compositor cleanly and propagates `regreet`'s exit code.
  3. **Self-test verifier (`components/greeter/bin/tycho-greeter-verify.sh`, executable `chmod +x`):**
     - Strict `#!/usr/bin/env bash` (`set -euo pipefail`, zero Python) supporting `--self-test`.
     - Validates presence and required keys in `config/greetd.toml`, `config/regreet.toml`, and `pam/greetd`, verifies `bash -n` on both scripts, runs `tycho-greeter-session --dry-run`, and executes an end-to-end mock test in a temporary directory with a fake compositor script (which binds a Unix socket at `$XDG_RUNTIME_DIR/wayland-9` and sleeps until `SIGTERM`) and a fake `regreet` script (which asserts `WAYLAND_DISPLAY=wayland-9` and `TYCHO_COMPOSITOR_SOCK` are exported, records its arguments, and exits `0`), proving startup, socket discovery, execution, and clean compositor shutdown with zero leaked processes.

Must still work:
  - `rktb --path . audit --strict` remains green with zero warnings; `components/tycho-compositor/` remains completely untouched.

Drops: none

Tests:
  - `greeter_verify_self_test`: run `components/greeter/bin/tycho-greeter-verify.sh --self-test` -> validates all config/PAM invariants, dry-run output, and mock compositor + mock regreet end-to-end lifecycle with clean teardown and exit code `0`.

[POST_GATE]
rktb --path . audit --strict && bash -n components/greeter/bin/tycho-greeter-session && bash -n components/greeter/bin/tycho-greeter-verify.sh && test -x components/greeter/bin/tycho-greeter-session && test -x components/greeter/bin/tycho-greeter-verify.sh && components/greeter/bin/tycho-greeter-verify.sh --self-test && grep -q 'pam_gnome_keyring.so' components/greeter/pam/greetd && grep -q 'tycho-greeter-session' components/greeter/config/greetd.toml && grep -q '/usr/share/wayland-sessions' components/greeter/config/regreet.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3D: Implement Standalone `session-entry` Rust Orchestrator & Startup Profile IPC Launcher (`FEAT-0020`, `FEAT-0021`, `TASK-0007`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3D: Create independent Rust crate `tycho-session` plus `tycho.desktop` and `tycho-session.target` in `components/session-entry/` implementing compositor launch, `TYCHO_COMPOSITOR_SOCK` readiness handshake, `systemd --user`/D-Bus env propagation, and TOML startup profile IPC orchestration (`FEAT-0020`, `FEAT-0021`, `TASK-0007`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/session-entry/Cargo.toml (NEW)
  - components/session-entry/Cargo.lock (NEW)
  - components/session-entry/src/lib.rs (NEW)
  - components/session-entry/src/ipc.rs (NEW)
  - components/session-entry/src/main.rs (NEW)
  - components/session-entry/wayland-sessions/tycho.desktop (NEW)
  - components/session-entry/systemd/tycho-session.target (NEW)
  - components/session-entry/README.md (NEW)
READ_ONLY_REFS:
  - components/tycho-compositor/src/ipc.rs:15-168,842-868 (v1 JSON wire format: IpcRequest, IpcCommand, CompositorStateSnapshot, IpcResponse, send_ipc_request)
  - components/tycho-tiler/src/grid.rs:245-250 (ZonePreset variants: Cockpit, TripleEqual, Dual16x9)
  - .rocket/components/session-entry.toml:1-49 (component scope and FEAT-0020/FEAT-0021/TASK-0007)
  - docs/DE_ARCHITECTURE.md:17,56 (non-workspace isolation and session-entry boundaries)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` workspace and NEVER add path dependencies to `../tycho-compositor` or `../tycho-tiler` (interact strictly over `TYCHO_COMPOSITOR_SOCK` JSON v1 IPC). Resolve `Cargo.lock` strictly offline (`CARGO_NET_OFFLINE=true`) using pre-cached crates (`serde`, `serde_json`, `toml`, `thiserror`). Do not modify `.rocket/*`, `.tracker/*`, `components/session-entry/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub wayland_display: Option<String>' components/tycho-compositor/src/ipc.rs

[MUTATION_SPEC]
Goal: Provide a standalone, fully tested Rust session orchestrator (`tycho-session`) and declarative Wayland/systemd session units that accept PAM handoff from `greetd`, start `tycho-compositor`, wait cleanly for `WAYLAND_DISPLAY` over `TYCHO_COMPOSITOR_SOCK`, propagate session env to `systemd --user` and D-Bus, start `tycho-session.target`, and execute declarative TOML startup profiles coordinated with compositor workspace/preset IPC.

Contract & Behavior:
  1. **Independent crate (`components/session-entry/Cargo.toml`, `Cargo.lock`):**
     - Package name `tycho-session`, `edition = "2021"`, `[[bin]]` `tycho-session` + `[lib]`.
     - Direct dependencies strictly from offline cache: `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`. Zero path deps.
  2. **Compositor JSON v1 IPC client (`components/session-entry/src/ipc.rs`):**
     - Define standalone wire-compatible types matching `tycho-compositor`: `IPC_PROTOCOL_VERSION = 1`, `MAX_IPC_LINE_BYTES = 65_536`, `IPC_SOCKET_ENV = "TYCHO_COMPOSITOR_SOCK"`, `ZonePreset` (`Cockpit`, `TripleEqual`, `Dual16x9`), `IpcCommand` (`Ping`, `GetState`, `SwitchWorkspace { index: u32 }`, `ApplyZonePreset { preset: ZonePreset }`, `ExitSession`), `IpcRequest`, `CompositorStateSnapshot` (with `#[serde(default)] pub wayland_display: Option<String>`), `IpcPayload`, `IpcResponse`, and `IpcClientError`.
     - `pub fn send_request(socket_path: &Path, command: IpcCommand) -> Result<IpcResponse, IpcClientError>`: sends newline-delimited JSON request with read/write timeouts and `MAX_IPC_LINE_BYTES` guard, returning parsed `IpcResponse`.
     - `pub fn wait_for_compositor_ready(socket_path: &Path, timeout: Duration, poll_interval: Duration) -> Result<String, IpcClientError>`: polls `IpcCommand::GetState` until `IpcResponse::Ok { payload: IpcPayload::State(snapshot), .. }` contains a non-empty `wayland_display`, returning `Err(IpcClientError::Timeout)` if the deadline expires.
  3. **Session orchestration & startup profiles (`components/session-entry/src/lib.rs`):**
     - `StartupEntry { pub cmd: String, #[serde(default)] pub args: Vec<String>, pub workspace: Option<u32>, pub zone_preset: Option<ZonePreset>, #[serde(default)] pub env: BTreeMap<String, String> }` and `StartupProfile { #[serde(default)] pub entries: Vec<StartupEntry> }`.
     - `pub fn parse_startup_profile(input: &str) -> Result<StartupProfile, SessionError>`: parses TOML, rejecting empty/whitespace-only `cmd` and `workspace == Some(0)` (workspaces are 1-based).
     - `SessionEnv`: constructs canonical session environment map (`WAYLAND_DISPLAY`, `TYCHO_COMPOSITOR_SOCK`, `XDG_CURRENT_DESKTOP = "Tycho"`, `XDG_SESSION_TYPE = "wayland"`, `XDG_SESSION_DESKTOP = "tycho"`, plus inherited `SSH_AUTH_SOCK` if non-empty).
     - Injectable traits `ProcessRunner` (`run_status(&mut self, program, args, env)` and `spawn_detached(&mut self, program, args, env)`) and `IpcTransport` (`send(&mut self, command: IpcCommand) -> Result<IpcResponse, SessionError>`).
     - `pub fn propagate_session_env<R: ProcessRunner>(runner: &mut R, env: &SessionEnv) -> Result<(), SessionError>`: invokes `systemctl --user import-environment <KEY...>` followed by `dbus-update-activation-environment --systemd <KEY=VAL...>` in deterministic sorted-key order.
     - `pub fn start_session_target<R: ProcessRunner>(runner: &mut R, env: &SessionEnv) -> Result<(), SessionError>` and `pub fn stop_session_target<R: ProcessRunner>(runner: &mut R, env: &SessionEnv) -> Result<(), SessionError>`: run `systemctl --user start tycho-session.target` / `systemctl --user stop tycho-session.target`.
     - `pub fn execute_startup_profile<R: ProcessRunner, T: IpcTransport>(runner: &mut R, ipc: &mut T, env: &SessionEnv, profile: &StartupProfile) -> Result<(), SessionError>`: for each entry in declaration order, sends `IpcCommand::SwitchWorkspace { index }` if `workspace` is `Some`, sends `IpcCommand::ApplyZonePreset { preset }` if `zone_preset` is `Some` (failing if IPC returns `IpcResponse::Error`), then calls `runner.spawn_detached(&entry.cmd, &entry.args, &merged_env)`.
  4. **CLI & declarative session units (`src/main.rs`, `wayland-sessions/tycho.desktop`, `systemd/tycho-session.target`, `README.md`):**
     - `tycho-session` CLI subcommands:
       - `start [--backend <drm|winit|headless>] [--socket <PATH>] [--profile <PATH>] [--compositor <BIN>] [--xwayland] [--no-systemd] [--dry-run] [--timeout-ms <u64>]`: launches compositor, awaits `wait_for_compositor_ready`, propagates env + starts `tycho-session.target` (unless `--no-systemd`), applies startup profile if provided or `$XDG_CONFIG_HOME/tycho/startup.toml` exists, waits for compositor exit, and stops `tycho-session.target` on exit.
       - `wait-ready --socket <PATH> [--timeout-ms <u64>]`: prints discovered `WAYLAND_DISPLAY` to stdout and exits `0`.
       - `apply-profile --socket <PATH> --profile <PATH> [--dry-run]`: applies a TOML startup profile over an existing `TYCHO_COMPOSITOR_SOCK`.
       - `exit --socket <PATH>`: sends `IpcCommand::ExitSession`.
       - `--help` / `-h`.
     - `wayland-sessions/tycho.desktop`: `[Desktop Entry]` with `Name=Tycho`, `Comment=Project-Tycho Wayland Desktop Environment`, `Exec=tycho-session start --backend drm`, `Type=Application`, `DesktopNames=Tycho`.
     - `systemd/tycho-session.target`: `[Unit]` declaring `Description=Project-Tycho Wayland Session`, `BindsTo=graphical-session.target`, `Wants=graphical-session-pre.target tycho-audio.target`, `After=graphical-session-pre.target`.
     - `README.md`: concise usage, IPC readiness contract, systemd target, and startup profile TOML reference.

Must still work:
  - `rktb --path . audit --strict` exits `0`; `components/tycho-compositor/` and `components/tycho-tiler/` remain untouched and independent.

Drops: none

Tests:
  - `wait_for_compositor_ready_reads_wayland_display_over_unix_socket` in `components/session-entry/src/ipc.rs`:
    - Bind a mock Unix socket listener in a temp dir that responds to `GetState` first with `wayland_display: None` and on the second request with `wayland_display: Some("wayland-4")`; call `wait_for_compositor_ready` -> assert `Ok("wayland-4")` and assert timeout error when socket never appears.
  - `startup_profile_dispatches_workspace_preset_and_spawns_in_order` in `components/session-entry/src/lib.rs`:
    - Parse a multi-entry TOML profile containing workspace `1` + `Cockpit` preset and workspace `2` + custom env vars; verify empty `cmd` and `workspace = 0` are rejected; run `propagate_session_env`, `start_session_target`, and `execute_startup_profile` with mock `ProcessRunner` and `IpcTransport` -> assert exact invocation order of `systemctl --user import-environment`, `dbus-update-activation-environment --systemd`, `SwitchWorkspace`, `ApplyZonePreset`, and `spawn_detached` with `XDG_CURRENT_DESKTOP=Tycho` and merged entry env.

[POST_GATE]
rktb --path . audit --strict && (cd components/session-entry && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && test -f components/session-entry/wayland-sessions/tycho.desktop && test -f components/session-entry/systemd/tycho-session.target && grep -qE '^DesktopNames=Tycho$' components/session-entry/wayland-sessions/tycho.desktop && grep -qE 'pub fn wait_for_compositor_ready' components/session-entry/src/ipc.rs && grep -qE 'pub fn parse_startup_profile' components/session-entry/src/lib.rs && grep -qE 'fn wait_for_compositor_ready_reads_wayland_display_over_unix_socket' components/session-entry/src/ipc.rs && grep -qE 'fn startup_profile_dispatches_workspace_preset_and_spawns_in_order' components/session-entry/src/lib.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3E: Implement `audio-media` (`PipeWire`/`WirePlumber` User Target, Config & `tycho-audio-ctl` JSON Contract) (`FEAT-0001`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3E: Add PipeWire/WirePlumber systemd user target and WirePlumber drop-in config plus standalone Rust crate `tycho-audio-ctl` in `components/audio-media/` exposing the versioned JSON volume/mute/sink control contract over `wpctl` (`FEAT-0001`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/audio-media/Cargo.toml (NEW)
  - components/audio-media/Cargo.lock (NEW)
  - components/audio-media/src/lib.rs (NEW)
  - components/audio-media/src/main.rs (NEW)
  - components/audio-media/systemd/tycho-audio.target (NEW)
  - components/audio-media/config/wireplumber-tycho.conf (NEW)
READ_ONLY_REFS:
  - components/audio-media/README.md:1-29 (PipeWire/WirePlumber scope, out-of-scope boundaries, wpctl contract)
  - .rocket/components/audio-media.toml:1-34 (component metadata and FEAT-0001)
  - docs/DE_ARCHITECTURE.md:17,58,118 (non-workspace isolation and audio-media dependencies)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` workspace and NEVER add path dependencies to other components. Resolve `Cargo.lock` strictly offline (`CARGO_NET_OFFLINE=true`) using pre-cached crates (`serde`, `serde_json`, `thiserror`). Do not modify `.rocket/*`, `.tracker/*`, `components/audio-media/README.md`, `components/audio-media/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Wire PipeWire + WirePlumber user services into `tycho-session.target` and provide a deterministic, typed Rust CLI/library (`tycho-audio-ctl`) emitting a versioned JSON volume/mute/node status contract consumed by `power-session`, `osd`, `bar`, and `tycho-control`.

Contract & Behavior:
  1. **Systemd user target & WirePlumber config (`components/audio-media/systemd/tycho-audio.target`, `config/wireplumber-tycho.conf`):**
     - `systemd/tycho-audio.target`: `[Unit]` declaring `Description=Project-Tycho PipeWire & WirePlumber Audio Session`, `PartOf=tycho-session.target`, `After=tycho-session.target`, `Wants=pipewire.service pipewire-pulse.service wireplumber.service`, and `[Install] WantedBy=tycho-session.target`.
     - `config/wireplumber-tycho.conf`: valid WirePlumber 0.5 SPA-JSON drop-in documenting default sink/source restoration (`wireplumber.settings`), low-latency audio quantum profile defaults, PulseAudio/ALSA compat readiness, and PipeWire screencast stream support without hardcoding hardware-specific ALSA device names or personal paths.
  2. **Standalone `tycho-audio-ctl` crate (`components/audio-media/Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`):**
     - Package name `tycho-audio-ctl`, `edition = "2021"`, direct deps `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `thiserror = "2"` (offline-resolved, zero path deps).
     - `pub const AUDIO_CONTRACT_VERSION: u32 = 1;`
     - `pub const MAX_VOLUME_LIMIT_PCT: u16 = 150;`
     - `AudioTarget` enum (`Sink` -> `"@DEFAULT_AUDIO_SINK@"`, `Source` -> `"@DEFAULT_AUDIO_SOURCE@"`), serialized lowercase (`"sink"` / `"source"`).
     - `AudioStatus` struct (`version: u32`, `target: AudioTarget`, `volume_pct: u16`, `muted: bool`, `node_name: Option<String>`, `node_description: Option<String>`).
     - `pub fn parse_wpctl_volume(output: &str) -> Result<(u16, bool), AudioError>`: parses standard `wpctl get-volume` output (`"Volume: 0.75"` -> `(75, false)`, `"Volume: 0.00 [MUTED]"` -> `(0, true)`, `"Volume: 1.25"` -> `(125, false)`), rounding `scalar * 100.0` cleanly and rejecting missing `"Volume:"` prefix, negative, NaN/infinite, or unparseable values.
     - `pub fn parse_wpctl_inspect(output: &str) -> (Option<String>, Option<String>)`: extracts trimmed `node.name` and `node.description` string values from `wpctl inspect` output (stripping surrounding quotes).
     - Injectable `WpctlRunner` trait (`run(&mut self, args: &[&str]) -> Result<String, AudioError>`) + `AudioController<R>`:
       - `status(&mut self, target: AudioTarget) -> Result<AudioStatus, AudioError>` (queries `get-volume` and best-effort `inspect` for node metadata)
       - `adjust_volume(&mut self, target: AudioTarget, delta_pct: i16, max_pct: u16) -> Result<AudioStatus, AudioError>`: clamps `max_pct` to `1..=MAX_VOLUME_LIMIT_PCT`; for `delta_pct > 0` runs `wpctl set-volume -l <limit> <ID> <abs>%+`, for `delta_pct < 0` runs `wpctl set-volume <ID> <abs>%-` (no-op mutation when `delta_pct == 0`), then returns fresh `status(target)`.
       - `set_volume(&mut self, target: AudioTarget, pct: u16, max_pct: u16) -> Result<AudioStatus, AudioError>`: clamps `pct` to `0..=max_pct.clamp(1, MAX_VOLUME_LIMIT_PCT)`, runs `wpctl set-volume`, returns fresh `status(target)`.
       - `toggle_mute(&mut self, target: AudioTarget)` and `set_mute(&mut self, target: AudioTarget, muted: bool)`: run `wpctl set-mute <ID> toggle|1|0`, return fresh `status(target)`.
     - `src/main.rs`: CLI `tycho-audio-ctl` supporting `status`, `up <PCT>`, `down <PCT>`, `set <PCT>`, `toggle-mute`, `mute`, `unmute`, with optional `--source` and `--max <PCT>` flags and `--help`/`-h`; prints single-line JSON `AudioStatus` to stdout on success and structured error to stderr with non-zero exit code on failure.

Must still work:
  - `rktb --path . audit --strict` exits `0`; zero live PipeWire daemon required for unit tests.

Drops: none

Tests:
  - `parse_wpctl_volume_handles_muted_overboost_and_invalid_input` in `components/audio-media/src/lib.rs`:
    - Assert `"Volume: 0.75\n"` -> `(75, false)`, `"Volume: 0.00 [MUTED]\n"` -> `(0, true)`, `"Volume: 1.25 [MUTED]"` -> `(125, true)`, and `"Volume: -0.1"`, `"Volume: NaN"`, and `"unexpected"` return `Err(AudioError::ParseVolume(_))`.
  - `audio_controller_adjust_and_toggle_mute_emit_json_status` in `components/audio-media/src/lib.rs`:
    - Drive `AudioController` with a mock `WpctlRunner` across `up 5` (with `max = 150`), `down 10`, `toggle_mute` on `AudioTarget::Sink`, and `toggle_mute` on `AudioTarget::Source`; assert exact `wpctl` argument sequences (`-l 1.50`, `@DEFAULT_AUDIO_SINK@`, `@DEFAULT_AUDIO_SOURCE@`), extracted `node_name`/`node_description`, and valid JSON serialization with `version == 1`.

[POST_GATE]
rktb --path . audit --strict && (cd components/audio-media && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && test -f components/audio-media/systemd/tycho-audio.target && test -f components/audio-media/config/wireplumber-tycho.conf && grep -q 'wireplumber.service' components/audio-media/systemd/tycho-audio.target && grep -qE 'pub fn parse_wpctl_volume' components/audio-media/src/lib.rs && grep -qE 'pub struct AudioStatus' components/audio-media/src/lib.rs && grep -qE 'fn parse_wpctl_volume_handles_muted_overboost_and_invalid_input' components/audio-media/src/lib.rs && grep -qE 'fn audio_controller_adjust_and_toggle_mute_emit_json_status' components/audio-media/src/lib.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3F: Implement `power-session` Core Rust Engine (`ExitSession` IPC, `systemd-logind`, Toggle Socket & Hardware Keys) (`FEAT-0017`, `FEAT-0016`, `TASK-0017`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3F: Create standalone Rust crate `tycho-power-session` in `components/power-session/` implementing `TYCHO_COMPOSITOR_SOCK` `ExitSession` IPC, `systemd-logind` power actions, hardened `0o600` toggle socket, and hardware volume/brightness/media/lid key dispatching emitting versioned `OsdEvent` JSON (`FEAT-0017`, advances `FEAT-0016`, `TASK-0017`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/power-session/Cargo.toml (NEW)
  - components/power-session/Cargo.lock (NEW)
  - components/power-session/src/lib.rs (NEW)
  - components/power-session/src/actions.rs (NEW)
  - components/power-session/src/main.rs (NEW)
  - components/power-session/README.md (NEW)
READ_ONLY_REFS:
  - components/tycho-compositor/src/ipc.rs:15-168,842-868 (TYCHO_COMPOSITOR_SOCK v1 JSON protocol and ExitSession command)
  - components/audio-media/src/lib.rs:1-80 (AudioStatus JSON contract consumed by volume/mic-mute keys)
  - .rocket/components/power-session.toml:1-52 (FEAT-0016, FEAT-0017, TASK-0017)
  - docs/DE_ARCHITECTURE.md:17,28,57,130 (D6 sway-power-menu adaptation, zero hardcoded paths/swaymsg, osd trigger)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT add `gtk`/`gtk4`/`gtk4-layer-shell`/`swayipc` dependencies in this step (GTK 4 layer-shell popup UI lands in Phase 3B after `[USER] 3G` provisions host GTK 4 dev headers & crates). NEVER create a root `Cargo.toml` workspace and NEVER add path dependencies to other components. NEVER hardcode `/home/...`, `swaymsg`, or `COSMIC` labels. Resolve `Cargo.lock` strictly offline (`CARGO_NET_OFFLINE=true`) using pre-cached crates (`serde`, `serde_json`, `toml`, `thiserror`). Do not modify `.rocket/*`, `.tracker/*`, `components/power-session/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub struct AudioStatus' components/audio-media/src/lib.rs

[MUTATION_SPEC]
Goal: Deliver the complete backend power/session action engine, hardened single-instance toggle socket, and hardware volume/brightness/media/lid key dispatcher for `power-session` with zero Sway/COSMIC/hardcoded-path coupling, emitting typed `OsdEvent` JSON for Phase 4 `osd` and leaving a clean action descriptor boundary for the Phase 3B GTK 4 popup menu.

Contract & Behavior:
  1. **Independent crate (`components/power-session/Cargo.toml`, `Cargo.lock`):**
     - Package name `tycho-power-session`, `edition = "2021"`, direct deps `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"` (offline-resolved, zero path deps).
  2. **Config, hardened toggle socket & `OsdEvent` contract (`components/power-session/src/lib.rs`):**
     - `pub const OSD_EVENT_VERSION: u32 = 1;`
     - `OsdEvent` versioned JSON envelope (`#[serde(tag = "kind", rename_all = "snake_case")]` payload inside `OsdEnvelope { version: u32, event: OsdEvent }`, or tagged `OsdEvent` with explicit version helper): variants `Volume { volume_pct: u16, muted: bool }`, `MicMute { muted: bool }`, `Brightness { brightness_pct: u16 }`, `Media { action: String }`, `CapsLock { active: bool }`.
     - `PowerSessionConfig` (TOML-deserializable with `#[serde(default)]` and `Default`):
       - `lock_command: Vec<String>` (default `["swaylock", "-f"]`),
       - `full_power_menu_command: Option<Vec<String>>` (default `None`),
       - `audio_ctl_command: String` (default `"tycho-audio-ctl"`),
       - `brightness_ctl_command: String` (default `"brightnessctl"`),
       - `player_ctl_command: String` (default `"playerctl"`),
       - `volume_step_pct: u16` (default `5`), `volume_max_pct: u16` (default `150`),
       - `brightness_step_pct: u16` (default `5`),
       - `lid_close_action: PowerAction` (default `PowerAction::Suspend`).
     - `ToggleGuard` + `pub fn acquire_or_toggle<F>(socket_path: &Path, on_toggle: F) -> Result<Option<ToggleGuard>, PowerError>`:
       - If `socket_path` exists and `UnixStream::connect` succeeds, writes `"toggle\n"` and returns `Ok(None)`.
       - If `socket_path` exists and `connect` returns `ConnectionRefused`, checks `fs::symlink_metadata(socket_path)` and ONLY unlinks if `file_type().is_socket()` (returning `Err(PowerError::NotASocket(_))` for regular files, directories, or symlinks — never unlinking non-sockets).
       - Binds `UnixListener`, sets permissions `0o600`, spawns listener thread invoking `on_toggle()` on incoming connection, and unlinks only the owned socket in `Drop`.
  3. **Power actions, compositor `ExitSession` IPC & hardware key dispatcher (`components/power-session/src/actions.rs`):**
     - `PowerAction` (`Lock`, `Suspend`, `Logout`, `Reboot`, `Shutdown`, `FullPowerMenu`) and `PowerActionDescriptor { id, label, icon_name, danger }` (with canonical labels `"Lock Screen"`, `"Suspend"`, `"Log Out"`, `"Reboot"`, `"Shut Down"`, `"Full Power Screen"` — zero `"COSMIC"` or `"Sway"` references).
     - `HardwareKey` (`VolumeUp`, `VolumeDown`, `VolumeMute`, `MicMute`, `BrightnessUp`, `BrightnessDown`, `MediaPlayPause`, `MediaNext`, `MediaPrev`, `LidClose`).
     - `pub fn send_exit_session(socket_path: &Path) -> Result<(), PowerError>`: connects to `TYCHO_COMPOSITOR_SOCK`, sends `{"version":1,"command":"ExitSession"}\n`, reads bounded response line (`<= 65_536` bytes), and succeeds only on `IpcResponse::Ok`, returning structured error on `IpcResponse::Error` or I/O failure.
     - Injectable `ActionRunner` trait (`run_output(&mut self, program, args) -> Result<String, PowerError>`, `spawn_detached(&mut self, program, args) -> Result<(), PowerError>`, `exit_compositor(&mut self, socket_path: &Path) -> Result<(), PowerError>`) + `PowerDispatcher<R>`:
       - `execute_action(&mut self, action: PowerAction, compositor_socket: Option<&Path>) -> Result<(), PowerError>`:
         - `Lock` -> spawns `config.lock_command` (error if empty);
         - `Suspend` / `Reboot` / `Shutdown` -> runs `systemctl suspend` / `systemctl reboot` / `systemctl poweroff`;
         - `Logout` -> requires `compositor_socket` (error `MissingCompositorSocket` if `None`) and calls `runner.exit_compositor(path)`;
         - `FullPowerMenu` -> spawns `config.full_power_menu_command` or returns `Err(PowerError::SlotUnconfigured("full_power_menu"))` if `None`.
       - `handle_key(&mut self, key: HardwareKey, compositor_socket: Option<&Path>) -> Result<Option<OsdEvent>, PowerError>`:
         - `VolumeUp`/`VolumeDown`/`VolumeMute`/`MicMute` -> invokes `config.audio_ctl_command` (`up`/`down`/`toggle-mute`, `--max`, `--source` for mic), parses the `AudioStatus` JSON (`volume_pct`, `muted`), and returns `Some(OsdEvent::Volume { .. })` or `Some(OsdEvent::MicMute { .. })`;
         - `BrightnessUp`/`BrightnessDown` -> runs `config.brightness_ctl_command` (`set <step>%+` / `set <step>%-`) + queries percentage (`-m` machine-readable CSV `device,class,cur,pct%,max`), returning `Some(OsdEvent::Brightness { brightness_pct })`;
         - `MediaPlayPause`/`MediaNext`/`MediaPrev` -> runs `config.player_ctl_command` (`play-pause`/`next`/`previous`), returning `Some(OsdEvent::Media { action })`;
         - `LidClose` -> dispatches `self.execute_action(self.config.lid_close_action, compositor_socket)` and returns `Ok(None)`.
  4. **CLI & README (`components/power-session/src/main.rs`, `README.md`):**
     - `tycho-power-session` CLI supporting `--action <lock|suspend|logout|reboot|shutdown|full-power-menu>`, `--key <volume-up|volume-down|volume-mute|mic-mute|brightness-up|brightness-down|media-play-pause|media-next|media-prev|lid-close>`, `--socket <PATH>` (defaulting to `$TYCHO_COMPOSITOR_SOCK`), `--config <PATH>`, `--list-actions`, `--dry-run`, and `--help`/`-h`. Prints versioned OSD JSON line to stdout when `--key` yields an `OsdEvent`.
     - `README.md`: documents CLI, config schema, `OsdEvent` contract, and notes Phase 3B GTK 4 `gtk4-layer-shell` popup UI integration following `[USER] 3G`.

Must still work:
  - `rktb --path . audit --strict` exits `0`; `components/tycho-compositor/` and `components/audio-media/` remain untouched.

Drops: none

Tests:
  - `toggle_socket_signals_running_instance_and_rejects_regular_files` in `components/power-session/src/lib.rs`:
    - Acquire a toggle socket in a temp dir -> assert permissions are `0o600`, call `acquire_or_toggle` a second time -> assert it returns `Ok(None)` and triggers the first instance's callback; drop guard and assert socket is removed.
    - Create a regular file at a target path and call `acquire_or_toggle` -> assert `Err(PowerError::NotASocket(_))` and the regular file still exists untouched.
  - `logout_sends_exit_session_over_compositor_ipc_socket` in `components/power-session/src/actions.rs`:
    - Bind a mock Unix socket listener in a temp dir, call `send_exit_session(&sock)` -> assert the server received `{"version":1,"command":"ExitSession"}` and `send_exit_session` returns `Ok(())` on `IpcResponse::Ok` and `Err(_)` on `IpcResponse::Error`.
    - Also verify `PowerDispatcher::execute_action(PowerAction::Logout, None)` returns `Err(PowerError::MissingCompositorSocket)` and `PowerAction::FullPowerMenu` with `None` returns `Err(PowerError::SlotUnconfigured(_))`.
  - `hardware_volume_and_brightness_keys_emit_osd_events` in `components/power-session/src/actions.rs`:
    - Drive `PowerDispatcher` with a mock `ActionRunner` returning valid `AudioStatus` JSON (`volume_pct: 65, muted: false`) and `brightnessctl -m` CSV (`intel_backlight,backlight,400,40%,1000`) across `VolumeUp`, `MicMute`, `BrightnessDown`, `MediaPlayPause`, and `LidClose` -> assert expected `OsdEvent` variants and `systemctl suspend` invocation on `LidClose`.

[POST_GATE]
rktb --path . audit --strict && (cd components/power-session && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn acquire_or_toggle' components/power-session/src/lib.rs && grep -qE 'pub enum OsdEvent' components/power-session/src/lib.rs && grep -qE 'pub fn send_exit_session' components/power-session/src/actions.rs && grep -qE 'fn logout_sends_exit_session_over_compositor_ipc_socket' components/power-session/src/actions.rs && grep -qE 'fn toggle_socket_signals_running_instance_and_rejects_regular_files' components/power-session/src/lib.rs && grep -qE 'fn hardware_volume_and_brightness_keys_emit_osd_events' components/power-session/src/actions.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 3H: Fix `greeter` Socket/Dry-Run Safety (`BUG-0053`) & `audio-media` WirePlumber 0.5 Screencast Rules (`BUG-0054`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3H: Guard `tycho-greeter-session` against deleting pre-existing files, symlinks, or live sockets on `--dry-run`, error exits, and startup (`BUG-0053`, closes `FEAT-0008`), and replace the ignored PipeWire `node.rules` block in `wireplumber-tycho.conf` with valid WirePlumber 0.5 rules plus a PipeWire `client.conf.d` drop-in (`BUG-0054`, closes `FEAT-0001`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/greeter/bin/tycho-greeter-session
  - components/greeter/bin/tycho-greeter-verify.sh
  - components/audio-media/config/wireplumber-tycho.conf
  - components/audio-media/config/pipewire-client-tycho.conf (NEW)
READ_ONLY_REFS:
  - components/greeter/bin/tycho-greeter-session:59-200 (cleanup trap, --dry-run, pre-launch socket unlink, readiness loop)
  - components/greeter/bin/tycho-greeter-verify.sh:82-180 (existing dry-run and mock compositor self-test)
  - components/audio-media/config/wireplumber-tycho.conf:1-65 (existing WirePlumber 0.5 settings, monitor.alsa.rules, invalid node.rules)
  - components/audio-media/README.md:1-60 (audio-media scope and install conventions)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) in any script. Do not modify `components/greeter/config/*`, `components/greeter/pam/*`, `components/audio-media/src/*`, `components/audio-media/Cargo.*`, `.rocket/*`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Ensure `tycho-greeter-session` never deletes pre-existing files, symlinks, or active sockets on `--dry-run`, pre-launch, or failed startup, while ensuring WirePlumber 0.5 and PipeWire screencast/video nodes actually honor `node.pause-on-idle = false` via valid configuration sections.

Contract & Behavior:
  1. **`components/greeter/bin/tycho-greeter-session` (`BUG-0053`):**
     - Track ownership explicitly with `OWNED_GREETER_SOCK=0`.
     - In `--dry-run` mode: never touch, create, or delete `$GREETER_SOCK` (keep `OWNED_GREETER_SOCK=0`; only remove `$CREATED_RUNTIME_DIR` if `--dry-run` itself created a temp dir because `XDG_RUNTIME_DIR` was unset).
     - Before launching `$TYCHO_GREETER_COMPOSITOR`:
       - If `$GREETER_SOCK` already exists as a symlink (`-L "$GREETER_SOCK"`) or non-socket path (`-e "$GREETER_SOCK" && ! -S "$GREETER_SOCK"`), print a clear diagnostic to stderr and exit non-zero without unlinking `$GREETER_SOCK`.
       - Remove the unconditional pre-launch `if [[ -S "$GREETER_SOCK" ]]; then rm -f -- "$GREETER_SOCK"; fi` so a live compositor already listening on `$GREETER_SOCK` is never unlinked before `$TYCHO_GREETER_COMPOSITOR` (`IpcServer::bind`) can reject it with `SocketInUse`.
     - Set `OWNED_GREETER_SOCK=1` ONLY after `$TYCHO_GREETER_COMPOSITOR` has passed readiness discovery (`wait-ready` or Wayland socket fallback) AND `kill -0 "$COMPOSITOR_PID"` succeeds (confirming this invocation owns the active compositor).
     - In `cleanup()`: unlink `$GREETER_SOCK` ONLY when `[[ "$OWNED_GREETER_SOCK" -eq 1 && -n "$GREETER_SOCK" && -S "$GREETER_SOCK" && ! -L "$GREETER_SOCK" ]]`.
  2. **`components/greeter/bin/tycho-greeter-verify.sh` (`BUG-0053`):**
     - Keep all existing config, PAM, `bash -n`, dry-run, and mock lifecycle checks passing.
     - Add regression tests inside `--self-test` proving:
       - `--dry-run` with `XDG_RUNTIME_DIR` set and a pre-existing regular file at `$XDG_RUNTIME_DIR/tycho-greeter-compositor.sock` exits `0` and leaves the pre-existing file intact with identical contents.
       - Live launch with a pre-existing regular file AND with a pre-existing symlink at `$GREETER_SOCK` exits non-zero and leaves both untouched.
       - Live launch with a pre-existing listening Unix socket at `$GREETER_SOCK` and a mock compositor that exits non-zero (`SocketInUse`) exits non-zero and leaves the pre-existing Unix socket intact on disk.
       - Live mock compositor that binds a real Unix socket at `$GREETER_SOCK` (as well as `wayland-9`) has its owned `$GREETER_SOCK` cleanly removed on normal teardown after `fake-regreet` exits `0`.
  3. **`components/audio-media/config/wireplumber-tycho.conf` & `components/audio-media/config/pipewire-client-tycho.conf` (NEW) (`BUG-0054`):**
     - In `components/audio-media/config/wireplumber-tycho.conf`:
       - Preserve `wireplumber.settings` and `monitor.alsa.rules` unchanged.
       - Remove the ignored `node.rules = [ ... ]` section completely.
       - Add valid WirePlumber 0.5 sections:
         - `monitor.v4l2.rules = [ ... ]` matching `media.class = "Video/Source"` setting `node.pause-on-idle = false` and `session.suspend-timeout-seconds = 0`.
         - `monitor.libcamera.rules = [ ... ]` matching `media.class = "Video/Source"` setting `node.pause-on-idle = false` and `session.suspend-timeout-seconds = 0`.
         - `stream.rules = [ ... ]` matching `media.class = "Stream/Input/Video"` and `media.class = "Stream/Output/Video"` setting `state.restore-props = false` and `state.restore-target = false` so WirePlumber's `state-stream.lua` does not persist stale targets onto transient screencast streams.
     - Create `components/audio-media/config/pipewire-client-tycho.conf` (install target `/etc/pipewire/client.conf.d/50-tycho.conf` or `~/.config/pipewire/client.conf.d/50-tycho.conf`) defining PipeWire's native `stream.rules = [ ... ]` matching `media.class = "Video/Source"` and `media.class = "Stream/Input/Video"` with `actions = { update-props = { node.pause-on-idle = false } }` so `xdg-desktop-portal-wlr` and screencast clients keep capture streams active.

Must still work:
  - `components/greeter/bin/tycho-greeter-verify.sh --self-test` exits `0` with all existing config, PAM, `bash -n`, dry-run, and mock lifecycle assertions intact.
  - `wireplumber-tycho.conf` retains all existing `wireplumber.settings` and `monitor.alsa.rules` low-latency audio defaults.
  - `rktb --path . audit --strict` exits `0`.

Drops: none

Tests:
  - `greeter_self_test_socket_safety`: run `components/greeter/bin/tycho-greeter-verify.sh --self-test` -> exits `0`, verifying `--dry-run` preserves pre-existing `$GREETER_SOCK`, non-socket/symlink/live-socket rejection preserves pre-existing paths, and owned socket is cleaned up on teardown.
  - `wireplumber_and_pipewire_rule_sections`: verify `wireplumber-tycho.conf` has no `node.rules =` section and defines `monitor.v4l2.rules`, `monitor.libcamera.rules`, and `stream.rules`, and `pipewire-client-tycho.conf` defines `stream.rules` with `node.pause-on-idle = false`.

[POST_GATE]
rktb --path . audit --strict && components/greeter/bin/tycho-greeter-verify.sh --self-test && ! grep -qE '^[[:space:]]*node\.rules[[:space:]]*=' components/audio-media/config/wireplumber-tycho.conf && grep -qE '^[[:space:]]*monitor\.v4l2\.rules[[:space:]]*=' components/audio-media/config/wireplumber-tycho.conf && grep -qE '^[[:space:]]*monitor\.libcamera\.rules[[:space:]]*=' components/audio-media/config/wireplumber-tycho.conf && grep -qE '^[[:space:]]*stream\.rules[[:space:]]*=' components/audio-media/config/wireplumber-tycho.conf && grep -qE '^[[:space:]]*stream\.rules[[:space:]]*=' components/audio-media/config/pipewire-client-tycho.conf && grep -qE 'node\.pause-on-idle[[:space:]]*=[[:space:]]*false' components/audio-media/config/pipewire-client-tycho.conf

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3I: Poll `child.try_wait()` During `tycho-session start` Readiness Discovery (`BUG-0055`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3I: Add `wait_for_compositor_ready_while` in `components/session-entry/src/ipc.rs` and wire `child.try_wait()` into `run_start` (`components/session-entry/src/main.rs`) so crashed or `SocketInUse`-rejected compositors fail fast instead of stalling or attaching to the wrong compositor (`BUG-0055`, closes `FEAT-0020`, `TASK-0007`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/session-entry/src/ipc.rs
  - components/session-entry/src/main.rs
READ_ONLY_REFS:
  - components/session-entry/src/ipc.rs:91-193 (IpcClientError, wait_for_compositor_ready)
  - components/session-entry/src/main.rs:310-418 (run_start compositor launch, wait_for_compositor_ready, error teardown)
  - components/session-entry/Cargo.toml:1-20 (existing crate dependencies; zero new crates needed)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT add new Cargo dependencies or modify `Cargo.toml`/`Cargo.lock`. NEVER create a root `Cargo.toml` workspace. Do not modify `.rocket/*`, `.tracker/*`, `components/session-entry/src/lib.rs`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Ensure `tycho-session start` detects immediate compositor exit (crash or `SocketInUse`) during readiness polling and immediately after a readiness reply so startup fails fast with the compositor's exit status and never attaches a session to a different pre-existing compositor.

Contract & Behavior:
  1. **Liveness-aware readiness polling (`components/session-entry/src/ipc.rs`):**
     - Add variant `CompositorExited(String)` to `IpcClientError` with a clear `#[error("compositor exited before becoming ready: {0}")]` message.
     - Add `pub fn wait_for_compositor_ready_while<F>(socket_path: &Path, timeout: Duration, poll_interval: Duration, mut check_alive: F) -> Result<String, IpcClientError> where F: FnMut() -> Result<(), String>`:
       - Before each IPC poll attempt, invoke `check_alive()`; if it returns `Err(reason)`, return `Err(IpcClientError::CompositorExited(reason))` immediately.
       - When `send_request_with_timeout` returns `IpcPayload::State(snapshot)` with a non-empty trimmed `wayland_display`, invoke `check_alive()` one final time BEFORE returning `Ok(display)`. If that post-ready check returns `Err(reason)`, return `Err(IpcClientError::CompositorExited(reason))` (preventing attachment to another compositor that already held `socket_path` while our child died with `SocketInUse`).
       - Otherwise preserve identical deadline, `io_timeout`, and `poll_interval` semantics, returning `Err(IpcClientError::Timeout)` when `timeout` elapses while `check_alive()` stays `Ok(())`.
     - Implement existing `pub fn wait_for_compositor_ready(socket_path: &Path, timeout: Duration, poll_interval: Duration) -> Result<String, IpcClientError>` by delegating to `wait_for_compositor_ready_while(socket_path, timeout, poll_interval, || Ok(()))` so all existing callers remain source- and behavior-compatible.
  2. **Session startup wiring (`components/session-entry/src/main.rs`):**
     - In `run_start`, replace `wait_for_compositor_ready(...)` with `wait_for_compositor_ready_while(&opts.socket, Duration::from_millis(opts.timeout_ms), READY_POLL_INTERVAL, || { ... })` where the closure invokes `child.try_wait()`:
       - `Ok(None)` -> `Ok(())` (compositor still running)
       - `Ok(Some(status))` -> `Err(format!("exited with status {status}"))`
       - `Err(err)` -> `Err(format!("failed to inspect compositor status: {err}"))`
     - On `Err(IpcClientError::CompositorExited(reason))`, return `Err` reporting the compositor exit reason directly (without calling `child.kill()` on an already-reaped process or claiming a readiness timeout). On any other readiness error (`Timeout`, etc.), retain `child.kill()` + `child.wait()` cleanup.

Must still work:
  - `wait_for_compositor_ready` and `tycho-session wait-ready --socket <PATH>` behave identically for external callers (`greeter` and existing `ipc.rs` unit test).
  - `tycho-session start --dry-run`, `apply-profile`, and `exit` retain exact behavior.
  - `CARGO_NET_OFFLINE=true` `cargo fmt`, `clippy --all-targets -- -D warnings`, and `cargo test --workspace` pass in `components/session-entry`.

Drops: none

Tests:
  - `wait_for_compositor_ready_while_aborts_immediately_when_process_exits` in `components/session-entry/src/ipc.rs`:
    - Call `wait_for_compositor_ready_while` against a missing socket with `timeout = Duration::from_secs(10)` and `check_alive` returning `Err("exited with status 1")` -> assert `Err(IpcClientError::CompositorExited(msg))` containing `"exited with status 1"` completes in under `1s`.
  - `wait_for_compositor_ready_while_rejects_preexisting_socket_when_child_died` in `components/session-entry/src/ipc.rs`:
    - Bind a mock Unix socket responding with `wayland_display = Some("wayland-9")` and pass `check_alive` returning `Ok(())` on the first call and `Err("exited with status 2")` on the post-ready call -> assert `Err(IpcClientError::CompositorExited(_))` is returned instead of `Ok("wayland-9")`.
  - `run_start_fails_fast_when_compositor_exits_immediately` in `components/session-entry/src/main.rs`:
    - Invoke `run_start` with `compositor = "false"` (no-systemd, `timeout_ms = 10_000`, temp socket path) -> assert `Err(msg)` mentions the exited compositor status and completes in under `1s`.

[POST_GATE]
rktb --path . audit --strict && (cd components/session-entry && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn wait_for_compositor_ready_while' components/session-entry/src/ipc.rs && grep -qE 'CompositorExited' components/session-entry/src/ipc.rs && grep -qE 'fn wait_for_compositor_ready_while_aborts_immediately_when_process_exits' components/session-entry/src/ipc.rs && grep -qE 'fn wait_for_compositor_ready_while_rejects_preexisting_socket_when_child_died' components/session-entry/src/ipc.rs && grep -qE 'fn run_start_fails_fast_when_compositor_exits_immediately' components/session-entry/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3J: Integrate `portals-polkit` (`xdg-desktop-portal` + `gtk` + `wlr` Screencast & Polkit Agent)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3J: Implement `portals-polkit` configuration (`tycho-portals.conf`, `xdg-desktop-portal-wlr.conf`), Polkit authentication agent launcher & systemd user service, README, and `--self-test` verifier (`FEAT-0015`, `TASK-0014`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/portals-polkit/README.md (NEW)
  - components/portals-polkit/config/tycho-portals.conf (NEW)
  - components/portals-polkit/config/xdg-desktop-portal-wlr.conf (NEW)
  - components/portals-polkit/systemd/tycho-polkit-agent.service (NEW)
  - components/portals-polkit/bin/tycho-polkit-agent (NEW)
  - components/portals-polkit/bin/tycho-portals-verify.sh (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:59,101,119,161 (portals-polkit role, screencopy/wlr portal contract, GTK 4 portal)
  - .rocket/components/portals-polkit.toml:1-40 (component metadata and FEAT-0015/TASK-0014)
  - components/session-entry/systemd/tycho-session.target:1-5 (session target binding convention)
  - components/greeter/bin/tycho-greeter-verify.sh:1-85 (POSIX/Bash self-test style reference)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) in any script. Do NOT hardcode `/home/...`, `sway`, or `COSMIC` paths/names. Do not modify `.rocket/*`, `.tracker/*`, `components/portals-polkit/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver the declarative XDG Desktop Portal configuration (`XDG_CURRENT_DESKTOP=Tycho` -> `gtk` + `wlr` screencast/screenshot) and systemd-supervised Polkit authentication agent launcher for Project-Tycho, verified offline by `--self-test`.

Contract & Behavior:
  1. **XDG Desktop Portal configuration (`components/portals-polkit/config/tycho-portals.conf`):**
     - Install target documented in header comments: `/usr/share/xdg-desktop-portal/tycho-portals.conf` (or `~/.config/xdg-desktop-portal/tycho-portals.conf`, automatically matched when `XDG_CURRENT_DESKTOP=Tycho`).
     - `[preferred]` section containing:
       - `default=gtk`
       - `org.freedesktop.impl.portal.ScreenCast=wlr`
       - `org.freedesktop.impl.portal.Screenshot=wlr`
       - `org.freedesktop.impl.portal.Settings=gtk`
  2. **Screencast backend config (`components/portals-polkit/config/xdg-desktop-portal-wlr.conf`):**
     - Install target documented in header comments: `/etc/xdg/xdg-desktop-portal-wlr/config` (or `~/.config/xdg-desktop-portal-wlr/config`).
     - `[screencast]` section configuring `tycho-compositor`'s `zwlr_screencopy_manager_v1` + PipeWire path: `max_fps=60`, `chooser_type=simple`, `chooser_cmd=slurp -f %o -or`.
  3. **Polkit agent systemd user service (`components/portals-polkit/systemd/tycho-polkit-agent.service`):**
     - `[Unit]` with `Description=Project-Tycho Polkit Authentication Agent`, `PartOf=tycho-session.target`, `After=tycho-session.target`.
     - `[Service]` with `Type=simple`, `ExecStart=/usr/bin/tycho-polkit-agent`, `Restart=on-failure`, `RestartSec=2`.
     - `[Install]` with `WantedBy=tycho-session.target`.
  4. **Polkit agent launcher (`components/portals-polkit/bin/tycho-polkit-agent`, executable `chmod +x`):**
     - Supports `--dry-run`, `--help`/`-h`, and rejects unknown flags with exit code `2`.
     - Resolves the Polkit authentication agent binary in deterministic order:
       1. If `TYCHO_POLKIT_AGENT` is set and non-empty: verify it is an executable path (or resolvable via `command -v`); if not executable/found, print a clear error to stderr and exit `1` (do NOT fall through silently).
       2. Otherwise search ordered standard agent paths/binaries across Debian/Ubuntu/Arch/Fedora (`polkit-gnome-authentication-agent-1`, `lxqt-policykit-agent`, `polkit-mate-authentication-agent-1`, `polkit-kde-authentication-agent-1` under `/usr/libexec`, `/usr/lib/policykit-1-gnome`, `/usr/lib/x86_64-linux-gnu/polkit-mate`, `/usr/lib/aarch64-linux-gnu/polkit-mate`, `/usr/lib/polkit-gnome`, and `PATH`). If none is found, exit `1` with actionable stderr.
     - In `--dry-run` mode: prints `agent_cmd=<resolved_path>` to stdout and exits `0` without executing or creating files.
     - In live mode: replaces the shell process via `exec "$RESOLVED_AGENT"` so `systemd --user` tracks the real agent PID directly.
  5. **Self-test verifier (`components/portals-polkit/bin/tycho-portals-verify.sh`, executable `chmod +x`) & `components/portals-polkit/README.md`:**
     - `--self-test` (plus `-h`/`--help`) validates all config/unit patterns, `bash -n` on both scripts, `--dry-run` with a mock executable `TYCHO_POLKIT_AGENT`, non-zero failure when `TYCHO_POLKIT_AGENT` points to a nonexistent path, unknown-flag exit `2`, and end-to-end live `exec` invocation of a temporary mock agent recording its invocation marker. Zero Python invocations.
     - `README.md` documents portal routing, `xdg-desktop-portal-wlr` screencast flow, Polkit agent slot override, install paths, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - No other component directories are modified.

Drops: none

Tests:
  - `portals_polkit_self_test`: run `components/portals-polkit/bin/tycho-portals-verify.sh --self-test` -> exits `0`, validating `tycho-portals.conf`, `xdg-desktop-portal-wlr.conf`, `tycho-polkit-agent.service`, `tycho-polkit-agent --dry-run`, missing-agent failure, and mock `exec` launch.

[POST_GATE]
rktb --path . audit --strict && components/portals-polkit/bin/tycho-portals-verify.sh --self-test && grep -qE '^org\.freedesktop\.impl\.portal\.ScreenCast=wlr$' components/portals-polkit/config/tycho-portals.conf && grep -qE '^PartOf=tycho-session\.target$' components/portals-polkit/systemd/tycho-polkit-agent.service

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3K: Integrate `lock-idle` (`ext-session-lock-v1` Locker & `ext-idle-notify-v1` Idle/DPMS Daemon)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3K: Implement `lock-idle` declarative config, `flock`-guarded `tycho-lock` wrapper, `tycho-idle-daemon` (`ext-idle-notify-v1` + `logind` `before-sleep`/`lock` hooks), systemd user service, README, and `--self-test` verifier (`FEAT-0012`, `TASK-0012`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/lock-idle/README.md (NEW)
  - components/lock-idle/config/lock-idle.conf (NEW)
  - components/lock-idle/systemd/tycho-idle.service (NEW)
  - components/lock-idle/bin/tycho-lock (NEW)
  - components/lock-idle/bin/tycho-idle-daemon (NEW)
  - components/lock-idle/bin/tycho-lock-idle-verify.sh (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:60,102,120 (lock-idle role, ext-session-lock-v1, ext-idle-notify-v1, logind)
  - .rocket/components/lock-idle.toml:1-38 (component metadata and FEAT-0012/TASK-0012)
  - components/session-entry/systemd/tycho-session.target:1-5 (session target binding convention)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) in any script. Do NOT hardcode `/home/...`, `swaymsg`, or `COSMIC` commands. Do not modify `.rocket/*`, `.tracker/*`, `components/lock-idle/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide slot-configurable, race-free screen locking (`ext-session-lock-v1`) and idle/DPMS/before-sleep session management (`ext-idle-notify-v1` + `systemd-logind`) bound cleanly to `tycho-session.target`, verified offline by `--self-test`.

Contract & Behavior:
  1. **Declarative configuration (`components/lock-idle/config/lock-idle.conf`):**
     - Install target documented in header comments: `/etc/tycho/lock-idle.conf` (overridable by `$XDG_CONFIG_HOME/tycho/lock-idle.conf`, falling back to `~/.config/tycho/lock-idle.conf`, with explicit process env vars taking highest precedence).
     - Defines defaults:
       - `TYCHO_LOCK_BIN="swaylock"`
       - `TYCHO_LOCK_ARGS="-f"`
       - `TYCHO_IDLE_BIN="swayidle"`
       - `TYCHO_LOCK_TIMEOUT_SECS="300"`
       - `TYCHO_DPMS_TIMEOUT_SECS="420"`
       - `TYCHO_SUSPEND_TIMEOUT_SECS="900"`
       - `TYCHO_DPMS_OFF_CMD=""`
       - `TYCHO_DPMS_ON_CMD=""`
     - Scripts must parse `KEY=VALUE` lines safely (never `source` untrusted arbitrary shell execution, or parse strictly `^[A-Z0-9_]+=` assignments with optional quotes) and allow `TYCHO_LOCK_IDLE_CONFIG` to override the config file path for deterministic testing.
  2. **Screen locker wrapper (`components/lock-idle/bin/tycho-lock`, executable `chmod +x`):**
     - Supports `--dry-run`, `--help`/`-h`, and rejects unknown args with exit `2`.
     - In `--dry-run` mode: prints `lock_cmd=<bin> <args...>` without executing or creating/deleting any files in `$XDG_RUNTIME_DIR`.
     - In live mode: prevents concurrent duplicate locker invocations using non-blocking `flock -n` on `${XDG_RUNTIME_DIR:-/tmp}/tycho-lock.lock` (if lock is already held by an active `tycho-lock`, exits `0` immediately without spawning a second locker). Executes `"$TYCHO_LOCK_BIN"` with configured `TYCHO_LOCK_ARGS` (word-split safely without `eval`).
  3. **Idle/DPMS daemon wrapper (`components/lock-idle/bin/tycho-idle-daemon`, executable `chmod +x`):**
     - Supports `--dry-run`, `--help`/`-h`, and rejects unknown args with exit `2`.
     - Validates `TYCHO_LOCK_TIMEOUT_SECS`, `TYCHO_DPMS_TIMEOUT_SECS`, and `TYCHO_SUSPEND_TIMEOUT_SECS` are non-negative integers (`^[0-9]+$`), exiting `2` on invalid values.
     - Resolves `TYCHO_LOCK_CMD` (default `/usr/bin/tycho-lock`, overridable via `TYCHO_LOCK_CMD`) and constructs the `swayidle -w` argv:
       - `lock "$TYCHO_LOCK_CMD"`
       - `before-sleep "$TYCHO_LOCK_CMD"`
       - If `TYCHO_LOCK_TIMEOUT_SECS > 0`: `timeout "$TYCHO_LOCK_TIMEOUT_SECS" "$TYCHO_LOCK_CMD"`
       - If `TYCHO_DPMS_TIMEOUT_SECS > 0` AND `TYCHO_DPMS_OFF_CMD` is non-empty: `timeout "$TYCHO_DPMS_TIMEOUT_SECS" "$TYCHO_DPMS_OFF_CMD"` (plus `resume "$TYCHO_DPMS_ON_CMD"` when `TYCHO_DPMS_ON_CMD` is non-empty)
       - If `TYCHO_SUSPEND_TIMEOUT_SECS > 0`: `timeout "$TYCHO_SUSPEND_TIMEOUT_SECS" "systemctl suspend"`
     - In `--dry-run` mode: prints resolved `idle_cmd=...` and exits `0` without executing or touching runtime files.
     - In live mode: launches via `exec "$TYCHO_IDLE_BIN" -w "${IDLE_ARGS[@]}"`.
  4. **Systemd user service (`components/lock-idle/systemd/tycho-idle.service`):**
     - `[Unit]` with `Description=Project-Tycho Idle & Session Lock Daemon`, `PartOf=tycho-session.target`, `After=tycho-session.target`.
     - `[Service]` with `Type=simple`, `ExecStart=/usr/bin/tycho-idle-daemon`, `Restart=on-failure`, `RestartSec=2`.
     - `[Install]` with `WantedBy=tycho-session.target`.
  5. **Self-test verifier (`components/lock-idle/bin/tycho-lock-idle-verify.sh`, executable `chmod +x`) & `components/lock-idle/README.md`:**
     - `--self-test` validates `lock-idle.conf`, `tycho-idle.service`, `bash -n` on all scripts, `tycho-lock --dry-run` (verifying zero files created/deleted in a temp `XDG_RUNTIME_DIR`), `tycho-idle-daemon --dry-run` (verifying `before-sleep`, `lock`, `timeout 300`, `timeout 900`, optional DPMS hook emission, and exit `2` on invalid non-numeric timeout), concurrent `flock` deduplication with a mock sleeping locker (second invocation exits `0` without running mock locker twice), and mock `tycho-idle-daemon` live `exec` argv capture. Zero Python invocations.
     - `README.md` documents `ext-session-lock-v1`, `ext-idle-notify-v1`, `logind` `PrepareForSleep`/`Lock` wiring, slot overrides, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - No other component directories are modified.

Drops: none

Tests:
  - `lock_idle_self_test`: run `components/lock-idle/bin/tycho-lock-idle-verify.sh --self-test` -> exits `0`, verifying config/service invariants, `--dry-run` non-destructiveness, invalid timeout rejection, `flock` duplicate-lock prevention, and mock `swayidle -w` argv generation.

[POST_GATE]
rktb --path . audit --strict && components/lock-idle/bin/tycho-lock-idle-verify.sh --self-test && grep -qE '^PartOf=tycho-session\.target$' components/lock-idle/systemd/tycho-idle.service && grep -qE '^TYCHO_LOCK_TIMEOUT_SECS=' components/lock-idle/config/lock-idle.conf

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3L: Integrate `keyring-secrets` (`org.freedesktop.secrets` & `SSH_AUTH_SOCK` PAM/Session Unlock)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3L: Implement `keyring-secrets` declarative config, PAM handoff snippet, `tycho-keyring-init` (`gnome-keyring`/`oo7` + `SSH_AUTH_SOCK` systemd/D-Bus propagation), systemd user service, README, and `--self-test` verifier (`FEAT-0010`, `TASK-0015`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/keyring-secrets/README.md (NEW)
  - components/keyring-secrets/config/keyring.conf (NEW)
  - components/keyring-secrets/pam/tycho-keyring-handoff.conf (NEW)
  - components/keyring-secrets/systemd/tycho-keyring.service (NEW)
  - components/keyring-secrets/bin/tycho-keyring-init (NEW)
  - components/keyring-secrets/bin/tycho-keyring-verify.sh (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:61,119 (keyring-secrets role: org.freedesktop.secrets via gnome-keyring or oo7, SSH_AUTH_SOCK, PAM/greetd)
  - .rocket/components/keyring-secrets.toml:1-39 (component metadata and FEAT-0010/TASK-0015)
  - components/greeter/pam/greetd:1-16 (existing PAM pam_gnome_keyring.so handoff lines)
  - components/session-entry/src/lib.rs:85-116,228-245 (SessionEnv SSH_AUTH_SOCK & systemd/D-Bus env propagation)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) in any script. Do NOT hardcode real credentials, tokens, or `/home/...` paths. Do not modify `.rocket/*`, `.tracker/*`, `components/greeter/*`, `components/keyring-secrets/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Wire the session-side `org.freedesktop.secrets` (`gnome-keyring` default or `oo7` slot) and `SSH_AUTH_SOCK` unlock/propagation lifecycle matching `greeter`'s PAM handoff, bound cleanly to `tycho-session.target` and verified offline by `--self-test`.

Contract & Behavior:
  1. **Declarative configuration (`components/keyring-secrets/config/keyring.conf`):**
     - Install target documented in header comments: `/etc/tycho/keyring.conf` (overridable by `$XDG_CONFIG_HOME/tycho/keyring.conf`, `~/.config/tycho/keyring.conf`, `TYCHO_KEYRING_CONFIG`, and explicit env vars).
     - Defines defaults:
       - `TYCHO_KEYRING_BACKEND="gnome-keyring"` (allowed values: `gnome-keyring` | `oo7`)
       - `TYCHO_KEYRING_COMPONENTS="secrets,ssh"`
       - `TYCHO_SSH_AGENT_ENABLE="1"` (`1` | `0`)
       - `TYCHO_SSH_AGENT_SOCK_NAME="tycho-ssh-agent.sock"`
  2. **PAM reference handoff (`components/keyring-secrets/pam/tycho-keyring-handoff.conf`):**
     - Reference PAM lines matching `components/greeter/pam/greetd`:
       - `-auth      optional     pam_gnome_keyring.so`
       - `-session   optional     pam_gnome_keyring.so auto_start`
     - Documents how `greetd` (already configured in `components/greeter/pam/greetd`) and fallback PAM stacks (`login`, `swaylock`) unlock the login keyring at authentication time.
  3. **Session initializer (`components/keyring-secrets/bin/tycho-keyring-init`, executable `chmod +x`):**
     - Supports `--dry-run`, `--no-systemd`, `--print-env`, `--help`/`-h`, and rejects unknown args or invalid `TYCHO_KEYRING_BACKEND` (anything other than `gnome-keyring` or `oo7`) with exit `2`.
     - Parses config `KEY=VALUE` safely (no `eval` or arbitrary `source`).
     - In `--dry-run` mode: prints `backend=<backend>`, `init_cmd=<resolved command>`, and `propagate_keys=<keys>` without launching daemons, creating sockets, or calling `systemctl`/`dbus-update-activation-environment`.
     - In live `gnome-keyring` mode:
       - Runs `"${TYCHO_GNOME_KEYRING_BIN:-gnome-keyring-daemon}" --start --components="$TYCHO_KEYRING_COMPONENTS"`.
       - Safely parses `SSH_AUTH_SOCK=...` and `GNOME_KEYRING_CONTROL=...` lines from stdout (ignoring empty/unknown lines; no `eval`).
       - If `SSH_AUTH_SOCK` is still empty and `TYCHO_SSH_AGENT_ENABLE=1` and `XDG_RUNTIME_DIR` is set, sets/starts fallback `ssh-agent` (`${TYCHO_SSH_AGENT_BIN:-ssh-agent} -a "${XDG_RUNTIME_DIR}/${TYCHO_SSH_AGENT_SOCK_NAME}"`) or preserves an already-exported non-empty `SSH_AUTH_SOCK`.
     - In live `oo7` mode:
       - Invokes `"${TYCHO_OO7_BIN:-oo7-daemon}"` check/start hook (if configured as executable) and ensures `SSH_AUTH_SOCK` is resolved via existing env or fallback `ssh-agent` when `TYCHO_SSH_AGENT_ENABLE=1`.
     - Unless `--no-systemd` or `TYCHO_KEYRING_NO_SYSTEMD=1` is set, propagates non-empty exported keys (`SSH_AUTH_SOCK`, and `GNOME_KEYRING_CONTROL` when set) via `${TYCHO_SYSTEMCTL_BIN:-systemctl} --user import-environment <KEYS...>` and `${TYCHO_DBUS_UPDATE_BIN:-dbus-update-activation-environment} --systemd <KEY=VAL...>`.
     - When `--print-env` is given, prints each resolved `KEY=VALUE` line to stdout.
  4. **Systemd user service (`components/keyring-secrets/systemd/tycho-keyring.service`):**
     - `[Unit]` with `Description=Project-Tycho Keyring & SSH Agent Session Init`, `PartOf=tycho-session.target`, `After=tycho-session.target`.
     - `[Service]` with `Type=oneshot`, `RemainAfterExit=yes`, `ExecStart=/usr/bin/tycho-keyring-init`.
     - `[Install]` with `WantedBy=tycho-session.target`.
  5. **Self-test verifier (`components/keyring-secrets/bin/tycho-keyring-verify.sh`, executable `chmod +x`) & `components/keyring-secrets/README.md`:**
     - `--self-test` validates `keyring.conf`, `tycho-keyring.service`, `tycho-keyring-handoff.conf` alignment with `components/greeter/pam/greetd`, `bash -n` on both scripts, `--dry-run` for both `gnome-keyring` and `oo7`, exit `2` for invalid backend, and end-to-end mock execution with fake `gnome-keyring-daemon`, fake `systemctl`, and fake `dbus-update-activation-environment` proving `SSH_AUTH_SOCK` and `GNOME_KEYRING_CONTROL` are parsed and passed to both propagation binaries without `eval`. Zero Python invocations.
     - `README.md` documents PAM/`greetd` handoff, `gnome-keyring` vs `oo7` slots, `SSH_AUTH_SOCK` propagation, install paths, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - `components/greeter/pam/greetd` remains untouched and aligned with `tycho-keyring-handoff.conf`.

Drops: none

Tests:
  - `keyring_secrets_self_test`: run `components/keyring-secrets/bin/tycho-keyring-verify.sh --self-test` -> exits `0`, verifying config/service/PAM alignment, `--dry-run` for `gnome-keyring` and `oo7`, invalid backend rejection, and mock `SSH_AUTH_SOCK` + `GNOME_KEYRING_CONTROL` propagation.

[POST_GATE]
rktb --path . audit --strict && components/keyring-secrets/bin/tycho-keyring-verify.sh --self-test && grep -qE '^PartOf=tycho-session\.target$' components/keyring-secrets/systemd/tycho-keyring.service && grep -qE 'pam_gnome_keyring\.so[[:space:]]+auto_start' components/keyring-secrets/pam/tycho-keyring-handoff.conf

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3M: Integrate `clipboard` (`wlr-data-control-v1`/`ext-data-control-v1` Persistence & History Picker)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3M: Implement `clipboard` declarative config, `tycho-clipboard-daemon` (`wl-clipboard` + `cliphist` over `wlr-data-control-v1`/`ext-data-control-v1`), `tycho-clipboard-ctl` history CLI, systemd user service, README, and `--self-test` verifier (`FEAT-0003`, `TASK-0010`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/clipboard/README.md (NEW)
  - components/clipboard/config/clipboard.conf (NEW)
  - components/clipboard/systemd/tycho-clipboard.service (NEW)
  - components/clipboard/bin/tycho-clipboard-daemon (NEW)
  - components/clipboard/bin/tycho-clipboard-ctl (NEW)
  - components/clipboard/bin/tycho-clipboard-verify.sh (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:62,103,120 (clipboard role: wl-clipboard + cliphist over wlr-data-control-v1/ext-data-control-v1)
  - .rocket/components/clipboard.toml:1-35 (component metadata and FEAT-0003/TASK-0010)
  - components/session-entry/systemd/tycho-session.target:1-5 (session target binding convention)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) in any script. Do NOT hardcode `/home/...`, `sway`, or `COSMIC` tools. Do not modify `.rocket/*`, `.tracker/*`, `components/clipboard/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver Wayland clipboard persistence (`wl-paste --watch cliphist store` over `tycho-compositor`'s `zwlr_data_control_manager_v1`/`ext-data-control-v1`) and a slot-configurable history picker/control CLI bound cleanly to `tycho-session.target`, verified offline by `--self-test`.

Contract & Behavior:
  1. **Declarative configuration (`components/clipboard/config/clipboard.conf`):**
     - Install target documented in header comments: `/etc/tycho/clipboard.conf` (overridable by `$XDG_CONFIG_HOME/tycho/clipboard.conf`, `~/.config/tycho/clipboard.conf`, `TYCHO_CLIPBOARD_CONFIG`, and explicit env vars).
     - Defines defaults:
       - `TYCHO_CLIPBOARD_WL_PASTE="wl-paste"`
       - `TYCHO_CLIPBOARD_WL_COPY="wl-copy"`
       - `TYCHO_CLIPBOARD_STORE_BIN="cliphist"`
       - `TYCHO_CLIPBOARD_MAX_ITEMS="200"`
       - `TYCHO_CLIPBOARD_WATCH_IMAGES="1"` (`1` | `0`)
       - `TYCHO_CLIPBOARD_PICKER_CMD=""` (slot-configurable dmenu-compatible picker command, e.g. Phase 4 `launcher` slot or `fuzzel --dmenu`)
     - Scripts parse `KEY=VALUE` lines safely (no `eval` or arbitrary `source`).
  2. **Clipboard persistence daemon (`components/clipboard/bin/tycho-clipboard-daemon`, executable `chmod +x`):**
     - Supports `--dry-run`, `--help`/`-h`, and rejects unknown args with exit `2`.
     - Validates `TYCHO_CLIPBOARD_MAX_ITEMS` is a positive integer (`^[1-9][0-9]*$`) and `TYCHO_CLIPBOARD_WATCH_IMAGES` is `0` or `1`, exiting `2` on invalid values.
     - In `--dry-run` mode: prints `text_watch_cmd=...` (and `image_watch_cmd=...` when `TYCHO_CLIPBOARD_WATCH_IMAGES=1`) without spawning watchers or touching runtime files.
     - In live mode: starts `"$TYCHO_CLIPBOARD_WL_PASTE" --type text --watch "$TYCHO_CLIPBOARD_STORE_BIN" -max-items "$TYCHO_CLIPBOARD_MAX_ITEMS" store` (and a second watcher with `--type image` when `TYCHO_CLIPBOARD_WATCH_IMAGES=1`), traps `INT`, `TERM`, and `EXIT` to terminate and reap every child watcher PID cleanly (zero leaked orphan watchers), and exits non-zero if a watcher fails unexpectedly.
  3. **History & picker CLI (`components/clipboard/bin/tycho-clipboard-ctl`, executable `chmod +x`):**
     - Subcommands (`--help`/`-h` exits `0`; unknown subcommand/flag exits `2`):
       - `list`: runs `"$TYCHO_CLIPBOARD_STORE_BIN" list` to stdout.
       - `pick [--dry-run]`:
         - If `TYCHO_CLIPBOARD_PICKER_CMD` is empty, prints a clear diagnostic naming `TYCHO_CLIPBOARD_PICKER_CMD` to stderr and exits `1`.
         - With `--dry-run`: prints resolved `pick_pipeline=...` and exits `0` without executing.
         - In live mode: pipes `"$TYCHO_CLIPBOARD_STORE_BIN" list` into the configured picker command (split safely without `eval`); if the user cancels (empty selection or picker exit status with empty stdout), exits `0` without overwriting the clipboard; otherwise pipes the selected line through `"$TYCHO_CLIPBOARD_STORE_BIN" decode` into `"$TYCHO_CLIPBOARD_WL_COPY"`.
       - `copy-id <LINE_OR_ID>`: pipes `<LINE_OR_ID>` through `"$TYCHO_CLIPBOARD_STORE_BIN" decode` into `"$TYCHO_CLIPBOARD_WL_COPY"` (requires non-empty argument, else exits `2`).
       - `clear`: runs `"$TYCHO_CLIPBOARD_STORE_BIN" wipe` and `"$TYCHO_CLIPBOARD_WL_COPY" --clear`.
  4. **Systemd user service (`components/clipboard/systemd/tycho-clipboard.service`):**
     - `[Unit]` with `Description=Project-Tycho Wayland Clipboard Persistence Daemon`, `PartOf=tycho-session.target`, `After=tycho-session.target`.
     - `[Service]` with `Type=simple`, `ExecStart=/usr/bin/tycho-clipboard-daemon`, `Restart=on-failure`, `RestartSec=2`.
     - `[Install]` with `WantedBy=tycho-session.target`.
  5. **Self-test verifier (`components/clipboard/bin/tycho-clipboard-verify.sh`, executable `chmod +x`) & `components/clipboard/README.md`:**
     - `--self-test` validates `clipboard.conf`, `tycho-clipboard.service`, `bash -n` on all 3 scripts, `tycho-clipboard-daemon --dry-run` (for `WATCH_IMAGES=1`, `WATCH_IMAGES=0`, and exit `2` on `MAX_ITEMS=0`), live mock watcher spawn + `SIGTERM` teardown confirming zero leaked child PIDs, and `tycho-clipboard-ctl` end-to-end mock tests covering `list`, `pick` (unconfigured picker error, cancelled empty selection leaving clipboard untouched, valid selection decoding into mock `wl-copy`), `copy-id`, and `clear`. Zero Python invocations.
     - `README.md` documents `wlr-data-control-v1`/`ext-data-control-v1` persistence, `wl-clipboard` + `cliphist` integration, picker slot configuration, install paths, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - No other component directories are modified.

Drops: none

Tests:
  - `clipboard_self_test`: run `components/clipboard/bin/tycho-clipboard-verify.sh --self-test` -> exits `0`, verifying config/service invariants, daemon dry-run and clean `SIGTERM` child teardown, and `tycho-clipboard-ctl` `list`/`pick`/`copy-id`/`clear` workflows.

[POST_GATE]
rktb --path . audit --strict && components/clipboard/bin/tycho-clipboard-verify.sh --self-test && grep -qE '^PartOf=tycho-session\.target$' components/clipboard/systemd/tycho-clipboard.service && grep -qE '^TYCHO_CLIPBOARD_MAX_ITEMS=' components/clipboard/config/clipboard.conf

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 3O: Harden `session-entry` & `greeter` Live-Socket Ownership and `SO_PEERCRED` Readiness Handshake

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3O: Add pre-spawn live-socket rejection, Linux `SO_PEERCRED` peer-PID verification, and `wait-ready --pid <u32>` to `session-entry`, and wire `greeter` to pass `--pid "$COMPOSITOR_PID"` and verify socket ownership before setting `OWNED_GREETER_SOCK=1` (`BUG-0059`, `BUG-0058`, closes `FEAT-0020`, `TASK-0007`, `FEAT-0008`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/session-entry/Cargo.toml
  - components/session-entry/Cargo.lock
  - components/session-entry/src/ipc.rs
  - components/session-entry/src/main.rs
  - components/greeter/bin/tycho-greeter-session
  - components/greeter/bin/tycho-greeter-verify.sh
READ_ONLY_REFS:
  - .phased/reviews/phase-3B.md:14-21,109-124 (Findings F2 & F3 root cause and fix sketch)
  - components/tycho-compositor/Cargo.lock (offline cached libc = "0.2" version 0.2.191)
  - components/session-entry/src/ipc.rs:91-218 (IpcClientError, send_request_with_timeout, wait_for_compositor_ready_while)
  - components/session-entry/src/main.rs:205-229,356-388 (wait-ready CLI and run_start)
  - components/greeter/bin/tycho-greeter-session:126-209 (pre-launch checks, wait-ready call, OWNED_GREETER_SOCK)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT create a root Cargo.toml or add any crate not already cached offline in ~/.cargo/registry (only libc = "0.2" is permitted). Do NOT use Python in any script. Do not modify `.rocket/*`, `.tracker/*`, `components/tycho-compositor/*`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Guarantee that neither `tycho-session start` nor `tycho-greeter-session` can attach to, execute startup/regreet actions against, or unlink a pre-existing live compositor's Unix socket during the startup race window, and ensure `tycho-session wait-ready --pid <u32>` fails fast if the spawned compositor exits immediately.

Contract & Behavior:
  1. **Offline-cached `libc` dependency (`components/session-entry/Cargo.toml`, `Cargo.lock`):**
     - Add `libc = "0.2"` to `[dependencies]` (using the already-cached `libc 0.2.x` in `~/.cargo/registry`; zero network access).
  2. **Pre-spawn live-socket probe & `SO_PEERCRED` peer-PID verification (`components/session-entry/src/ipc.rs`):**
     - Add `IpcClientError::SocketInUse(PathBuf)` (message noting the socket path is already in use or non-socket conflict) and `IpcClientError::PeerPidMismatch { expected: u32, actual: u32 }`.
     - Add public `pub fn ensure_socket_not_in_use(socket_path: &Path) -> Result<(), IpcClientError>`:
       - Uses `fs::symlink_metadata(socket_path)`.
       - `NotFound` -> `Ok(())`.
       - Symlink or non-socket (`!meta.file_type().is_socket()`) -> `Err(IpcClientError::SocketInUse(socket_path.to_path_buf()))` without unlinking.
       - Unix socket -> probes `UnixStream::connect(socket_path)`: `Ok(_)` -> `Err(IpcClientError::SocketInUse(socket_path.to_path_buf()))`; `Err(ConnectionRefused)` -> `Ok(())` (stale socket); other `io::Error` -> `Err(IpcClientError::Io(err))`.
     - Add public `pub fn wait_for_compositor_ready_for_pid<F>(socket_path: &Path, expected_pid: Option<u32>, timeout: Duration, poll_interval: Duration, check_alive: F) -> Result<String, IpcClientError>` where `F: FnMut() -> Result<(), String>`:
       - Keeps existing `wait_for_compositor_ready_while` and `wait_for_compositor_ready` signatures intact by delegating to `wait_for_compositor_ready_for_pid(..., None, ...)`.
       - On Linux, after `UnixStream::connect(socket_path)`, when `expected_pid` is `Some(expected)`, queries `libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, ...)` to extract `libc::ucred.pid`.
       - If the peer PID does not equal `expected`, do NOT send/accept `GetState` from that foreign peer; treat the attempt as not-yet-ready so the loop immediately re-checks `check_alive()` and continues polling until either the expected PID binds or `check_alive()` fails (`CompositorExited`) or `timeout` elapses.
     - Add public helper `pub fn is_process_alive(pid: u32) -> Result<(), String>` using `libc::kill(pid as libc::pid_t, 0)` (returning `Ok(())` on `0` or `EPERM`, `Err(...)` on `ESRCH` or invalid PID `0`/overflow).
  3. **`tycho-session` `start` & `wait-ready --pid` wiring (`components/session-entry/src/main.rs`):**
     - Extend `CliCommand::WaitReady` with `pid: Option<u32>` parsed via optional `--pid <u32>` (reject `0` or non-integer values with error; document in `print_usage`).
     - In `CliCommand::WaitReady`, when `pid` is `Some(target_pid)`, call `wait_for_compositor_ready_for_pid(&socket, Some(target_pid), Duration::from_millis(timeout_ms), READY_POLL_INTERVAL, || is_process_alive(target_pid))`. When `pid` is `None`, preserve existing `wait_for_compositor_ready` behavior.
     - In `run_start`: call `ensure_socket_not_in_use(&opts.socket)` BEFORE `Command::new(&opts.compositor).spawn()` (so a live pre-existing socket or symlink/non-socket aborts immediately without spawning a child or touching `tycho-session.target`), then pass `Some(child.id())` to `wait_for_compositor_ready_for_pid`.
  4. **Greeter readiness & ownership hardening (`components/greeter/bin/tycho-greeter-session`):**
     - Record pre-existing `$GREETER_SOCK` identity (`stat -c '%d:%i'`) before launching `$TYCHO_GREETER_COMPOSITOR` if `-S "$GREETER_SOCK"`.
     - On the primary `TYCHO_GREETER_SESSION_CLI` path, invoke `"$TYCHO_GREETER_SESSION_CLI" wait-ready --socket "$GREETER_SOCK" --pid "$COMPOSITOR_PID" --timeout-ms "$timeout_ms"`.
     - Only set `OWNED_GREETER_SOCK=1` after readiness succeeds AND:
       - on the `wait-ready --pid` path, `wait-ready` succeeded (proving `SO_PEERCRED` peer PID == `$COMPOSITOR_PID`) and `kill -0 "$COMPOSITOR_PID"` holds;
       - on the fallback path (no `tycho-session`), `$GREETER_SOCK` either did not exist pre-launch or has a different `dev:ino` than the pre-existing socket.
     - Never unlink `$GREETER_SOCK` in `cleanup()` when `OWNED_GREETER_SOCK=0`.
  5. **Verifier & unit tests (`components/greeter/bin/tycho-greeter-verify.sh`, `components/session-entry/src/{ipc,main}.rs`):**
     - Extend `tycho-greeter-verify.sh --self-test` to cover the `TYCHO_GREETER_SESSION_CLI` (`wait-ready --pid`) path:
       - Mock `TYCHO_GREETER_SESSION_CLI` test verifying `--socket`, `--pid "$COMPOSITOR_PID"`, and `--timeout-ms` flags are passed and live socket is preserved on non-zero exit.
       - Real `tycho-session` binary test (auto-detecting `../../components/session-entry/target/debug/tycho-session` or `$TYCHO_GREETER_TEST_SESSION_CLI` when executable) with a pre-existing live mock Unix IPC server replying valid `GetState` JSON (`wayland_display: "wayland-99"`) plus a delayed-exit (150ms) failing compositor: must fail non-zero, must NOT launch `regreet`, and must leave the pre-existing live socket intact on disk; plus an immediate-crash compositor with `TYCHO_GREETER_TIMEOUT_SECS=10` failing in `< 3s`.

Must still work:
  - All existing `tycho-session` unit tests and `tycho-greeter-verify.sh --self-test` checks (config/PAM/dry-run/regular-file/symlink/fallback mock compositor lifecycle).
  - `tycho-session wait-ready --socket <PATH>` without `--pid` remains backwards-compatible.
  - `rktb --path . audit --strict` exits `0`.

Drops: none

Tests:
  - `wait_for_compositor_ready_for_pid_rejects_foreign_peer_and_succeeds_for_matching_pid`: binds a real `UnixListener` in the test process replying `GetState` (`wayland-4`), verifies `Some(std::process::id())` returns `Ok("wayland-4")`, and verifies a different expected PID with a real delayed-exit child (`sh -c "sleep 0.1; exit 1"`) rejects the foreign peer via `SO_PEERCRED` and returns `Err(IpcClientError::CompositorExited(_))` in `< 2s`.
  - `run_start_rejects_preexisting_live_socket_without_spawning_or_unlinking`: binds a real `UnixListener` serving `GetState`, invokes `run_start` with `no_systemd: true` and a marker-creating script as `compositor` -> returns `Err` mentioning socket in use, leaves the live socket intact, and never runs the compositor script.
  - `greeter_verify_wait_ready_pid_and_live_socket_preservation`: run `components/greeter/bin/tycho-greeter-verify.sh --self-test` (with `components/session-entry/target/debug/tycho-session` built) -> exits `0`, proving real `tycho-session wait-ready --pid` rejects the pre-existing live socket without unlinking it and fails fast on immediate compositor crash.

[POST_GATE]
rktb --path . audit --strict && (cd components/session-entry && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build) && components/greeter/bin/tycho-greeter-verify.sh --self-test && grep -qE 'pub fn wait_for_compositor_ready_for_pid' components/session-entry/src/ipc.rs && grep -qE 'pub fn ensure_socket_not_in_use' components/session-entry/src/ipc.rs && grep -qE 'SO_PEERCRED' components/session-entry/src/ipc.rs && grep -qE 'fn wait_for_compositor_ready_for_pid_rejects_foreign_peer_and_succeeds_for_matching_pid' components/session-entry/src/ipc.rs && grep -qE 'fn run_start_rejects_preexisting_live_socket_without_spawning_or_unlinking' components/session-entry/src/main.rs && grep -qE -- '--pid' components/greeter/bin/tycho-greeter-session

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3P: Fix `keyring-secrets`, `clipboard`, and `portals-polkit` Phase 3B Review Defects

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3P: Fix non-blocking `oo7-daemon` startup, missing-binary errors, and stale fallback `ssh-agent` socket recovery in `keyring-secrets` (`BUG-0057`, `BUG-0061`, closes `FEAT-0010`), picker error exit propagation in `clipboard` (`BUG-0060`, closes `FEAT-0003`), and `org.freedesktop.impl.portal.Secret` routing in `portals-polkit` (`BUG-0062`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/keyring-secrets/bin/tycho-keyring-init
  - components/keyring-secrets/bin/tycho-keyring-verify.sh
  - components/clipboard/bin/tycho-clipboard-ctl
  - components/clipboard/bin/tycho-clipboard-verify.sh
  - components/portals-polkit/config/tycho-portals.conf
  - components/portals-polkit/bin/tycho-portals-verify.sh
READ_ONLY_REFS:
  - .phased/reviews/phase-3B.md:10-13,22-29,34-37,101-108,125-140,149-156 (Findings F1, F4, F5, F7)
  - components/keyring-secrets/bin/tycho-keyring-init:209-277 (ensure_fallback_ssh_agent, oo7 launch, propagation)
  - components/clipboard/bin/tycho-clipboard-ctl:260-280 (pick exit status handling)
  - components/portals-polkit/config/tycho-portals.conf:1-13 (portal [preferred] table)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) or `eval` in any script. Do not modify `.rocket/*`, `.tracker/*`, `components/lock-idle/*`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Eliminate the `oo7-daemon` `Type=oneshot` hang and silent missing-binary success, recover cleanly from stale fallback `ssh-agent` sockets, propagate missing/crashing clipboard picker errors instead of masking them as cancellation, and route `org.freedesktop.impl.portal.Secret` under `XDG_CURRENT_DESKTOP=Tycho`.

Contract & Behavior:
  1. **`keyring-secrets` non-blocking `oo7-daemon` & missing-binary handling (`components/keyring-secrets/bin/tycho-keyring-init`):**
     - In live `oo7` mode:
       - Verify `"$OO7_BIN"` is executable (`[[ -x "$OO7_BIN" ]]`) or resolvable via `command -v "$OO7_BIN"`; if missing/non-executable, print a clear diagnostic naming `$OO7_BIN` to stderr and exit `1` (do NOT silently succeed).
       - Launch `"$OO7_BIN"` non-blockingly with closed inherited stdio (`"$OO7_BIN" </dev/null >/dev/null 2>&1 &`), record its PID (`oo7_pid=$!`), and perform a short bounded startup check (e.g., `0.1s` sleep then `kill -0 "$oo7_pid"`): if it already exited non-zero (`wait "$oo7_pid"` returns non-zero), print a clear error to stderr and exit with that non-zero status; if still running (foreground daemon) or exited `0` (activation helper), proceed immediately to `ensure_fallback_ssh_agent`, systemd/D-Bus propagation, and `--print-env` without hanging command substitution or `Type=oneshot`.
  2. **`keyring-secrets` stale fallback `ssh-agent` socket recovery (`components/keyring-secrets/bin/tycho-keyring-init`):**
     - In `ensure_fallback_ssh_agent`:
       - Refuse pre-existing symlinks (`[[ -L "$fallback_sock" ]]`) or non-socket files (`[[ -e "$fallback_sock" && ! -S "$fallback_sock" ]]`) with a clear stderr error and exit `1` without unlinking them.
       - When `[[ -S "$fallback_sock" ]]` is true, probe socket liveness with `${TYCHO_SSH_ADD_BIN:-ssh-add}` (`SSH_AUTH_SOCK="$fallback_sock" "$SSH_ADD_BIN" -l >/dev/null 2>&1`):
         - Exit `0` (keys present) or `1` (agent reachable, no keys): reuse the live socket without spawning a new `ssh-agent`.
         - Any other non-zero exit (including `2` for `ECONNREFUSED`/stale socket): remove the stale socket (`rm -f -- "$fallback_sock"`) and spawn `"$SSH_AGENT_BIN" -a "$fallback_sock" >/dev/null`.
  3. **`keyring-secrets` verifier coverage (`components/keyring-secrets/bin/tycho-keyring-verify.sh`):**
     - Update the `oo7` test to run a **foreground-blocking** mock `oo7-daemon` (writes its PID to a file and `exec sleep 60`, cleaned up in `cleanup_verify_tmp`), verifying `tycho-keyring-init --print-env` returns promptly (`< 3s`) without hanging, invokes `ensure_fallback_ssh_agent`, and propagates `SSH_AUTH_SOCK`.
     - Add tests verifying: (a) missing `TYCHO_OO7_BIN` exits non-zero (`1`); (b) immediately crashing mock `oo7-daemon` (`exit 1`) fails non-zero; (c) stale Unix socket at `${XDG_RUNTIME_DIR}/${TYCHO_SSH_AGENT_SOCK_NAME}` is unlinked and replaced by `mock-ssh-agent -a`; (d) live socket (`mock-ssh-add` returning `1`) is reused without spawning `mock-ssh-agent`; (e) pre-existing regular file/symlink at fallback socket path fails non-zero without deleting it.
  4. **`clipboard` picker error propagation (`components/clipboard/bin/tycho-clipboard-ctl`, `tycho-clipboard-verify.sh`):**
     - In `pick`: evaluate `picker_rc` before returning `0` on empty stdout:
       - If `picker_rc` is `0` or `1` AND `selected` is empty: clean user cancel -> `exit 0` without modifying the clipboard.
       - If `picker_rc` is `> 1` (e.g. `127` missing binary, `126` non-executable, `2` invalid flags, `>128` signal crash) OR (`picker_rc` is `1` and `selected` is non-empty): do NOT modify the clipboard and `exit "$picker_rc"`.
     - In `tycho-clipboard-verify.sh --self-test`: add assertions verifying `TYCHO_CLIPBOARD_PICKER_CMD="/nonexistent/picker-bin"` exits `127` (non-zero) leaving clipboard untouched, and a mock picker exiting `2` with empty stdout exits `2` leaving clipboard untouched, while existing clean-cancel (`exit 1` with empty stdout -> `exit 0`) still passes.
  5. **`portals-polkit` `Secret` portal route (`components/portals-polkit/config/tycho-portals.conf`, `tycho-portals-verify.sh`):**
     - Add `org.freedesktop.impl.portal.Secret=gnome-keyring;oo7-portal` under `[preferred]` in `components/portals-polkit/config/tycho-portals.conf`.
     - Assert `^org\.freedesktop\.impl\.portal\.Secret=gnome-keyring;oo7-portal$` in `components/portals-polkit/bin/tycho-portals-verify.sh`.

Must still work:
  - Existing `gnome-keyring` mode, `--dry-run`, `--no-systemd`, `tycho-clipboard-daemon`, `tycho-clipboard-ctl` `list`/`copy-id`/`clear`/cancel/select, and `tycho-polkit-agent` self-tests.
  - `rktb --path . audit --strict` exits `0`.

Drops: none

Tests:
  - `keyring_oo7_nonblocking_and_stale_socket_self_test`: run `components/keyring-secrets/bin/tycho-keyring-verify.sh --self-test` -> exits `0`, proving foreground-blocking `oo7-daemon` returns promptly, missing/crashing `oo7-daemon` fails non-zero, stale fallback `ssh-agent` socket is recovered, live socket is reused, and regular files/symlinks are refused untouched.
  - `clipboard_picker_error_propagation_self_test`: run `components/clipboard/bin/tycho-clipboard-verify.sh --self-test` -> exits `0`, proving missing picker (`127`) and failing picker (`2`) propagate non-zero while clean cancel (`1` + empty stdout) still exits `0`.
  - `portals_secret_route_self_test`: run `components/portals-polkit/bin/tycho-portals-verify.sh --self-test` -> exits `0`, validating `org.freedesktop.impl.portal.Secret=gnome-keyring;oo7-portal`.

[POST_GATE]
rktb --path . audit --strict && components/keyring-secrets/bin/tycho-keyring-verify.sh --self-test && components/clipboard/bin/tycho-clipboard-verify.sh --self-test && components/portals-polkit/bin/tycho-portals-verify.sh --self-test && grep -qE '^org\.freedesktop\.impl\.portal\.Secret=gnome-keyring;oo7-portal$' components/portals-polkit/config/tycho-portals.conf && grep -qE 'TYCHO_SSH_ADD_BIN' components/keyring-secrets/bin/tycho-keyring-init && grep -qE 'picker_rc' components/clipboard/bin/tycho-clipboard-ctl

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3Q: Add GTK 4 + `gtk4-layer-shell` Power Popup UI (`--menu`) to `power-session`

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 3Q: Port the `sway-power-menu` popup UI to GTK 4 + `gtk4-layer-shell` (`--menu`, zero animations, top-right `Layer::Top` / `KeyboardMode::Exclusive`, `Escape`/focus-out/toggle-socket dismissal) inside `components/power-session/` (`FEAT-0016`, `TASK-0017`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/power-session/Cargo.toml
  - components/power-session/Cargo.lock
  - components/power-session/README.md
  - components/power-session/src/lib.rs
  - components/power-session/src/ui.rs (NEW)
  - components/power-session/src/main.rs
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:28,57,116,130 (D6 sway-power-menu GTK 3 -> GTK 4 port, zero animations, layer-shell contract)
  - components/power-session/src/actions.rs:23-120 (PowerAction, PowerActionDescriptor, PowerDispatcher)
  - components/power-session/src/lib.rs:100-248 (PowerSessionConfig, ToggleGuard, acquire_or_toggle)
  - components/power-session/src/main.rs:11-242 (CliMode, CliOptions, DryRunActionRunner, main)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT create a root Cargo.toml or add any crate not already cached offline in ~/.cargo/registry (`gtk4 = "0.9"` and `gtk4-layer-shell = "0.5"` are pre-cached and match host `gtk4` 4.14.5 + `gtk4-layer-shell-0` 1.0.4). Do NOT hardcode `/home/...`, `sway`, `swaymsg`, or `COSMIC` labels/paths. Do not modify `.rocket/*`, `.tracker/*`, `components/power-session/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
pkg-config --exists gtk4 gtk4-layer-shell-0

[MUTATION_SPEC]
Goal: Deliver the GTK 4 + `gtk4-layer-shell` power popup menu (`tycho-power-session --menu`) adapted from `sway-power-menu` with instant zero-animation rendering, hardened single-instance toggle socket behavior, keyboard/focus-out dismissal, and direct `PowerDispatcher` integration (`tycho-compositor` `ExitSession` IPC + `systemd-logind` + `lock-idle` slot), verifiable headlessly by `cargo test --workspace`.

Contract & Behavior:
  1. **Offline GTK 4 dependencies & feature flag (`components/power-session/Cargo.toml`, `Cargo.lock`):**
     - Add `[features]` with `default = ["gtk4-ui"]` and `gtk4-ui = ["dep:gtk4", "dep:gtk4-layer-shell"]`.
     - Add optional dependencies `gtk4 = { version = "0.9", optional = true }` and `gtk4-layer-shell = { version = "0.5", optional = true }` (matching pre-cached `gtk4 0.9.7` + `gtk4-layer-shell 0.5.0` and `gtk4-layer-shell-0` 1.0.4).
     - Ensure both default features and `--no-default-features` compile cleanly with zero warnings under `-D warnings`.
  2. **Top-down UI container tree & layout constants (`components/power-session/src/ui.rs`):**
     - Expose pure-Rust layout/model types unconditionally (independent of `gtk4-ui` so headless unit tests exercise all layout, bounds, key, and CSS invariants without a live display):
       - Constants: `MENU_NAMESPACE = "tycho-power-session"`, `MIN_MENU_WIDTH_PX = 230`, `MAX_MENU_WIDTH_PX = 360`, `MENU_MARGIN_TOP_PX = 4`, `MENU_MARGIN_RIGHT_PX = 6`, `FOCUS_OUT_GRACE_MS = 200`, `POWER_MENU_CSS: &str`.
       - `pub enum MenuEntry { Action(PowerActionDescriptor), Separator }`
       - `pub fn build_menu_items(config: &PowerSessionConfig) -> Vec<MenuEntry>`: emits `[Lock, Suspend, Logout, Separator, Reboot, Shutdown]` when `config.full_power_menu_command.is_none()`, and appends `[Separator, FullPowerMenu]` when `config.full_power_menu_command.is_some()`.
       - `pub fn default_toggle_socket_path() -> PathBuf`: resolves `${XDG_RUNTIME_DIR}/tycho-power-session.sock`, falling back to `std::env::temp_dir().join(format!("tycho-power-session-{}.sock", uid_or_pid))`.
       - `pub enum MenuKey { Escape, Return, Space, Up, Down, Other }` and `pub enum MenuDisposition { Close, ActivateFocused, NavigateNext, NavigatePrev, Ignore }`, with `pub fn handle_menu_key(key: MenuKey) -> MenuDisposition` and `pub fn should_close_on_focus_loss(elapsed: Duration) -> bool` (returns `true` strictly when `elapsed > Duration::from_millis(FOCUS_OUT_GRACE_MS)`).
       - `pub fn format_menu_dry_run_summary(config: &PowerSessionConfig, toggle_socket: &Path, compositor_socket: Option<&Path>) -> String`: deterministic multi-line dry-run summary listing layer (`top`), anchors (`top|right`), width bounds (`230..360`), toggle socket path, compositor socket, and ordered menu entry IDs/labels.
     - **GTK 4 container tree (compiled under `#[cfg(feature = "gtk4-ui")]` inside `pub fn run_power_menu(config: PowerSessionConfig, compositor_socket: Option<PathBuf>, toggle_socket: PathBuf, dry_run: bool) -> Result<(), PowerError>`):**
       - `gtk4::Window` (title `"Power"`, `decorated = false`, `resizable = false`, layer-shell `init_layer_shell()`, `Layer::Top`, namespace `MENU_NAMESPACE`, anchors `Edge::Top | Edge::Right`, margins `top = 4`, `right = 6`, `KeyboardMode::Exclusive`).
       - Explicitly disable GTK animations at runtime (`if let Some(settings) = gtk4::Settings::default() { settings.set_gtk_enable_animations(false); }`) and load `POWER_MENU_CSS` via `gtk4::CssProvider` (`transition: none; animation: none;`, dark theme frame `.tycho-power-frame`, `.power-item`, `.power-item.danger`).
       - `root: gtk4::Box` (`Orientation::Vertical`, spacing `4`, css class `tycho-power-frame`, margins `6`, `width_request = MIN_MENU_WIDTH_PX`, `hexpand = false`).
       - `inner: gtk4::Box` (`Orientation::Vertical`, spacing `3`, margins `6`).
       - For each `MenuEntry`:
         - `MenuEntry::Separator` -> `gtk4::Separator::new(Orientation::Horizontal)`.
         - `MenuEntry::Action(desc)` -> `gtk4::Button` (css `power-item`, plus `danger` if `desc.danger`, `has_frame = false`) containing horizontal `gtk4::Box` (spacing `10`) with `gtk4::Image::from_icon_name(desc.icon_name)` (`pixel_size = 16`) and `gtk4::Label::new(Some(desc.label))` (`xalign = 0.0`, `hexpand = true`, `ellipsize = pango::EllipsizeMode::End`, `max_width_chars = 28` so long labels never overflow the `230..360px` popup width).
       - Wire `acquire_or_toggle(&toggle_socket, ...)`: if another instance already holds the socket, signal it and exit `0` immediately without opening a second window; in the active instance, the toggle callback schedules clean window close on `gtk4::glib::MainContext::default().invoke(...)`.
       - Wire `gtk4::EventControllerKey` on the window: `Escape` closes the window cleanly (`Propagation::Stop`); wire `connect_is_active_notify` with `should_close_on_focus_loss(opened_at.elapsed())` to dismiss on focus loss after 200ms.
       - Clicking any item dispatches the corresponding `PowerAction` via `PowerDispatcher` (`DryRunActionRunner` if `dry_run`, else `SystemActionRunner`) and closes the window cleanly (logging any `PowerError` to stderr without panicking).
     - When compiled with `--no-default-features`, `run_power_menu` returns an informative `PowerError::SlotUnconfigured("gtk4-ui")` error.
  3. **CLI wiring (`components/power-session/src/main.rs`, `src/lib.rs`, `README.md`):**
     - Export `pub mod ui;` from `src/lib.rs`.
     - Add `--menu` (`CliMode::Menu`) and optional `--toggle-socket <PATH>` to `main.rs`.
     - When `--menu --dry-run` is passed, print `format_menu_dry_run_summary(...)` to stdout and exit `0` WITHOUT requiring a Wayland display or touching the toggle socket.
     - Update `components/power-session/README.md` to document `--menu`, `--toggle-socket`, `gtk4-ui` feature, zero-animation layer-shell contract, and `sway-power-menu` adaptations.

Must still work:
  - Existing `--action`, `--key`, `--list-actions`, `--socket`, `--config`, `--dry-run` CLI modes and all existing `actions` / `toggle_socket` / `OsdEnvelope` unit tests.
  - Both default (`gtk4-ui`) and `--no-default-features` builds pass `cargo clippy --all-targets -- -D warnings`.
  - `rktb --path . audit --strict` exits `0`.

Drops: none

Tests:
  - `menu_layout_and_key_disposition_tests`: verifies `build_menu_items` with `full_power_menu_command = None` (5 actions + 1 separator) and `Some(...)` (6 actions + 2 separators), verifies `MIN_MENU_WIDTH_PX == 230` and `MAX_MENU_WIDTH_PX == 360`, verifies `POWER_MENU_CSS` contains `transition: none` and `animation: none` and zero `sway`/`COSMIC` strings, verifies `handle_menu_key(MenuKey::Escape) == MenuDisposition::Close`, verifies `should_close_on_focus_loss` respects the 200ms grace period, and verifies `format_menu_dry_run_summary` handles a long custom toggle path cleanly.
  - `parse_menu_cli_flags_and_dry_run_summary`: verifies `--menu`, `--menu --toggle-socket /tmp/test.sock --dry-run`, and mutual exclusion with `--action`/`--key` in `main.rs`.

[POST_GATE]
rktb --path . audit --strict && (cd components/power-session && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn build_menu_items' components/power-session/src/ui.rs && grep -qE 'pub fn run_power_menu' components/power-session/src/ui.rs && grep -qE 'fn menu_layout_and_key_disposition_tests' components/power-session/src/ui.rs && grep -qE 'fn parse_menu_cli_flags_and_dry_run_summary' components/power-session/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3R: Integrate `display-wallpaper` (`wlr-layer-shell` Background & Multi-Aspect Output Profiles)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3R: Implement `display-wallpaper` declarative config, multi-aspect `outputs.toml` profile template aligned with `tycho-compositor::output_config::OutputProfileConfig`, `tycho-wallpaper-daemon` (`wlr-layer-shell` background layer), systemd user unit, README, and `--self-test` verifier (`FEAT-0007`, `TASK-0011`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/display-wallpaper/README.md (NEW)
  - components/display-wallpaper/config/display-wallpaper.conf (NEW)
  - components/display-wallpaper/config/outputs.toml (NEW)
  - components/display-wallpaper/systemd/tycho-wallpaper.service (NEW)
  - components/display-wallpaper/bin/tycho-wallpaper-daemon (NEW)
  - components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:63,98,116 (display-wallpaper role, zwlr_layer_shell_v1 background layer, zero animations)
  - .rocket/components/display-wallpaper.toml:1-35 (component metadata and FEAT-0007/TASK-0011)
  - components/tycho-compositor/src/output_config.rs:14-64 (OutputProfileConfig fields: connector, physical_px, refresh_mhz, scale, position)
  - components/session-entry/systemd/tycho-session.target:1-5 (session target binding convention)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) or `eval` in any script. Do NOT hardcode `/home/...`, `swaymsg`, or `COSMIC` commands. Do not modify `.rocket/*`, `.tracker/*`, `components/display-wallpaper/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver declarative multi-aspect HiDPI output profile templates (`32:9`, `21:9`, `16:9`/`16:10`) and a zero-animation `wlr-layer-shell` background wallpaper daemon slot (`swaybg` default, swappable via config) bound cleanly to `tycho-session.target`, verified offline by `--self-test`.

Contract & Behavior:
  1. **Declarative wallpaper configuration (`components/display-wallpaper/config/display-wallpaper.conf`):**
     - Install target documented in header comments: `/etc/tycho/display-wallpaper.conf` (overridable by `$XDG_CONFIG_HOME/tycho/display-wallpaper.conf`, `~/.config/tycho/display-wallpaper.conf`, `TYCHO_DISPLAY_WALLPAPER_CONFIG`, and explicit env vars).
     - Defines defaults:
       - `TYCHO_WALLPAPER_BIN="swaybg"`
       - `TYCHO_WALLPAPER_OUTPUT="*"`
       - `TYCHO_WALLPAPER_MODE="fill"` (allowed: `stretch` | `fill` | `fit` | `center` | `tile` | `solid_color`)
       - `TYCHO_WALLPAPER_COLOR="#1a1d24"` (6-digit hex `^#[0-9A-Fa-f]{6}$`)
       - `TYCHO_WALLPAPER_IMAGE=""` (empty defaults to solid color; when set, must be a readable file in live mode)
       - `TYCHO_OUTPUT_PROFILES_FILE="/etc/tycho/outputs.toml"`
  2. **Multi-aspect HiDPI output profile template (`components/display-wallpaper/config/outputs.toml`):**
     - Install target documented in header comments: `/etc/tycho/outputs.toml` (user overrides via `~/.config/tycho/outputs.toml` / `tycho-control` `user.d/`).
     - Defines canonical commented/active `[[outputs]]` examples matching `tycho-compositor::output_config::OutputProfileConfig` (`connector`, `physical_px`, `refresh_mhz`, `scale`, optional `position`) covering all three Project-Tycho aspect profiles: `32:9` (`5120x1440` primary), `21:9` (`3440x1440`), and `16:9` (`2560x1440` / `1920x1080`).
  3. **Wallpaper daemon launcher (`components/display-wallpaper/bin/tycho-wallpaper-daemon`, executable `chmod +x`):**
     - Supports `--dry-run`, `--help`/`-h`, and rejects unknown flags with exit `2`.
     - Parses `KEY=VALUE` config lines safely (allowlisted keys only; no `eval` or arbitrary `source`).
     - Validates `TYCHO_WALLPAPER_MODE` against `stretch|fill|fit|center|tile|solid_color`, `TYCHO_WALLPAPER_COLOR` against `^#[0-9A-Fa-f]{6}$`, and non-empty `TYCHO_WALLPAPER_BIN` and `TYCHO_WALLPAPER_OUTPUT`, exiting `2` on invalid values.
     - Resolves `swaybg`-compatible argv:
       - If `TYCHO_WALLPAPER_IMAGE` is empty or `TYCHO_WALLPAPER_MODE == "solid_color"`: `("$TYCHO_WALLPAPER_BIN" -o "$TYCHO_WALLPAPER_OUTPUT" -c "$TYCHO_WALLPAPER_COLOR")`.
       - Otherwise: `("$TYCHO_WALLPAPER_BIN" -o "$TYCHO_WALLPAPER_OUTPUT" -i "$TYCHO_WALLPAPER_IMAGE" -m "$TYCHO_WALLPAPER_MODE" -c "$TYCHO_WALLPAPER_COLOR")`.
     - In `--dry-run` mode: prints `wallpaper_cmd=<resolved argv>` and `output_profiles=<TYCHO_OUTPUT_PROFILES_FILE>` and exits `0` without spawning or checking live display sockets.
     - In live mode: if an image path is used (`TYCHO_WALLPAPER_IMAGE` non-empty and mode != `solid_color`) and the image file is missing or unreadable, print a clear error to stderr and exit `1`; verify `"$TYCHO_WALLPAPER_BIN"` is executable/found (exit `1` with stderr if missing); then replace the shell via `exec "${WALLPAPER_ARGV[@]}"`.
  4. **Systemd user service (`components/display-wallpaper/systemd/tycho-wallpaper.service`):**
     - `[Unit]` with `Description=Project-Tycho Wayland Background Wallpaper Daemon`, `PartOf=tycho-session.target`, `After=tycho-session.target`.
     - `[Service]` with `Type=simple`, `ExecStart=/usr/bin/tycho-wallpaper-daemon`, `Restart=on-failure`, `RestartSec=2`.
     - `[Install]` with `WantedBy=tycho-session.target`.
  5. **Self-test verifier (`components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh`, executable `chmod +x`) & `components/display-wallpaper/README.md`:**
     - `--self-test` validates `display-wallpaper.conf`, `outputs.toml` (including `32:9` `5120`, `21:9` `3440`, `16:9` `1920`/`2560`, `physical_px`, `refresh_mhz`, `scale`), `tycho-wallpaper.service`, `bash -n` and zero-eval/zero-python checks, `--dry-run` in solid-color and image modes, exit `2` on invalid mode/hex color/unknown flag, exit `1` on missing image file or missing wallpaper binary, and live mock `swaybg` `exec` argv capture (including image paths containing spaces).
     - `README.md` documents `wlr-layer-shell` background layer, multi-aspect `outputs.toml` schema alignment with `tycho-compositor`, slot overrides, install paths, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - No other component directories are modified.

Drops: none

Tests:
  - `display_wallpaper_self_test`: run `components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh --self-test` -> exits `0`, verifying configs, `outputs.toml`, systemd unit, `--dry-run`, invalid input exit `2`, missing image/binary exit `1`, and mock `swaybg` `exec` argv with spaced paths.

[POST_GATE]
rktb --path . audit --strict && components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh --self-test && grep -qE '^PartOf=tycho-session\.target$' components/display-wallpaper/systemd/tycho-wallpaper.service && grep -qE '5120' components/display-wallpaper/config/outputs.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3S: Integrate `input-config` (Declarative XKB, Repeat Rate, `libinput`, and Optional `fcitx5` IME)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3S: Implement `input-config` declarative configuration (`input.conf`), `tycho-input-apply` validator/env-propagator/optional non-blocking `fcitx5` launcher, systemd user unit, README, and `--self-test` verifier (`FEAT-0009`, `TASK-0019`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/input-config/README.md (NEW)
  - components/input-config/config/input.conf (NEW)
  - components/input-config/systemd/tycho-input.service (NEW)
  - components/input-config/bin/tycho-input-apply (NEW)
  - components/input-config/bin/tycho-input-verify.sh (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:64,90,114 (input-config role: XKB, repeat rate, libinput accel/sensitivity, optional fcitx5 IME)
  - .rocket/components/input-config.toml:1-39 (component metadata and FEAT-0009/TASK-0019)
  - components/session-entry/systemd/tycho-session.target:1-5 (session target binding convention)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) or `eval` in any script. Do NOT hardcode `/home/...`, `swaymsg`, or `COSMIC` commands. Do not modify `.rocket/*`, `.tracker/*`, `components/input-config/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide a single declarative input configuration contract for XKB layout/variant/options, keyboard repeat timing, `libinput` pointer/touchpad parameters, and optional `fcitx5` Wayland IME activation, propagating validated session environment variables cleanly to `systemd --user` and D-Bus.

Contract & Behavior:
  1. **Declarative configuration (`components/input-config/config/input.conf`):**
     - Install target documented in header comments: `/etc/tycho/input.conf` (overridable by `$XDG_CONFIG_HOME/tycho/input.conf`, `~/.config/tycho/input.conf`, `TYCHO_INPUT_CONFIG`, and explicit env vars).
     - Defines defaults:
       - `TYCHO_XKB_RULES="evdev"`
       - `TYCHO_XKB_MODEL="pc105"`
       - `TYCHO_XKB_LAYOUT="us"`
       - `TYCHO_XKB_VARIANT=""`
       - `TYCHO_XKB_OPTIONS=""`
       - `TYCHO_KB_REPEAT_DELAY_MS="300"`
       - `TYCHO_KB_REPEAT_RATE="30"`
       - `TYCHO_POINTER_ACCEL_PROFILE="flat"` (`flat` | `adaptive`)
       - `TYCHO_POINTER_ACCEL_SPEED="0.0"` (decimal in `[-1.0, 1.0]`)
       - `TYCHO_POINTER_NATURAL_SCROLL="0"` (`0` | `1`)
       - `TYCHO_TOUCHPAD_TAP_TO_CLICK="1"` (`0` | `1`)
       - `TYCHO_IME_ENABLE="0"` (`0` | `1`)
       - `TYCHO_IME_BACKEND="fcitx5"` (`fcitx5` | `none`)
  2. **Input session applier (`components/input-config/bin/tycho-input-apply`, executable `chmod +x`):**
     - Supports `--dry-run`, `--no-systemd`, `--print-env`, `--help`/`-h`, and rejects unknown flags with exit `2`.
     - Parses allowlisted `KEY=VALUE` lines safely (no `eval` or arbitrary `source`).
     - Strictly validates inputs (exiting `2` with actionable stderr on invalid values):
       - `TYCHO_XKB_LAYOUT` non-empty;
       - `TYCHO_KB_REPEAT_DELAY_MS` and `TYCHO_KB_REPEAT_RATE` positive integers (`^[1-9][0-9]*$`);
       - `TYCHO_POINTER_ACCEL_PROFILE` in `flat|adaptive`;
       - `TYCHO_POINTER_ACCEL_SPEED` finite decimal matching `^-?[0-9]+(\.[0-9]+)?$` within `-1.0 <= v <= 1.0` (verified with `awk`, zero Python);
       - `TYCHO_POINTER_NATURAL_SCROLL`, `TYCHO_TOUCHPAD_TAP_TO_CLICK`, and `TYCHO_IME_ENABLE` in `0|1`;
       - `TYCHO_IME_BACKEND` in `fcitx5|none`.
     - Builds exported session environment variables:
       - Always sets `XKB_DEFAULT_RULES`, `XKB_DEFAULT_MODEL`, `XKB_DEFAULT_LAYOUT` (and `XKB_DEFAULT_VARIANT` / `XKB_DEFAULT_OPTIONS` when non-empty).
       - Always sets `TYCHO_KB_REPEAT_DELAY_MS`, `TYCHO_KB_REPEAT_RATE`, `TYCHO_POINTER_ACCEL_PROFILE`, `TYCHO_POINTER_ACCEL_SPEED`, `TYCHO_POINTER_NATURAL_SCROLL`, `TYCHO_TOUCHPAD_TAP_TO_CLICK`.
       - When `TYCHO_IME_ENABLE=1` and `TYCHO_IME_BACKEND=fcitx5`: also sets `QT_IM_MODULE=fcitx`, `XMODIFIERS=@im=fcitx`, `SDL_IM_MODULE=fcitx` (documenting Wayland GTK 4 native `zwp_text_input_v3` rather than forcing `GTK_IM_MODULE`).
     - In `--dry-run` mode: prints resolved `KEY=VALUE` lines and `ime_cmd=<cmd or none>` and exits `0` without launching IME daemons or calling `systemctl`/`dbus-update-activation-environment`.
     - In live mode:
       - Unless `--no-systemd` or `TYCHO_INPUT_NO_SYSTEMD=1`, propagates exported keys via `${TYCHO_SYSTEMCTL_BIN:-systemctl} --user import-environment <KEYS...>` and `${TYCHO_DBUS_UPDATE_BIN:-dbus-update-activation-environment} --systemd <KEY=VAL...>`.
       - When `TYCHO_IME_ENABLE=1` and `TYCHO_IME_BACKEND=fcitx5`: verifies `${TYCHO_FCITX5_BIN:-fcitx5}` is executable/resolvable (exit `1` with clear stderr if missing), spawns `"$FCITX5_BIN" -d </dev/null >/dev/null 2>&1 &`, performs a bounded startup check (`0.1s`, propagating non-zero early exit without hanging `Type=oneshot` or stdout capture).
       - When `--print-env` is given, prints each resolved `KEY=VALUE` line to stdout.
  3. **Systemd user service (`components/input-config/systemd/tycho-input.service`):**
     - `[Unit]` with `Description=Project-Tycho Input & Keymap Configuration Init`, `PartOf=tycho-session.target`, `After=tycho-session.target`.
     - `[Service]` with `Type=oneshot`, `RemainAfterExit=yes`, `ExecStart=/usr/bin/tycho-input-apply`.
     - `[Install]` with `WantedBy=tycho-session.target`.
  4. **Self-test verifier (`components/input-config/bin/tycho-input-verify.sh`, executable `chmod +x`) & `components/input-config/README.md`:**
     - `--self-test` validates `input.conf`, `tycho-input.service`, `bash -n`, zero-eval/zero-python checks, `--dry-run` (default IME off and IME on), exit `2` for out-of-range `TYCHO_POINTER_ACCEL_SPEED` (`1.5`, `-1.5`), invalid profile, invalid repeat rate (`0`), and unknown flag, mock `systemctl`/`dbus-update-activation-environment` live propagation, and foreground-blocking mock `fcitx5` non-blocking activation (`< 3s`) plus missing `fcitx5` exit `1`.
     - `README.md` documents XKB, `libinput`, optional `fcitx5` Wayland IME behavior, `tycho-control` config integration, install paths, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - No other component directories are modified.

Drops: none

Tests:
  - `input_config_self_test`: run `components/input-config/bin/tycho-input-verify.sh --self-test` -> exits `0`, verifying config/service invariants, validation rejections, env propagation, and non-blocking `fcitx5` activation + missing-binary error.

[POST_GATE]
rktb --path . audit --strict && components/input-config/bin/tycho-input-verify.sh --self-test && grep -qE '^PartOf=tycho-session\.target$' components/input-config/systemd/tycho-input.service && grep -qE '^TYCHO_POINTER_ACCEL_PROFILE="flat"$' components/input-config/config/input.conf

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3T: Integrate `desktop-compat` (XWayland DPI/GLAMOR, Dark-Mode/Cursor/Font Stack & `xdg-mime` Defaults)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3T: Implement `desktop-compat` declarative config, `tycho-mimeapps.list`, `60-tycho-fonts.conf`, `tycho-desktop-compat-init` session env & portal settings applier, systemd user unit, README, and `--self-test` verifier (`FEAT-0004`, `FEAT-0005`, `TASK-0018`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/desktop-compat/README.md (NEW)
  - components/desktop-compat/config/desktop-compat.conf (NEW)
  - components/desktop-compat/config/tycho-mimeapps.list (NEW)
  - components/desktop-compat/config/60-tycho-fonts.conf (NEW)
  - components/desktop-compat/systemd/tycho-desktop-compat.service (NEW)
  - components/desktop-compat/bin/tycho-desktop-compat-init (NEW)
  - components/desktop-compat/bin/tycho-desktop-compat-verify.sh (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:65,91,104 (desktop-compat role: XWayland + GLAMOR, cursor/GTK/Qt dark-mode, zero animations, fonts, xdg-mime)
  - .rocket/components/desktop-compat.toml:1-52 (component metadata and FEAT-0004/FEAT-0005/TASK-0018)
  - components/session-entry/systemd/tycho-session.target:1-5 (session target binding convention)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT use Python (`python`/`python3`) or `eval` in any script. Do NOT hardcode `/home/...`, `sway`, or `COSMIC` app IDs/paths. Do not modify `.rocket/*`, `.tracker/*`, `components/desktop-compat/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide unified graphical and gaming compatibility across Wayland-native GTK/Qt/SDL/Electron/Firefox apps and optional XWayland + GLAMOR clients (`Steam`/`Proton`/legacy X11), enforcing Tycho's dark-mode preference, zero-animation GTK setting, cursor sizing, fontconfig fallbacks, and `XDG_CURRENT_DESKTOP=Tycho` MIME defaults.

Contract & Behavior:
  1. **Declarative configuration (`components/desktop-compat/config/desktop-compat.conf`):**
     - Install target documented in header comments: `/etc/tycho/desktop-compat.conf` (overridable by `$XDG_CONFIG_HOME/tycho/desktop-compat.conf`, `~/.config/tycho/desktop-compat.conf`, `TYCHO_DESKTOP_COMPAT_CONFIG`, and explicit env vars).
     - Defines defaults:
       - `TYCHO_XWAYLAND_ENABLE="1"` (`0` | `1`)
       - `TYCHO_XWAYLAND_DPI="96"` (positive integer; `96` at 1x, `192` at 2x)
       - `TYCHO_CURSOR_THEME="Adwaita"`
       - `TYCHO_CURSOR_SIZE="24"` (positive integer)
       - `TYCHO_COLOR_SCHEME="prefer-dark"` (`prefer-dark` | `prefer-light` | `default`)
       - `TYCHO_GTK_THEME="Adwaita-dark"`
       - `TYCHO_QT_QPA_PLATFORMTHEME="gtk3"`
       - `TYCHO_ENABLE_ANIMATIONS="0"` (`0` | `1`)
  2. **Desktop-scoped MIME defaults (`components/desktop-compat/config/tycho-mimeapps.list`):**
     - Install target documented in header comments: `/etc/xdg/tycho-mimeapps.list` (automatically matched by `xdg-mime` / GLib / Qt when `XDG_CURRENT_DESKTOP=Tycho`; user overrides live in `~/.config/mimeapps.list`).
     - Contains `[Default Applications]` with clean, slot-overridable standard XDG `.desktop` entries for `text/html`, `x-scheme-handler/http`, `x-scheme-handler/https`, `inode/directory`, `application/pdf`, `image/png`, `image/jpeg`, and `text/plain` (zero hardcoded user paths or Sway/COSMIC IDs).
  3. **Fontconfig defaults (`components/desktop-compat/config/60-tycho-fonts.conf`):**
     - Install target documented in header comments: `/etc/fonts/conf.d/60-tycho-fonts.conf`.
     - Valid XML `<fontconfig>` snippet defining clean `sans-serif`, `serif`, and `monospace` `<alias>` preference stacks (`Noto Sans`/`DejaVu Sans`, `Noto Serif`/`DejaVu Serif`, `JetBrains Mono`/`DejaVu Sans Mono`) and crisp RGB/slight hinting defaults.
  4. **Compatibility initializer (`components/desktop-compat/bin/tycho-desktop-compat-init`, executable `chmod +x`):**
     - Supports `--dry-run`, `--no-systemd`, `--no-gsettings`, `--print-env`, `--help`/`-h`, and rejects unknown flags with exit `2`.
     - Parses allowlisted `KEY=VALUE` lines safely (no `eval` or arbitrary `source`).
     - Validates `TYCHO_XWAYLAND_ENABLE` and `TYCHO_ENABLE_ANIMATIONS` in `0|1`, `TYCHO_XWAYLAND_DPI` and `TYCHO_CURSOR_SIZE` as positive integers (`^[1-9][0-9]*$`), `TYCHO_COLOR_SCHEME` in `prefer-dark|prefer-light|default`, and non-empty `TYCHO_CURSOR_THEME`, exiting `2` on invalid values.
     - Computes exported toolkit/Wayland/XWayland environment variables:
       - `XCURSOR_THEME`, `XCURSOR_SIZE`
       - `QT_QPA_PLATFORM=wayland;xcb` (and `QT_QPA_PLATFORMTHEME` when non-empty)
       - `SDL_VIDEODRIVER=wayland`, `MOZ_ENABLE_WAYLAND=1`, `ELECTRON_OZONE_PLATFORM_HINT=auto`
       - `GTK_THEME` (when `TYCHO_GTK_THEME` is non-empty)
       - `TYCHO_XWAYLAND_ENABLE`, `TYCHO_XWAYLAND_DPI`
     - In `--dry-run` mode: prints resolved `KEY=VALUE` lines and planned `gsettings` commands (when `--no-gsettings` is not set) and exits `0` without calling `gsettings`, `systemctl`, or `dbus-update-activation-environment`.
     - In live mode:
       - Unless `--no-gsettings` or `TYCHO_DESKTOP_COMPAT_NO_GSETTINGS=1`: if `${TYCHO_GSETTINGS_BIN:-gsettings}` is executable/resolvable, applies `org.gnome.desktop.interface` keys `color-scheme`, `cursor-theme`, `cursor-size`, `gtk-theme` (if non-empty), and `enable-animations` (`false` when `TYCHO_ENABLE_ANIMATIONS=0`, `true` when `1`).
       - Unless `--no-systemd` or `TYCHO_DESKTOP_COMPAT_NO_SYSTEMD=1`: propagates exported keys via `${TYCHO_SYSTEMCTL_BIN:-systemctl} --user import-environment <KEYS...>` and `${TYCHO_DBUS_UPDATE_BIN:-dbus-update-activation-environment} --systemd <KEY=VAL...>`.
       - When `--print-env` is given, prints each resolved `KEY=VALUE` line to stdout.
  5. **Systemd user service (`components/desktop-compat/systemd/tycho-desktop-compat.service`):**
     - `[Unit]` with `Description=Project-Tycho XWayland, Theming & MIME Compatibility Init`, `PartOf=tycho-session.target`, `After=tycho-session.target`.
     - `[Service]` with `Type=oneshot`, `RemainAfterExit=yes`, `ExecStart=/usr/bin/tycho-desktop-compat-init`.
     - `[Install]` with `WantedBy=tycho-session.target`.
  6. **Self-test verifier (`components/desktop-compat/bin/tycho-desktop-compat-verify.sh`, executable `chmod +x`) & `components/desktop-compat/README.md`:**
     - `--self-test` validates `desktop-compat.conf`, `tycho-mimeapps.list`, `60-tycho-fonts.conf` (structural XML checks plus `xmllint --noout` if installed), `tycho-desktop-compat.service`, `bash -n`, zero-eval/zero-python checks, `--dry-run`, exit `2` on invalid color scheme/DPI/cursor size/unknown flag, and live mock `gsettings` + `systemctl` + `dbus-update-activation-environment` invocations verifying `color-scheme prefer-dark`, `enable-animations false`, `XCURSOR_SIZE=24`, and `QT_QPA_PLATFORM=wayland;xcb`.
     - `README.md` documents XWayland + GLAMOR (`tycho-compositor --xwayland`), HiDPI `Xft/DPI`, GTK/Qt/SDL/Electron Wayland env vars, dark-mode & zero-animation portal settings, fontconfig, `tycho-mimeapps.list`, install paths, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - No other component directories are modified.

Drops: none

Tests:
  - `desktop_compat_self_test`: run `components/desktop-compat/bin/tycho-desktop-compat-verify.sh --self-test` -> exits `0`, verifying configs, MIME list, fontconfig XML, systemd unit, `--dry-run`, validation rejections, and mock `gsettings`/`systemctl`/`dbus-update-activation-environment` calls.

[POST_GATE]
rktb --path . audit --strict && components/desktop-compat/bin/tycho-desktop-compat-verify.sh --self-test && grep -qE '^PartOf=tycho-session\.target$' components/desktop-compat/systemd/tycho-desktop-compat.service && grep -qE '^\[Default Applications\]$' components/desktop-compat/config/tycho-mimeapps.list && grep -qE '<fontconfig>' components/desktop-compat/config/60-tycho-fonts.conf

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 3U: Fix `session-entry` Zombie Process Detection (`BUG-0065`) & `keyring-secrets` Missing `ssh-add` Guard (`BUG-0066`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3U: Reject Linux zombie/dead processes via `/proc/{pid}/stat` in `session-entry` `is_process_alive` (`BUG-0065`) and restrict `keyring-secrets` fallback `ssh-agent` unlink/respawn strictly to `ssh-add` exit `2` (`BUG-0066`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/session-entry/src/ipc.rs
  - components/keyring-secrets/bin/tycho-keyring-init
  - components/keyring-secrets/bin/tycho-keyring-verify.sh
READ_ONLY_REFS:
  - components/session-entry/src/ipc.rs:134-158 (is_process_alive)
  - components/session-entry/src/ipc.rs:710-722 (is_process_alive_validates_self_zero_and_exited_child)
  - components/keyring-secrets/bin/tycho-keyring-init:210-245 (ensure_fallback_ssh_agent)
  - components/keyring-secrets/bin/tycho-keyring-verify.sh:372-493 (fallback ssh-agent tests)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.rocket/*`, `.tracker/*`, `.orrery/*`, `.phased/*`, or any `Cargo.toml`/`Cargo.lock`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Ensure `tycho-session wait-ready --pid` fails fast with `CompositorExited` even when an exited compositor child has not yet been reaped by its parent (Linux zombie state `'Z'`/`'X'`), and ensure `tycho-keyring-init` never deletes a live fallback `ssh-agent` socket when `ssh-add` is absent (`127`) or non-executable (`126`).

Contract & Behavior:
  1. `components/session-entry/src/ipc.rs` (`BUG-0065`):
     - Add `pub(crate) fn parse_proc_stat_state(stat_contents: &str) -> Option<char>`: locates the **last** `')'` in `stat_contents` (so process `comm` names containing spaces or nested parentheses parse accurately), trims leading ASCII whitespace after `')'`, and returns the first character as the kernel process state byte (or `None` if malformed/empty).
     - Update `pub fn is_process_alive(pid: u32) -> Result<(), String>`:
       - Keep existing `pid == 0`, `pid_t` conversion, and `libc::kill(raw_pid, 0)` behavior (`ESRCH` -> `Err(...)`).
       - On `#[cfg(target_os = "linux")]`, after `kill(raw_pid, 0) == 0` or `EPERM`, read `/proc/{pid}/stat`:
         - On `Ok(contents)`: if `parse_proc_stat_state(&contents)` is `Some('Z') | Some('X')`, return `Err(format!("process {pid} is no longer running (state {state})"))`.
         - On `Err(err)` with `ErrorKind::NotFound`: return `Err(format!("process {pid} is no longer running"))`.
         - On any other `/proc` read error (e.g., `PermissionDenied` under `hidepid` or missing `/proc`), fall back to the `kill(raw_pid, 0)` result (`Ok(())`).
  2. `components/keyring-secrets/bin/tycho-keyring-init` (`BUG-0066`):
     - In `ensure_fallback_ssh_agent`, when `[[ -S "$fallback_sock" ]]`:
       - Probe via `SSH_AUTH_SOCK="$fallback_sock" "$SSH_ADD_BIN" -l >/dev/null 2>&1 || probe_rc=$?`.
       - If `probe_rc == 0` or `probe_rc == 1`: reuse `$fallback_sock` without unlinking or respawning.
       - If `probe_rc == 2`: stale/unreachable agent socket — unlink `rm -f -- "$fallback_sock"` and spawn `"$SSH_AGENT_BIN" -a "$fallback_sock" >/dev/null`.
       - For any other non-zero exit code (specifically `126` non-executable or `127` missing `$SSH_ADD_BIN`): **do NOT unlink `$fallback_sock` and do NOT spawn `$SSH_AGENT_BIN`**; print a stderr warning containing `preserving existing fallback ssh-agent socket` (naming `$SSH_ADD_BIN` and `$probe_rc`), and keep `export SSH_AUTH_SOCK="$fallback_sock"`.
     - Preserve existing symlink and non-socket regular-file refusal (exit `1` without unlinking) and zero-`eval` / zero-`python` invariants.
  3. `components/keyring-secrets/bin/tycho-keyring-verify.sh`:
     - Extend step `[8/8]` with sub-test `(f)` covering both missing (`exit 127`) and non-executable (`chmod 0644`, `exit 126`) `TYCHO_SSH_ADD_BIN` against an existing fallback Unix socket: verify `tycho-keyring-init --no-systemd --print-env` succeeds, emits the `preserving existing fallback ssh-agent socket` warning on stderr, leaves the original socket inode intact (`stat -c '%i'`), does **not** invoke `$TYCHO_SSH_AGENT_BIN`, and outputs `SSH_AUTH_SOCK=<fallback_sock>`.

Must still work:
  - Existing `session-entry` IPC, `SO_PEERCRED`, `wait-ready --pid`, and `tycho-session` tests continue passing unchanged.
  - Existing `tycho-keyring-verify.sh --self-test` checks (stale socket respawn on `ssh-add` exit `2`, live socket reuse on exit `0`/`1`, symlink/file refusal, `oo7-daemon` non-blocking launch) continue passing.

Drops: none

Tests:
  - `parse_proc_stat_state_handles_spaces_and_parentheses_in_comm` (`components/session-entry/src/ipc.rs`): parses `"1234 (my (app) 1) Z 1000 1234"` -> `Some('Z')`, `"42 (tycho) S 1"` -> `Some('S')`, `"99 (dead) X 1"` -> `Some('X')`, and `"malformed"` -> `None`.
  - `is_process_alive_rejects_unreaped_zombie_child` (`components/session-entry/src/ipc.rs`): spawns `true` without calling `child.wait()`, polls until `/proc/{pid}/stat` enters state `'Z'`, verifies `is_process_alive(pid).is_err()`, verifies `wait_for_compositor_ready_for_pid` against a missing socket path with `1500ms` timeout fails fast (`< 1000ms`) with `IpcClientError::CompositorExited(_)`, then reaps the child via `child.wait()`.
  - `keyring_secrets_missing_and_nonexec_ssh_add_preserve_socket` (`components/keyring-secrets/bin/tycho-keyring-verify.sh --self-test`): runs sub-test `(f)` with missing and `0644` `TYCHO_SSH_ADD_BIN` -> exits `0`, socket inode unchanged, mock `ssh-agent` never invoked, stderr warns `preserving existing fallback ssh-agent socket`.

[POST_GATE]
rktb --path . audit --strict && (cd components/session-entry && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && bash -n components/keyring-secrets/bin/tycho-keyring-init && bash -n components/keyring-secrets/bin/tycho-keyring-verify.sh && components/keyring-secrets/bin/tycho-keyring-verify.sh --self-test && grep -qE 'fn parse_proc_stat_state' components/session-entry/src/ipc.rs && grep -qE 'fn is_process_alive_rejects_unreaped_zombie_child' components/session-entry/src/ipc.rs && grep -qE 'preserving existing fallback ssh-agent socket' components/keyring-secrets/bin/tycho-keyring-init

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3V: Fix `power-session` GTK 4 Lifecycle (`BUG-0067`, `BUG-0068`) & Add Power Profiles (`D9`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 3V: Fix `power-session` GTK 4 `connect_destroy` (`BUG-0067`) and post-dismissal action dispatch (`BUG-0068`), and add Performance / Balanced / Power-Saver profile switching (`powerprofilesctl` + ACPI `platform_profile` sysfs fallback, `OsdEvent::PowerProfile`, `--profile`) per D9.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/power-session/src/lib.rs
  - components/power-session/src/actions.rs
  - components/power-session/src/ui.rs
  - components/power-session/src/main.rs
  - components/power-session/README.md
READ_ONLY_REFS:
  - components/power-session/Cargo.toml:1-25 (gtk4-ui default feature & no-default-features)
  - components/power-session/src/lib.rs:23-143 (OsdEvent, PowerError, PowerSessionConfig)
  - components/power-session/src/actions.rs:23-490 (PowerAction, HardwareKey, ActionRunner, PowerDispatcher)
  - components/power-session/src/ui.rs:195-441 (run_power_menu)
  - components/power-session/src/main.rs:14-286 (CLI parsing and dispatch)
  - docs/DE_ARCHITECTURE.md:31,63 (D9 Performance/Balanced/Power-Saver profiles)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not add new Cargo dependencies (`Cargo.toml` and `Cargo.lock` must remain unchanged). Do not modify `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.rocket/*`, `.tracker/*`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Eliminate lingering `tycho-power-session --menu` processes on compositor `zwlr_layer_surface_v1.closed`, dismiss the exclusive-keyboard popup before executing blocking power actions (`Suspend`/`Lock`/`Reboot`/`Shutdown`), and provide a tested, toolkit-agnostic Performance / Balanced / Power-Saver profile controller (`--profile` CLI + `HardwareKey::PowerProfileCycle` OSD event) ready for `tycho-control`, `bar`, and `osd`.

Contract & Behavior:
  1. `components/power-session/src/ui.rs` (`BUG-0067` & `BUG-0068`):
     - Export toolkit-independent helper `pub fn run_deferred_menu_action<R: ActionRunner>(selected: Option<PowerAction>, dispatcher: &mut PowerDispatcher<R>, compositor_socket: Option<&Path>) -> Result<(), PowerError>`: when `selected` is `Some(action)`, executes `dispatcher.execute_action(action, compositor_socket)`; when `None`, returns `Ok(())` without invoking `dispatcher`.
     - In `run_power_menu` (`#[cfg(feature = "gtk4-ui")]`):
       - Attach `window.connect_destroy(...)` in addition to `window.connect_close_request(...)`, calling `clear_active_window()` and quitting `main_loop` idempotently (`if main_loop.is_running() { main_loop.quit(); }`) so compositor-initiated `zwlr_layer_surface_v1.closed` teardown always exits `main_loop.run()`.
       - In `button.connect_clicked`, do **not** run `PowerDispatcher::execute_action` synchronously while the window is open. Instead, store the parsed `PowerAction` in a shared `Rc<Cell<Option<PowerAction>>>` (only recording if currently `None`) and immediately call `win.close()`.
       - After `main_loop.run()` returns, clear `ACTIVE_WINDOW`, drop the GTK window / toggle guard so the popup surface and toggle socket are released, and then execute the captured action via `run_deferred_menu_action` (using `MenuDryRunRunner` when `dry_run` is true and `SystemActionRunner` otherwise), returning its `Result<(), PowerError>`.
  2. `components/power-session/src/actions.rs` & `components/power-session/src/lib.rs` (`D9` Power Profiles):
     - Define and re-export from `lib.rs`:
       - `pub const POWER_PROFILE_CONTRACT_VERSION: u32 = 1;`
       - `pub enum PowerProfile { Performance, Balanced, PowerSaver }` (`#[serde(rename_all = "kebab-case")]`, `Debug, Clone, Copy, PartialEq, Eq, Hash`) with:
         - `pub const ALL: [Self; 3]` (`[Self::Performance, Self::Balanced, Self::PowerSaver]`)
         - `pub const fn as_id(self) -> &'static str` (`"performance"`, `"balanced"`, `"power-saver"`)
         - `pub const fn label(self) -> &'static str` (`"Performance"`, `"Balanced"`, `"Power Saver"`)
         - `pub const fn as_sysfs_name(self) -> &'static str` (`"performance"`, `"balanced"`, `"low-power"`)
         - `pub const fn next(self) -> Self` (`Performance -> Balanced -> PowerSaver -> Performance`)
         - `FromStr` accepting `"performance"`, `"balanced"`, `"power-saver"`, and kernel sysfs alias `"low-power"` (`PowerSaver`).
       - `pub enum PowerProfileBackendKind { Auto, PowerProfilesCtl, Sysfs }` (`#[serde(rename_all = "kebab-case")]`, default `Auto`).
       - `pub struct PowerProfileStatus { pub version: u32, pub profile: PowerProfile, pub backend: String, pub available: Vec<PowerProfile> }` (`Serialize, Deserialize`, `version = POWER_PROFILE_CONTRACT_VERSION`).
     - Extend `OsdEvent` with `PowerProfile { profile: PowerProfile }` (serializes as `{"kind":"power_profile","profile":"performance"|"balanced"|"power-saver"}`) and extend `HardwareKey` with `PowerProfileCycle` (`FromStr` `"power-profile-cycle"`).
     - Extend `PowerSessionConfig` (preserving `#[serde(default)]` backwards compatibility so existing TOML configs continue parsing unchanged):
       - `pub power_profile_backend: PowerProfileBackendKind` (default `PowerProfileBackendKind::Auto`)
       - `pub power_profiles_ctl_command: String` (default `"powerprofilesctl"`)
       - `pub platform_profile_sysfs_path: PathBuf` (default `PathBuf::from("/sys/firmware/acpi/platform_profile")`)
       - `pub platform_profile_choices_sysfs_path: PathBuf` (default `PathBuf::from("/sys/firmware/acpi/platform_profile_choices")`)
     - Add `PowerDispatcher<R>` methods:
       - `pub fn get_power_profile(&mut self) -> Result<PowerProfileStatus, PowerError>`:
         - `PowerProfilesCtl` (or `Auto` primary): runs `<power_profiles_ctl_command> get` and parses `PowerProfile`; best-effort queries `list` to populate `available` (defaulting to `PowerProfile::ALL` when unavailable); returns `backend = "power-profiles-daemon"`.
         - `Auto` fallback (when `powerprofilesctl` returns `CommandSpawn` or `CommandFailed`) or `Sysfs`: reads `platform_profile_sysfs_path` (trimmed) and parses `PowerProfile`; best-effort reads whitespace-separated tokens from `platform_profile_choices_sysfs_path` mapping known profiles (`low-power` -> `PowerSaver`, `balanced` -> `Balanced`, `performance` -> `Performance`); returns `backend = "sysfs"`.
       - `pub fn set_power_profile(&mut self, profile: PowerProfile) -> Result<PowerProfileStatus, PowerError>`:
         - `PowerProfilesCtl` (or `Auto` primary): runs `<power_profiles_ctl_command> set <profile.as_id()>`, then returns status (`backend = "power-profiles-daemon"`).
         - `Auto` fallback (on `powerprofilesctl` spawn/command failure) or `Sysfs`: writes `format!("{}\n", profile.as_sysfs_name())` to `platform_profile_sysfs_path` (verifying against `platform_profile_choices_sysfs_path` if readable, returning `PowerError::ParseOutput` if unsupported), then returns status (`backend = "sysfs"`).
       - `pub fn cycle_power_profile(&mut self) -> Result<PowerProfileStatus, PowerError>`: reads current profile via `get_power_profile()`, picks the next profile in `status.available` (wrapping around, falling back to `status.profile.next()` if `available` is empty), and applies it via `set_power_profile(...)`.
     - Wire `HardwareKey::PowerProfileCycle` in `PowerDispatcher::handle_key` to call `self.cycle_power_profile()` and emit `Ok(Some(OsdEvent::PowerProfile { profile: status.profile }))`.
  3. `components/power-session/src/main.rs` & `components/power-session/README.md`:
     - Add `--profile <get | set <performance|balanced|power-saver> | cycle>` CLI mode (mutually exclusive with `--action`, `--key`, `--menu`, `--list-actions`): prints single-line `PowerProfileStatus` JSON to stdout.
     - Support `--profile ... --dry-run` without touching host `powerprofilesctl` or `/sys/firmware/acpi/platform_profile` (logs `[dry-run]` to stderr and prints deterministic JSON status to stdout).
     - Update `--help` output and `components/power-session/README.md` to document `--profile`, `--key power-profile-cycle`, `OsdEvent::PowerProfile`, and the new TOML config fields.

Must still work:
  - Both default (`gtk4-ui`) and `--no-default-features` builds, clippy checks, and tests pass cleanly.
  - All existing `PowerAction`, `HardwareKey`, `ToggleGuard`, `build_menu_items`, `format_menu_dry_run_summary`, and `OsdEnvelope` contracts remain backward compatible.

Drops: none

Tests:
  - `deferred_menu_action_executes_only_when_selected` (`components/power-session/src/ui.rs`): invokes `run_deferred_menu_action(None, ...)` -> zero `MockRunner` calls; invokes `run_deferred_menu_action(Some(PowerAction::Suspend), ...)` -> executes `systemctl suspend` once; invokes `run_deferred_menu_action(Some(PowerAction::Logout), Some(sock))` -> calls `exit_compositor`.
  - `power_profile_ppd_and_sysfs_fallback_round_trip` (`components/power-session/src/actions.rs`): verifies `PowerProfile` parsing/cycling, `powerprofilesctl` `get`/`set`/`cycle` via `MockRunner`, `Auto` fallback to temp sysfs `platform_profile` + `platform_profile_choices` (`low-power` <-> `PowerSaver` mapping), and `HardwareKey::PowerProfileCycle` returning `OsdEvent::PowerProfile`.
  - `parse_profile_cli_flags` (`components/power-session/src/main.rs`): verifies `--profile get`, `--profile set performance`, `--profile set power-saver`, `--profile cycle --dry-run`, rejects unknown profile names, and rejects combining `--profile` with `--action`/`--menu`/`--key`.

[POST_GATE]
rktb --path . audit --strict && (cd components/power-session && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features) && grep -qE 'connect_destroy' components/power-session/src/ui.rs && grep -qE 'fn run_deferred_menu_action' components/power-session/src/ui.rs && grep -qE 'enum PowerProfile\b' components/power-session/src/actions.rs && grep -qE 'fn power_profile_ppd_and_sysfs_fallback_round_trip' components/power-session/src/actions.rs && grep -qE 'fn deferred_menu_action_executes_only_when_selected' components/power-session/src/ui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3W: Integrate `screenshot-capture` (`FEAT-0019`, `TASK-0016`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3W: Integrate `screenshot-capture` (`screenshot-capture.conf`, `tycho-capture` full/region/output/window screenshots via `grim`/`slurp` + `wl-copy` clipboard handoff & `wf-recorder` PipeWire screen recording lifecycle, README, and `--self-test` verifier) (`FEAT-0019`, `TASK-0016`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/screenshot-capture/README.md (NEW)
  - components/screenshot-capture/config/screenshot-capture.conf (NEW)
  - components/screenshot-capture/bin/tycho-capture (NEW)
  - components/screenshot-capture/bin/tycho-capture-verify.sh (NEW)
READ_ONLY_REFS:
  - components/screenshot-capture/nebulous.component.toml:1-22 (component metadata)
  - .rocket/components/screenshot-capture.toml:1-40 (FEAT-0019, TASK-0016)
  - components/display-wallpaper/bin/tycho-wallpaper-daemon:1-100 (safe config parser and binary check pattern)
  - components/clipboard/bin/tycho-clipboard-ctl:1-120 (clipboard handoff & CLI conventions)
  - docs/DE_ARCHITECTURE.md:72,110,133 (screenshot-capture contract)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-compositor/`, `components/clipboard/`, `components/portals-polkit/`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Zero Python invocations anywhere.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver the standalone `screenshot-capture` CLI and configuration supporting full-screen, region, output, and window screenshots over `zwlr_screencopy_manager_v1` (`grim`/`slurp`) with `clipboard` (`wl-copy`) handoff plus PipeWire-compatible screen recording (`wf-recorder`) start/stop/status lifecycle, verified offline via `--self-test`.

Contract & Behavior:
  1. `components/screenshot-capture/config/screenshot-capture.conf`:
     - Install path documented in header comments: `/etc/tycho/screenshot-capture.conf` (user override `${XDG_CONFIG_HOME:-~/.config}/tycho/screenshot-capture.conf`).
     - Declarative `KEY="VALUE"` defaults (slot-swappable):
       - `TYCHO_SCREENSHOT_BIN="grim"`
       - `TYCHO_REGION_SELECTOR_BIN="slurp"`
       - `TYCHO_WL_COPY_BIN="wl-copy"`
       - `TYCHO_RECORDER_BIN="wf-recorder"`
       - `TYCHO_SCREENSHOT_DIR=""` (defaults at runtime to `${XDG_PICTURES_DIR:-${HOME}/Pictures}/Screenshots`)
       - `TYCHO_RECORDING_DIR=""` (defaults at runtime to `${XDG_VIDEOS_DIR:-${HOME}/Videos}/Recordings`)
       - `TYCHO_CAPTURE_FORMAT="png"` (`png|jpeg|ppm`)
       - `TYCHO_CAPTURE_COPY_CLIPBOARD="1"` (`0|1`)
       - `TYCHO_RECORD_AUDIO="0"` (`0|1`)
       - `TYCHO_RECORD_AUDIO_DEVICE=""` (optional PipeWire source name passed to `--audio=<dev>` when non-empty)
       - `TYCHO_RECORD_FORMAT="mp4"` (`mp4|mkv|webm`)
  2. `components/screenshot-capture/bin/tycho-capture` (executable `chmod 0755`, Bash, zero `eval`, zero Python):
     - Strict allowlisted `KEY=VALUE` config loader matching precedence: built-in defaults < `/etc/tycho/screenshot-capture.conf` < user config (or solely `$TYCHO_SCREENSHOT_CONFIG` when set) < process environment variables.
     - Safe binary resolution helper: if `$bin == */*`, require `[[ -f "$bin" && -x "$bin" ]]`; otherwise require `command -v "$bin" >/dev/null 2>&1`.
     - Subcommands & options:
       - `screenshot <full|region|output <NAME>|window> [--geometry <X,Y WxH>] [--output <PATH>] [--clipboard|--save|--both] [--format <png|jpeg|ppm>] [--dry-run]`
       - `record start [--region | --geometry <X,Y WxH> | --output-name <NAME>] [--audio | --no-audio] [--output <PATH>] [--dry-run]`
       - `record stop [--dry-run]`
       - `record status`
       - `-h | --help`
     - Validation (exit `2` on invalid input):
       - Reject unknown subcommands/flags, invalid `0|1` booleans, invalid capture/record formats, invalid geometry not matching `^[0-9]+,[0-9]+[[:space:]]+[1-9][0-9]*x[1-9][0-9]*$`, or empty output name.
     - Screenshot behavior:
       - For `region` (when `--geometry` is omitted) and `window` (when `--geometry` is omitted), invoke `$TYCHO_REGION_SELECTOR_BIN` to obtain `<X,Y WxH>`; if the selector exits non-zero or returns empty output, propagate non-zero exit status without creating an output file or invoking `grim`.
       - For `--dry-run`, print deterministic `screenshot_cmd=<argv>` and `clipboard=<0|1>` / `output_path=<path>` without creating directories, files, or spawning external binaries.
       - In live mode: create target parent directory when saving, run `$TYCHO_SCREENSHOT_BIN` (`-t <format>`, optional `-o <NAME>` or `-g <GEOM>`) writing to target file (for `--save`/`--both`) or stdout (for `--clipboard`), and when clipboard copy is active pipe the captured bytes into `"$TYCHO_WL_COPY_BIN" --type "image/${format}"`. Print the saved path to stdout when saved.
     - Recording lifecycle behavior:
       - Track active recording state in `${XDG_RUNTIME_DIR:-/tmp}/tycho-capture-record.pid` (refusing symlinks or non-regular files at the PID path with exit `1`).
       - `record start`: if PID file exists and recorded PID is alive (`kill -0`), fail with exit `1` (`recording already active`); if PID file is stale (dead PID), remove it cleanly. In `--dry-run`, print `record_cmd=<argv>` and `output_path=<path>` without touching the PID file. In live mode, spawn `$TYCHO_RECORDER_BIN` (`-f <path>`, optional `-g <geom>` / `-o <output>`, optional `--audio` / `--audio=<dev>`) in background, wait briefly (`0.1s`) to catch immediate startup failure, write `PID=<pid>` and `OUTPUT=<path>` to the state file, and print `recording=1 pid=<pid> output=<path>`.
       - `record stop`: read state file; if missing or PID is not alive, remove stale file (if present) and exit `1`. Send `SIGINT` to the recorder PID, poll up to 3s for exit, remove the state file, and print `stopped=1 output=<path>`.
       - `record status`: if active PID is alive, print `recording=1 pid=<pid> output=<path>`; otherwise remove stale state file if present and print `recording=0` (exit `0`).
  3. `components/screenshot-capture/bin/tycho-capture-verify.sh` (executable `chmod 0755`, `--self-test` / `--help`) & `components/screenshot-capture/README.md`:
     - `--self-test` validates required files/permissions, `screenshot-capture.conf` defaults, `bash -n`, zero-`eval`/zero-`python`, `--dry-run` for `screenshot` (`full`, `region --geometry`, `output`, `window`) and `record` (`start`, `stop`), exit `2` on invalid subcommands/flags/formats/geometries, mock live `grim` + `slurp` + `wl-copy` screenshot with `--both` (proving saved PNG file AND exact bytes piped to mock `wl-copy --type image/png`), mock `slurp` failure exit propagation without creating output file, and mock live `wf-recorder` `record start` -> `status` -> double-start rejection -> `stop` -> `status` + stale PID recovery and symlink refusal.
     - `README.md` documents `zwlr_screencopy_manager_v1` (`grim`/`slurp`/`wf-recorder`) + `clipboard` + PipeWire integration, slot swappability, CLI usage, install paths, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - No files outside `components/screenshot-capture/` are modified.

Drops: none

Tests:
  - `screenshot_capture_self_test`: run `components/screenshot-capture/bin/tycho-capture-verify.sh --self-test` -> exits `0`, covering config defaults, `--dry-run`, exit `2` rejections, mock `grim`/`slurp`/`wl-copy` capture + clipboard handoff, selector cancel propagation, and mock `wf-recorder` start/status/double-start/stop/stale-PID/symlink checks.

[POST_GATE]
rktb --path . audit --strict && bash -n components/screenshot-capture/bin/tycho-capture && bash -n components/screenshot-capture/bin/tycho-capture-verify.sh && components/screenshot-capture/bin/tycho-capture-verify.sh --self-test && grep -qE '^TYCHO_SCREENSHOT_BIN="grim"$' components/screenshot-capture/config/screenshot-capture.conf && grep -qE '^TYCHO_RECORDER_BIN="wf-recorder"$' components/screenshot-capture/config/screenshot-capture.conf

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3X: Integrate `removable-media` (`FEAT-0018`, `TASK-0021`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3X: Integrate `removable-media` (`removable-media.conf`, headless `udiskie` automount daemon + systemd user unit, `tycho-removable-media-ctl` safe `udisksctl` mount/unmount/eject CLI, README, and `--self-test` verifier) (`FEAT-0018`, `TASK-0021`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/removable-media/README.md (NEW)
  - components/removable-media/config/removable-media.conf (NEW)
  - components/removable-media/systemd/tycho-removable-media.service (NEW)
  - components/removable-media/bin/tycho-removable-media-daemon (NEW)
  - components/removable-media/bin/tycho-removable-media-ctl (NEW)
  - components/removable-media/bin/tycho-removable-media-verify.sh (NEW)
READ_ONLY_REFS:
  - components/removable-media/nebulous.component.toml:1-20 (component metadata)
  - .rocket/components/removable-media.toml:1-38 (FEAT-0018, TASK-0021)
  - components/portals-polkit/systemd/tycho-polkit-agent.service:1-13 (systemd user unit alignment)
  - components/display-wallpaper/bin/tycho-wallpaper-daemon:1-100 (safe config parser and binary check pattern)
  - docs/DE_ARCHITECTURE.md:73,133 (removable-media contract)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/portals-polkit/`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Zero Python invocations anywhere.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver headless `udisks2` + Polkit USB/external drive automounting (`udiskie --no-tray` default, slot-swappable) and safe mount/unmount/eject CLI tooling for `file_manager` (`tycho-files`) and `bar`, verified offline via `--self-test`.

Contract & Behavior:
  1. `components/removable-media/config/removable-media.conf`:
     - Install path documented in header comments: `/etc/tycho/removable-media.conf` (user override `${XDG_CONFIG_HOME:-~/.config}/tycho/removable-media.conf`).
     - Declarative `KEY="VALUE"` defaults:
       - `TYCHO_AUTOMOUNT_BIN="udiskie"`
       - `TYCHO_AUTOMOUNT_ENABLE="1"` (`0|1`)
       - `TYCHO_AUTOMOUNT_NOTIFY="1"` (`0|1`)
       - `TYCHO_AUTOMOUNT_SMART_TRAY="0"` (`0|1`, `0` passes `--no-tray` for lean headless operation)
       - `TYCHO_UDISKSCTL_BIN="udisksctl"`
       - `TYCHO_MOUNT_ROOT="/run/media"`
  2. `components/removable-media/systemd/tycho-removable-media.service`:
     - `[Unit]` with `Description=Project-Tycho Headless Removable Media Automount Daemon`, `PartOf=tycho-session.target`, `After=tycho-session.target tycho-polkit-agent.service`.
     - `[Service]` with `Type=simple`, `ExecStart=/usr/bin/tycho-removable-media-daemon`, `Restart=on-failure`, `RestartSec=2`.
     - `[Install]` with `WantedBy=tycho-session.target`.
  3. `components/removable-media/bin/tycho-removable-media-daemon` (executable `chmod 0755`, Bash, zero `eval`, zero Python):
     - Strict allowlisted `KEY=VALUE` config loader (precedence: defaults < `/etc/tycho/removable-media.conf` < user config or solely `$TYCHO_REMOVABLE_MEDIA_CONFIG` < env overrides).
     - Validates `TYCHO_AUTOMOUNT_ENABLE`, `TYCHO_AUTOMOUNT_NOTIFY`, `TYCHO_AUTOMOUNT_SMART_TRAY` in `0|1`, exiting `2` on invalid values or unknown flags.
     - Safe binary check (`== */*` -> `[[ -f && -x ]]`; bare name -> `command -v`), exiting `1` with stderr diagnostic if missing/non-executable or directory.
     - Resolves `udiskie` arguments: `--automount` or `--no-automount`, `--notify` or `--no-notify`, `--no-tray` or `--smart-tray`, plus `--no-file-manager` (never auto-launches an external file manager).
     - Supports `--dry-run` (prints `automount_cmd=<resolved argv>` and `mount_root=<TYCHO_MOUNT_ROOT>` and exits `0` without spawning) and `-h`/`--help`. In live mode, `exec`s the resolved command.
  4. `components/removable-media/bin/tycho-removable-media-ctl` (executable `chmod 0755`, Bash, zero `eval`, zero Python):
     - Shares the same allowlisted config loader and safe binary check for `$TYCHO_UDISKSCTL_BIN`.
     - Subcommands:
       - `list [--dry-run]`: invokes `"$TYCHO_UDISKSCTL_BIN" status`.
       - `mount <BLOCK_DEV> [--no-user-interaction] [--dry-run]`: invokes `"$TYCHO_UDISKSCTL_BIN" mount [optional --no-user-interaction] -b <BLOCK_DEV>`.
       - `unmount <BLOCK_DEV> [--no-user-interaction] [--dry-run]`: invokes `"$TYCHO_UDISKSCTL_BIN" unmount [optional --no-user-interaction] -b <BLOCK_DEV>`.
       - `eject <BLOCK_DEV> [--no-user-interaction] [--dry-run]`: runs `unmount` first and **only if `unmount` exits `0`** runs `"$TYCHO_UDISKSCTL_BIN" power-off [optional --no-user-interaction] -b <BLOCK_DEV>` (if `unmount` fails because the device is busy, propagates the non-zero exit code immediately without calling `power-off`).
       - `-h | --help`
     - Strict `<BLOCK_DEV>` validation: must match `^/dev/[A-Za-z0-9._/-]+$` and must NOT contain `..`; invalid device paths or unknown flags exit `2`.
  5. `components/removable-media/bin/tycho-removable-media-verify.sh` (executable `chmod 0755`, `--self-test` / `--help`) & `components/removable-media/README.md`:
     - `--self-test` validates files/permissions, `removable-media.conf` defaults, `tycho-removable-media.service` directives, `bash -n`, zero-`eval`/zero-`python`, `--dry-run` for daemon & ctl (`list`, `mount`, `unmount`, `eject`), exit `2` on invalid flags/booleans/device paths (including `/dev/../etc/passwd` and bare `sdb1`), exit `1` on missing/directory binary paths, mock live `udiskie` argv verification (`--automount --notify --no-tray --no-file-manager`), and mock live `udisksctl` verifying `mount`, `unmount`, `eject` (`unmount` followed by `power-off` on success), and `eject` aborting `power-off` when `unmount` returns busy (non-zero).
     - `README.md` documents headless `udisks2` + `udiskie` + Polkit architecture, `/run/media/<user>` mount layout for `tycho-files`, CLI/service install paths, and `--self-test`.

Must still work:
  - `rktb --path . audit --strict` exits `0`.
  - No files outside `components/removable-media/` are modified.

Drops: none

Tests:
  - `removable_media_self_test`: run `components/removable-media/bin/tycho-removable-media-verify.sh --self-test` -> exits `0`, verifying config defaults, systemd unit, `--dry-run`, exit `2` device/flag validation, binary path validation, mock `udiskie` invocation, and mock `udisksctl` mount/unmount/eject + busy-eject safety.

[POST_GATE]
rktb --path . audit --strict && bash -n components/removable-media/bin/tycho-removable-media-daemon && bash -n components/removable-media/bin/tycho-removable-media-ctl && bash -n components/removable-media/bin/tycho-removable-media-verify.sh && components/removable-media/bin/tycho-removable-media-verify.sh --self-test && grep -qE '^PartOf=tycho-session\.target$' components/removable-media/systemd/tycho-removable-media.service && grep -qE '^TYCHO_AUTOMOUNT_BIN="udiskie"$' components/removable-media/config/removable-media.conf && grep -qE 'power-off' components/removable-media/bin/tycho-removable-media-ctl

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3Y: Refine `audio-media` for Gaming Dynamic PipeWire Clock Rates & Bluetooth Codecs (`D9`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3Y: Refine `audio-media` with gaming dynamic PipeWire clock rates (`44.1`/`48`/`88.2`/`96 kHz`, `min-quantum = 64`), WirePlumber 0.5 `libspa-0.2-bluetooth` headset codec drop-in, aligned low-latency ALSA quantum defaults, updated README, and `--self-test` verifier (`D9`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/audio-media/config/pipewire-tycho.conf (NEW)
  - components/audio-media/config/wireplumber-bluetooth-tycho.conf (NEW)
  - components/audio-media/config/wireplumber-tycho.conf
  - components/audio-media/bin/tycho-audio-verify.sh (NEW)
  - components/audio-media/README.md
READ_ONLY_REFS:
  - components/audio-media/config/wireplumber-tycho.conf:1-99 (existing WirePlumber 0.5 drop-in)
  - components/audio-media/config/pipewire-client-tycho.conf:1-25 (existing PipeWire client drop-in)
  - components/audio-media/systemd/tycho-audio.target:1-8 (existing systemd target)
  - components/audio-media/src/lib.rs:1-40 (tycho-audio-ctl v1 JSON contract)
  - docs/DE_ARCHITECTURE.md:31,64,127 (D9 audio-media gaming & Bluetooth requirements)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/audio-media/Cargo.toml`, `Cargo.lock`, `src/*.rs`, `systemd/tycho-audio.target`, or `config/pipewire-client-tycho.conf`. Do not introduce legacy WirePlumber 0.4 `node.rules` or `.lua` config syntax. Zero Python invocations anywhere.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Configure PipeWire and WirePlumber 0.5 for low-latency gaming audio with dynamic sample-rate switching (`44.1`/`48`/`88.2`/`96 kHz`, `min-quantum = 64`) and `libspa-0.2-bluetooth` headset codec support (keeping heavy DSP opt-in) with an offline SPA-JSON verifier.

Contract & Behavior:
  1. `components/audio-media/config/pipewire-tycho.conf`:
     - Header documents install target: `/etc/pipewire/pipewire.conf.d/50-tycho-gaming.conf` (or `~/.config/pipewire/pipewire.conf.d/50-tycho-gaming.conf`) and notes that heavy DSP chains remain user opt-in per D9.
     - Valid PipeWire 1.x SPA-JSON `context.properties = { ... }` containing:
       - `default.clock.rate = 48000`
       - `default.clock.allowed-rates = [ 44100 48000 88200 96000 ]`
       - `default.clock.quantum = 256`
       - `default.clock.min-quantum = 64`
       - `default.clock.max-quantum = 2048`
  2. `components/audio-media/config/wireplumber-bluetooth-tycho.conf`:
     - Header documents install target: `/etc/wireplumber/wireplumber.conf.d/51-tycho-bluetooth.conf` (or `~/.config/wireplumber/wireplumber.conf.d/51-tycho-bluetooth.conf`) and runtime dependency on `libspa-0.2-bluetooth` + `bluez`.
     - Valid WirePlumber 0.5 SPA-JSON containing:
       - `monitor.bluez.properties = { ... }` enabling `bluez5.enable-sbc-xq = true`, `bluez5.enable-msbc = true`, `bluez5.enable-hw-volume = true`, `bluez5.hfphsp-backend = "native"`, `bluez5.roles = [ a2dp_sink a2dp_source hfp_hf hfp_ag hsp_hs hsp_ag ]`, and `bluez5.codecs = [ ldac aptx_hd aptx aac sbc_xq sbc ]`.
       - `monitor.bluez.rules = [ ... ]` matching `device.name = "~bluez_card.*"` with `update-props` setting `bluez5.auto-connect = [ a2dp_sink hfp_hf ]` and `bluez5.hw-volume = [ a2dp_sink hfp_hf ]`.
  3. `components/audio-media/config/wireplumber-tycho.conf`:
     - Update `monitor.alsa.rules` `node.latency` from `"512/48000"` to `"256/48000"` to align with `pipewire-tycho.conf` (`default.clock.quantum = 256`), preserving `node.pause-on-idle = false`, `session.suspend-timeout-seconds = 0`, all `wireplumber.settings`, `monitor.v4l2.rules`, `monitor.libcamera.rules`, and `stream.rules`.
  4. `components/audio-media/bin/tycho-audio-verify.sh` (executable `chmod 0755`, Bash + `awk`, zero `eval`, zero Python):
     - Supports `--self-test` and `-h`/`--help` (exit `2` on invalid args).
     - Verifies all 4 SPA-JSON drop-ins (`pipewire-tycho.conf`, `pipewire-client-tycho.conf`, `wireplumber-tycho.conf`, `wireplumber-bluetooth-tycho.conf`), `systemd/tycho-audio.target`, and `README.md` exist.
     - Runs a pure-`awk` structural balance check (ignoring `#` comments and quoted strings) verifying matched `{}` and `[]` delimiters across every `.conf` file.
     - Asserts required gaming clock properties (`44100`, `48000`, `88200`, `96000`, `default.clock.quantum = 256`, `default.clock.min-quantum = 64`), aligned ALSA latency (`"256/48000"`), valid WirePlumber 0.5 Bluetooth sections (`monitor.bluez.properties`, `monitor.bluez.rules`, `bluez5.codecs`), and verifies legacy WirePlumber 0.4 `node.rules =` is absent from all `.conf` files.
  5. `components/audio-media/README.md`:
     - Document dynamic PipeWire clock rates (`44.1`/`48`/`88.2`/`96 kHz`), low `min-quantum` (`64`), `libspa-0.2-bluetooth` headset codecs, opt-in heavy DSP policy (`D9`), install paths for all 4 config drop-ins, `tycho-audio-ctl` v1 JSON CLI, and `tycho-audio-verify.sh --self-test`.

Must still work:
  - `components/audio-media` Rust crate (`tycho-audio-ctl`) passes `cargo fmt`, `cargo clippy`, and `cargo test` unchanged.
  - Existing WirePlumber 0.5 screencast rules in `wireplumber-tycho.conf` and `pipewire-client-tycho.conf` remain intact (`BUG-0054`).

Drops: none

Tests:
  - `audio_media_self_test`: run `components/audio-media/bin/tycho-audio-verify.sh --self-test` -> exits `0`, confirming balanced SPA-JSON delimiters across all 4 drop-ins, dynamic `44.1`–`96 kHz` clock rates, `min-quantum = 64`, WirePlumber 0.5 Bluetooth codec rules, `"256/48000"` ALSA quantum alignment, and absence of legacy `node.rules`.

[POST_GATE]
rktb --path . audit --strict && (cd components/audio-media && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && bash -n components/audio-media/bin/tycho-audio-verify.sh && components/audio-media/bin/tycho-audio-verify.sh --self-test && grep -qE 'default\.clock\.allowed-rates = \[ 44100 48000 88200 96000 \]' components/audio-media/config/pipewire-tycho.conf && grep -qE 'default\.clock\.min-quantum = 64' components/audio-media/config/pipewire-tycho.conf && grep -qE '^monitor\.bluez\.properties = \{' components/audio-media/config/wireplumber-bluetooth-tycho.conf && grep -qE 'node\.latency = "256/48000"' components/audio-media/config/wireplumber-tycho.conf

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3Z: Scaffold `network`, `sharing`, `tycho-files` & Adopt `desktop` `.rocket/` Containment Hierarchy (`D7`, `D8`, `D10`, `D11`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3Z: Scaffold `.rocket/` and `components/{network,sharing,tycho-files}` manifests/READMEs and adopt the `parent_id = "desktop"` + matching `kind = "contains"` containment hierarchy across all 24 child components in `.rocket/project.toml` (`D7`, `D8`, `D10`, `D11`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - .rocket/project.toml
  - .rocket/components/network.toml (NEW)
  - .rocket/components/sharing.toml (NEW)
  - .rocket/components/tycho-files.toml (NEW)
  - components/network/nebulous.component.toml (NEW)
  - components/network/README.md (NEW)
  - components/sharing/nebulous.component.toml (NEW)
  - components/sharing/README.md (NEW)
  - components/tycho-files/nebulous.component.toml (NEW)
  - components/tycho-files/README.md (NEW)
  - .rocket/components/audio-media.toml
  - .rocket/components/bar.toml
  - .rocket/components/clipboard.toml
  - .rocket/components/desktop-compat.toml
  - .rocket/components/display-wallpaper.toml
  - .rocket/components/greeter.toml
  - .rocket/components/input-config.toml
  - .rocket/components/keyring-secrets.toml
  - .rocket/components/launcher.toml
  - .rocket/components/lock-idle.toml
  - .rocket/components/notifications.toml
  - .rocket/components/osd.toml
  - .rocket/components/portals-polkit.toml
  - .rocket/components/power-session.toml
  - .rocket/components/removable-media.toml
  - .rocket/components/screenshot-capture.toml
  - .rocket/components/session-entry.toml
  - .rocket/components/tui-suite.toml
  - .rocket/components/tycho-compositor.toml
  - .rocket/components/tycho-control.toml
  - .rocket/components/tycho-tiler.toml
READ_ONLY_REFS:
  - .rocket/project.toml:1-259 (existing 8x6 grid and functional connections)
  - .rocket/components/desktop.toml:1-66 (umbrella root component — must NOT receive parent_id)
  - .rocket/components/audio-media.toml:1-39 (schema reference for .rocket/components/*.toml)
  - components/audio-media/nebulous.component.toml:1-25 (schema reference for nebulous.component.toml)
  - docs/DE_ARCHITECTURE.md:29-34,54-85 (D7-D11 and 24-component catalog)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `.rocket/components/desktop.toml`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`. Do not create any `Cargo.toml` in this step. Do not alter existing `[[features]]`, `[[external_tasks]]`, or `[position]` entries in the 21 existing `.rocket/components/*.toml` files.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Register the 3 new replaceable components (`network`, `sharing`, `tycho-files`) in `.rocket/` and `components/` and satisfy the `rocket-bench` dual sub-component containment invariant (`parent_id = "desktop"` + matching `kind = "contains"` edges) across all 24 child components with zero audit errors and zero `[WARN] HierarchyDrift` findings.

Contract & Behavior:
  1. Create the 3 new `.rocket/components/<id>.toml` manifests (with `parent_id = "desktop"`, unique unoccupied coordinates within `[grid]` `cols = 8, rows = 6`, `pushed = false` on `[[features]]`, no `external_id`, and `external_tasks = []`), matching `components/<id>/nebulous.component.toml` (`component_type = "rust_crate"`, matching `id`, `name`, `relative_path`, `description`, `tech_stack`, `tags`, `flags`, `files`), and concise `components/<id>/README.md` (covering responsibility, out-of-scope boundaries, non-workspace isolation, and target phase):
     - `network`: `name = "Networking & Bluetooth"`, `kind = "service_core"`, `parent_id = "desktop"`, `relative_path = "components/network"`, `[position] col = 4, row = 4`, `tech_stack = ["rust", "systemd-networkd", "iwd", "wireguard", "openvpn", "bluez", "polkit"]`, `tags = ["plumbing", "network", "vpn", "bluetooth", "replaceable", "phase-4"]`, `files = []`, `flags = ["placeholder"]`. Feature: `id = "network_f1"`, `title = "Replaceable networking and Bluetooth backend (systemd-networkd + iwd default, WireGuard .conf and OpenVPN .ovpn manual/file ingestion, bluetui/bluez, Polkit helper)"`, `pushed = false`.
     - `sharing`: `name = "Local & Remote Sharing"`, `kind = "service_core"`, `parent_id = "desktop"`, `relative_path = "components/sharing"`, `[position] col = 5, row = 4`, `tech_stack = ["rust", "systemd-resolved", "wayvnc", "openssh", "samba", "ufw", "polkit"]`, `tags = ["plumbing", "sharing", "vnc", "smb", "ssh", "replaceable", "phase-4"]`, `files = []`, `flags = ["placeholder"]`. Feature: `id = "sharing_f1"`, `title = "Replaceable LAN discoverability (mDNS/wsdd), native wayvnc remote desktop slot, SSH/SFTP + optional FTP, declarative SMB folder shares/permissions, and user-confirmed ufw updates via Polkit"`, `pushed = false`.
     - `tycho-files`: `name = "Tycho Files (TUI File Manager)"`, `kind = "cli_tool"`, `parent_id = "desktop"`, `relative_path = "components/tycho-files"`, `[position] col = 3, row = 0`, `tech_stack = ["rust", "ratatui", "kitty-graphics", "udisks2"]`, `tags = ["app", "tui", "files", "replaceable", "phase-5"]`, `files = []`, `flags = ["placeholder"]`. Feature: `id = "tycho_files_f1"`, `title = "Stripped Yazi-inspired pure-Rust TUI file manager (async indexing, Miller columns, bulk ops, udisks2 mounts, Kitty Graphics previews; zero Lua/DDS bloat)"`, `pushed = false`.
  2. Enforce `rocket-bench` dual sub-component containment invariant across all 24 child components:
     - Add `parent_id = "desktop"` to all 21 existing child `.rocket/components/*.toml` files listed in `ALLOWED_FILES`, preserving all other fields, `[[features]]`, `[[external_tasks]]`, and `[position]` coordinates verbatim.
     - Keep `.rocket/components/desktop.toml` completely untouched as the root node (no `parent_id`, no self-connection).
     - In `.rocket/project.toml`, preserve all existing functional `[[connections]]`, keep `[grid]` `cols = 8, rows = 6`, and add:
       - Exactly 24 structural containment edges (`from = "desktop"`, `to = "<child_id>"`, `kind = "contains"`), one for each of the 24 child components (`audio-media`, `bar`, `clipboard`, `desktop-compat`, `display-wallpaper`, `greeter`, `input-config`, `keyring-secrets`, `launcher`, `lock-idle`, `network`, `notifications`, `osd`, `portals-polkit`, `power-session`, `removable-media`, `screenshot-capture`, `session-entry`, `sharing`, `tui-suite`, `tycho-compositor`, `tycho-control`, `tycho-files`, `tycho-tiler`).
       - Functional dependency edges for the 3 new components:
         - `network` -> `portals-polkit` (`depends_on`, `label = "polkit-helper"`)
         - `tycho-control` -> `network` (`data_flow`, `label = "network-settings"`)
         - `bar` -> `network` (`invokes`, `label = "quick-network"`)
         - `sharing` -> `portals-polkit` (`depends_on`, `label = "polkit-helper"`)
         - `sharing` -> `tycho-compositor` (`depends_on`, `label = "wayvnc-capture"`)
         - `tycho-control` -> `sharing` (`data_flow`, `label = "sharing-settings"`)
         - `tycho-files` -> `removable-media` (`depends_on`, `label = "udisks2-mounts"`)
         - `tycho-control` -> `tycho-files` (`data_flow`, `label = "slot-contract"`)

Must still work:
  - `rktb --path . audit --strict` exits `0` with zero `[ERROR]` findings AND zero `[WARN] HierarchyDrift` lines in stdout/stderr.
  - All existing functional edges and component positions remain valid with zero grid overlaps or out-of-bounds positions.

Drops: none

Tests:
  - `rktb_audit_strict_zero_hierarchy_drift`: run `rktb --path . audit --strict` -> exits `0` with zero `[ERROR]` findings and zero `HierarchyDrift` warnings, exactly 24 `kind = "contains"` edges in `.rocket/project.toml`, exactly 24 child `.rocket/components/*.toml` files declaring `parent_id = "desktop"`, and zero `parent_id` on `.rocket/components/desktop.toml`.

[POST_GATE]
rktb --path . audit --strict && ! rktb --path . audit --strict 2>&1 | grep -q 'HierarchyDrift' && test "$(grep -c 'kind = "contains"' .rocket/project.toml)" -eq 24 && test "$(grep -l '^parent_id = "desktop"$' .rocket/components/*.toml | wc -l)" -eq 24 && ! grep -q '^parent_id' .rocket/components/desktop.toml && test -f components/network/nebulous.component.toml && test -f components/sharing/nebulous.component.toml && test -f components/tycho-files/nebulous.component.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 3AA: Fix `power-session` Sysfs Dry-Run Non-Mutation & GTK 4 Display Sync Before Deferred Actions

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0072`, `BUG-0075`

```text
[STEP_ID]
STEP 3AA: Route `power-session` sysfs profile reads/writes through `ActionRunner` so `--key power-profile-cycle --dry-run` never mutates `platform_profile` (`BUG-0072`), and drain `GMainContext` + call `gdk::Display::sync()` before running deferred GTK 4 menu actions (`BUG-0075`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/power-session/src/actions.rs
  - components/power-session/src/main.rs
  - components/power-session/src/ui.rs
READ_ONLY_REFS:
  - components/power-session/src/lib.rs:1-140 (PowerSessionConfig, PowerProfileBackendKind, OsdEvent, PowerError)
  - components/power-session/src/actions.rs:345-380,560-725 (ActionRunner trait, get/set/cycle_power_profile, sysfs helpers)
  - components/power-session/src/main.rs:185-260,320-380 (DryRunActionRunner, run_with_dispatcher, main dry-run dispatch)
  - components/power-session/src/ui.rs:415-465 (run_power_menu, MenuDryRunRunner, run_deferred_menu_action)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Guarantee that `tycho-power-session --key power-profile-cycle --dry-run` (and any `--dry-run` path under `power_profile_backend = "sysfs"`) performs zero filesystem reads/writes against `platform_profile_sysfs_path`, and guarantee that GTK 4 menu dismissal flushes pending Wayland surface destruction (`zwlr_layer_surface_v1.destroy` / `wl_surface.destroy`) via `GMainContext` + `gdk::Display::sync()` before executing the deferred power action.

Contract & Behavior:
  1. `components/power-session/src/actions.rs`:
     - Extend `pub trait ActionRunner` with two defaulted methods so existing implementors remain source-compatible:
       - `fn read_file(&mut self, path: &Path) -> Result<String, PowerError>` (default: `Ok(fs::read_to_string(path)?)`).
       - `fn write_file(&mut self, path: &Path, content: &str) -> Result<(), PowerError>` (default: `fs::write(path, content)?; Ok(())`).
     - Update `get_power_profile_sysfs`, `set_power_profile_sysfs`, and `read_sysfs_profile_choices` on `PowerDispatcher<R>` to take `&mut self` and perform all reads/writes strictly through `self.runner.read_file(...)` and `self.runner.write_file(...)` instead of calling `std::fs` directly.
  2. `components/power-session/src/main.rs`:
     - Implement `read_file` and `write_file` on `DryRunActionRunner`:
       - `read_file`: log `[dry-run] read: <path>` to stderr and return synthetic `"performance balanced low-power\n"` when `path` matches `platform_profile_choices_sysfs_path` (or ends with `platform_profile_choices`), and `"balanced\n"` otherwise, without touching the filesystem.
       - `write_file`: log `[dry-run] write: <path> <- <trimmed_content>` to stderr and return `Ok(())` without touching the filesystem.
     - Store `platform_profile_choices_sysfs_path: PathBuf` (or pass config paths) on `DryRunActionRunner` so matching choices vs. active profile path is deterministic even for custom config paths.
  3. `components/power-session/src/ui.rs`:
     - Implement `read_file` and `write_file` on `MenuDryRunRunner` with the same non-mutating dry-run logging behavior as `DryRunActionRunner`.
     - Inside `run_power_menu` (under `#[cfg(feature = "gtk4-ui")]`), immediately after `drop(window);` and before `run_deferred_menu_action(...)`, drain pending non-blocking GLib default main-context iterations (`while glib::MainContext::default().iteration(false) {}`) and, if `gtk4::gdk::Display::default()` is `Some(display)`, invoke `display.sync()` so queued layer-surface/surface destruction reaches the Wayland compositor before blocking actions (`systemctl suspend`) or `ext-session-lock-v1` lockers (`swaylock`) execute.

Must still work:
  - Live `SystemActionRunner` sysfs `get`/`set`/`cycle` reads and writes real `platform_profile` / `platform_profile_choices` files identically to Phase 3D.
  - `--profile get|set|cycle --dry-run` continues printing valid `PowerProfileStatus` JSON and exiting `0`.
  - Both default (`gtk4-ui`) and `--no-default-features` builds of `components/power-session` compile cleanly under `-D warnings` and pass all existing tests.

Drops: none

Tests:
  - `dry_run_power_profile_cycle_key_does_not_mutate_sysfs_file`: configure `PowerSessionConfig` with `power_profile_backend = PowerProfileBackendKind::Sysfs` pointing `platform_profile_sysfs_path` at a temp file containing `"balanced\n"` and `platform_profile_choices_sysfs_path` at a temp file containing `"low-power balanced performance\n"`, run `run_with_dispatcher` with `DryRunActionRunner` and `CliMode::Key(HardwareKey::PowerProfileCycle)` -> returns `Ok(())`, temp file still contains `"balanced\n"` verbatim, and repeating with a nonexistent sysfs path still returns `Ok(())`.
  - `action_runner_routes_sysfs_reads_and_writes`: verify via a recording `ActionRunner` stub in `actions.rs` that `PowerDispatcher::cycle_power_profile()` under `PowerProfileBackendKind::Sysfs` invokes `read_file` and `write_file` on the runner without touching disk.

[POST_GATE]
rktb --path . audit --strict && (cd components/power-session && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo test --workspace --no-default-features) && grep -qE 'fn read_file\(' components/power-session/src/actions.rs && grep -qE 'fn write_file\(' components/power-session/src/actions.rs && grep -qE 'display\.sync\(\)' components/power-session/src/ui.rs && grep -qE 'fn dry_run_power_profile_cycle_key_does_not_mutate_sysfs_file\(' components/power-session/src/main.rs && grep -qE 'fn action_runner_routes_sysfs_reads_and_writes\(' components/power-session/src/actions.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3AB: Fix `session-entry` `hidepid=2` `EPERM`, `screenshot-capture` Stop Timeout, and `removable-media` Colon Paths

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0076`, `BUG-0073`, `BUG-0074`

```text
[STEP_ID]
STEP 3AB: Return `Ok(())` immediately on `libc::EPERM` in `session-entry` `is_process_alive` (`BUG-0076`), preserve `$PID_FILE` and exit `1` in `screenshot-capture` `record stop` when the recorder survives the `SIGINT` wait (`BUG-0073`), and allow `:`/`+` in `removable-media` `validate_block_dev` for `/dev/disk/by-id/` and `/dev/disk/by-path/` (`BUG-0074`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/session-entry/src/ipc.rs
  - components/screenshot-capture/bin/tycho-capture
  - components/screenshot-capture/bin/tycho-capture-verify.sh
  - components/removable-media/bin/tycho-removable-media-ctl
  - components/removable-media/bin/tycho-removable-media-verify.sh
READ_ONLY_REFS:
  - components/session-entry/src/ipc.rs:146-195 (is_process_alive and parse_proc_stat_state)
  - components/screenshot-capture/bin/tycho-capture:715-755 (cmd_record_stop)
  - components/screenshot-capture/bin/tycho-capture-verify.sh:289-396 (mock wf-recorder lifecycle tests)
  - components/removable-media/bin/tycho-removable-media-ctl:104-119 (validate_block_dev)
  - components/removable-media/bin/tycho-removable-media-verify.sh:169-260 (ctl --dry-run and invalid path checks)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Close all three remaining Phase 3D review defects across `session-entry`, `screenshot-capture`, and `removable-media` with deterministic regression tests.

Contract & Behavior:
  1. `components/session-entry/src/ipc.rs` (`BUG-0076`):
     - In `is_process_alive(pid: u32)`, when `kill(raw_pid, 0)` returns `-1` with `Some(libc::EPERM)`, return `Ok(())` immediately without falling through to `/proc/{pid}/stat` (preventing false-negative `Err` when `/proc` is mounted with `hidepid=2`/`hidepid=invisible` and hides cross-UID entries while `/proc/self` exists).
     - Extract a testable helper (e.g., `evaluate_proc_stat_result(pid: u32, kill_eperm: bool, proc_stat: io::Result<String>, proc_self_exists: bool) -> Result<(), String>` or equivalent) used by `is_process_alive` so Linux `EPERM` + `ENOENT` under `hidepid=2` is unit-tested directly while keeping `rc == 0` zombie (`'Z'`/`'X'`) and vanished-process (`ENOENT` when `/proc/self` exists) rejection intact.
  2. `components/screenshot-capture/bin/tycho-capture` & `tycho-capture-verify.sh` (`BUG-0073`):
     - In `cmd_record_stop`, after the 30-iteration (`3.0s`) `SIGINT` poll loop, re-check whether `$STATE_PID` is still alive (`pid_is_alive "$STATE_PID"` or `kill -0 "$STATE_PID" 2>/dev/null`).
     - If `$STATE_PID` is **still alive**: do **not** unlink `$PID_FILE`, do **not** print `stopped=1`, write a clear diagnostic to stderr (`tycho-capture: recorder PID $STATE_PID did not exit after SIGINT`), and exit `1`.
     - Only if `$STATE_PID` has exited: remove `$PID_FILE`, print `stopped=1 output=$STATE_OUTPUT`, and exit `0`.
     - In `tycho-capture-verify.sh`, add a regression test launching a mock recorder that ignores `SIGINT` (`trap '' INT`), invoking `tycho-capture record stop`, asserting exit code `1`, verifying `$PID_FILE` still exists, verifying `tycho-capture record status` still reports `recording=1`, and terminating/cleaning up the mock recorder before continuing.
  3. `components/removable-media/bin/tycho-removable-media-ctl` & `tycho-removable-media-verify.sh` (`BUG-0074`):
     - In `validate_block_dev`, update the allowed device path regex from `^/dev/[A-Za-z0-9._/-]+$` to `^/dev/[A-Za-z0-9._:/+-]+$` so standard udev/UDisks2 stable paths such as `/dev/disk/by-id/usb-SanDisk_Ultra-0:0-part1` and `/dev/disk/by-path/pci-0000:00:14.0-usb-0:1:1.0-scsi-0:0:0:0-part1` are accepted while `..`, spaces, non-`/dev/` paths, and shell metacharacters remain rejected with exit `2`.
     - In `tycho-removable-media-verify.sh`, add `--dry-run` test cases for `/dev/disk/by-id/usb-SanDisk_Ultra-0:0-part1` (`mount`) and `/dev/disk/by-path/pci-0000:00:14.0-usb-0:1:1.0-part1` (`unmount` / `eject`).

Must still work:
  - `session-entry` still rejects unreaped Linux zombie (`'Z'`) and dead (`'X'`) child processes via `/proc/{pid}/stat` and passes all existing `cargo test` cases.
  - `screenshot-capture` happy-path `record start -> status -> double-start -> stop -> status` continues exiting `0` and removing `$PID_FILE` once the recorder exits on `SIGINT`.
  - `removable-media` continues rejecting traversal (`..`), non-`/dev/` paths, and shell metacharacters (`;`, `$()`, whitespace) with exit `2`.
  - Zero `eval` and zero `python`/`python3` invocations across all shell scripts.

Drops: none

Tests:
  - `is_process_alive_eperm_succeeds_under_hidepid2`: verify `EPERM` returns `Ok(())` even when `/proc/{pid}/stat` returns `ErrorKind::NotFound` and `proc_self_exists == true`, while `kill_eperm == false` with `'Z'`/`'X'` or `NotFound` (`proc_self_exists == true`) returns `Err`.
  - `tycho-capture-verify.sh --self-test`: includes stubborn-`SIGINT`-ignoring mock recorder test asserting `record stop` exits `1`, preserves `$PID_FILE`, and keeps `record status` at `recording=1`.
  - `tycho-removable-media-verify.sh --self-test`: includes `/dev/disk/by-id/usb-SanDisk_Ultra-0:0-part1` and `/dev/disk/by-path/pci-0000:00:14.0-usb-0:1:1.0-part1` `--dry-run` checks exiting `0`.

[POST_GATE]
rktb --path . audit --strict && (cd components/session-entry && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && components/screenshot-capture/bin/tycho-capture-verify.sh --self-test && components/removable-media/bin/tycho-removable-media-verify.sh --self-test && grep -qE 'fn is_process_alive_eperm_succeeds_under_hidepid2\(' components/session-entry/src/ipc.rs && grep -qE 'did not exit after SIGINT' components/screenshot-capture/bin/tycho-capture && grep -qF 'by-id/usb-SanDisk_Ultra-0:0-part1' components/removable-media/bin/tycho-removable-media-verify.sh

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3AC: Implement `wp-tearing-control-v1` Protocol & Tearing Eligibility Engine in `tycho-compositor`

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 3AC: Advertise and handle `wp_tearing_control_manager_v1` / `wp_tearing_control_v1` with double-buffered commit semantics and fullscreen/session-lock-gated tearing eligibility in `tycho-compositor` (`D9`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/tearing.rs (NEW)
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/shell.rs
READ_ONLY_REFS:
  - components/tycho-compositor/Cargo.toml:1-33 (wayland-protocols 0.32 staging server + dev client features already enabled)
  - components/tycho-compositor/src/virtual_input.rs:1-65 (GlobalId + GlobalDispatch/Dispatch module pattern)
  - components/tycho-compositor/src/state.rs:228-385 (TychoCompositorState fields and constructor)
  - components/tycho-compositor/src/shell.rs:47-125 (CompositorHandler::commit)
  - docs/DE_ARCHITECTURE.md:31,108 (D9 wp-tearing-control-v1 requirement)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `ipc.rs`, `output_config.rs`, `drm_backend.rs`, `main.rs`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Advertise the `wp_tearing_control_manager_v1` (v1) Wayland staging protocol on `TychoCompositorState`, track double-buffered per-surface `Vsync`/`Async` presentation hints per the Wayland `tearing-control-v1` specification, and evaluate whether the next compositor frame is eligible to tear without violating `ext-session-lock-v1` blackout or non-fullscreen safety.

Contract & Behavior:
  1. `components/tycho-compositor/src/tearing.rs` (NEW):
     - Define `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)] #[serde(rename_all = "kebab-case")] pub enum TearingHint { #[default] Vsync, Async }`.
     - Define `pub struct TearingControlManagerState` holding the advertised `wp_tearing_control_manager_v1` v1 `GlobalId`, constructed via `pub fn new(display_handle: &DisplayHandle) -> Self`.
     - Implement `GlobalDispatch<WpTearingControlManagerV1, ()>`, `Dispatch<WpTearingControlManagerV1, ()>`, and `Dispatch<WpTearingControlV1, TearingControlSurfaceData>` for `TychoCompositorState` using `wayland_protocols::wp::tearing_control::v1::server::{wp_tearing_control_manager_v1, wp_tearing_control_v1}`:
       - Store per-surface double-buffered tearing state inside `WlSurface`'s `smithay::wayland::compositor::with_states` `data_map` (`active_control: Option<ObjectId>`, `pending_hint: TearingHint`, `committed_hint: TearingHint`).
       - On `wp_tearing_control_manager_v1::Request::GetTearingControl { id, surface }`: if `active_control` is already `Some(_)`, post protocol error `wp_tearing_control_manager_v1::Error::TearingControlExists` on `resource` and return without overwriting the existing binding. Otherwise initialize `WpTearingControlV1` with `surface.downgrade()`, record `active_control = Some(control.id())`, and leave `pending_hint` / `committed_hint` unchanged (`Vsync` by default).
       - On `wp_tearing_control_v1::Request::SetPresentationHint { hint }`: if the associated `WlSurface` is still alive (`Weak::upgrade()` is `Ok`), update `pending_hint` (`PresentationHint::Async => TearingHint::Async`, `PresentationHint::Vsync => TearingHint::Vsync`; unknown `WEnum::Unknown(_)` ignored safely). Do **not** modify `committed_hint` before `wl_surface.commit`. If the `WlSurface` was already destroyed, treat as an inert no-op (no protocol error, no panic).
       - On `wp_tearing_control_v1::Request::Destroy` AND `Dispatch::destroyed`: if the surface is still alive and `active_control == Some(resource.id())`, clear `active_control = None` (so a subsequent `get_tearing_control` succeeds) and reset `pending_hint = TearingHint::Vsync` (applied on the next `wl_surface.commit`, preserving `committed_hint` until commit).
       - Export `pub fn commit_tearing_hint(surface: &WlSurface) -> TearingHint`: copies `pending_hint` to `committed_hint` and returns `committed_hint` (or `TearingHint::Vsync` if surface has no tearing state).
       - Export `pub fn surface_tearing_hint(surface: &WlSurface) -> TearingHint`: returns the active `committed_hint` (default `TearingHint::Vsync`).
       - Export `pub const fn evaluate_tearing_active(output_allow_tearing: bool, session_locked: bool, async_flip_supported: bool, active_surface_hint: TearingHint, surface_fullscreen: bool) -> bool`: returns `true` iff `output_allow_tearing && !session_locked && async_flip_supported && surface_fullscreen && matches!(active_surface_hint, TearingHint::Async)`.
  2. `components/tycho-compositor/src/lib.rs`:
     - Declare `pub mod tearing;` and re-export `evaluate_tearing_active`, `surface_tearing_hint`, `TearingControlManagerState`, and `TearingHint`.
  3. `components/tycho-compositor/src/state.rs`:
     - Add `pub tearing_control_state: TearingControlManagerState` to `TychoCompositorState` and initialize it in `TychoCompositorState::new(...)`.
     - Add `pub fn active_tearing_surface_hint(&self) -> (TearingHint, bool)`: when `self.is_session_locked()` is `true`, return `(TearingHint::Vsync, false)`; otherwise look up the active workspace's focused window — if it is in `WindowMode::Fullscreen` and has a live root `WlSurface` (Wayland `xdg_toplevel` or X11 surface when `xwayland` is enabled), return `(crate::tearing::surface_tearing_hint(wl_surface), true)`; otherwise return `(TearingHint::Vsync, false)`.
     - Add `pub fn should_tear_next_frame(&self, output_allow_tearing: bool, async_flip_supported: bool) -> bool`: delegates to `evaluate_tearing_active(...)` using `self.is_session_locked()` and `self.active_tearing_surface_hint()`.
  4. `components/tycho-compositor/src/shell.rs`:
     - In `CompositorHandler::commit`, invoke `crate::tearing::commit_tearing_hint(surface)` so pending presentation hints and post-destroy `Vsync` reversions commit atomically on `wl_surface.commit`.

Must still work:
  - Existing Wayland globals (`wl_compositor`, `xdg_wm_base`, `zwlr_layer_shell_v1`, `ext-session-lock-v1`, `zwlr_screencopy_manager_v1`, `virtual_input`, `xwayland`) and all existing `tycho-compositor` tests pass under default, `--no-default-features`, and `--all-features`.
  - Destroying a `wl_surface` before its `wp_tearing_control_v1` object never panics or raises a spurious protocol error on subsequent requests.

Drops: none

Tests:
  - `tearing_control_double_buffered_commit_and_destroy_reverts_on_commit`: real `wayland-client` binds `wp_tearing_control_manager_v1`, creates `wp_tearing_control_v1` on a `wl_surface`, sends `set_presentation_hint(Async)` (verifying `surface_tearing_hint` stays `Vsync` before `wl_surface.commit` and becomes `Async` after `commit`), destroys the tearing control object (verifying `surface_tearing_hint` stays `Async` before commit and reverts to `Vsync` after next `wl_surface.commit`), and verifies a subsequent `get_tearing_control` on the same surface succeeds.
  - `tearing_control_duplicate_raises_protocol_error`: real `wayland-client` calls `get_tearing_control` twice on the same `wl_surface` without destroying the first -> client receives `wp_tearing_control_manager_v1::Error::TearingControlExists` protocol error.
  - `tearing_control_inert_after_surface_destroy_is_safe`: real `wayland-client` destroys the `wl_surface` first, then calls `set_presentation_hint(Async)` and `destroy()` on the remaining `wp_tearing_control_v1` -> compositor processes both cleanly with zero errors/panics.
  - `tearing_eligibility_respects_fullscreen_lock_and_capability`: verifies `evaluate_tearing_active` and `TychoCompositorState::should_tear_next_frame` return `true` only when fullscreen + committed `Async` + `output_allow_tearing` + `async_flip_supported` + unlocked, and `false` for tiled/floating windows, locked sessions, or unsupported hardware.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub struct TearingControlManagerState' components/tycho-compositor/src/tearing.rs && grep -qE 'pub const fn evaluate_tearing_active' components/tycho-compositor/src/tearing.rs && grep -qE 'commit_tearing_hint\(' components/tycho-compositor/src/shell.rs && grep -qE 'fn tearing_control_double_buffered_commit_and_destroy_reverts_on_commit\(' components/tycho-compositor/src/tearing.rs && grep -qE 'fn tearing_control_duplicate_raises_protocol_error\(' components/tycho-compositor/src/tearing.rs && grep -qE 'fn tearing_eligibility_respects_fullscreen_lock_and_capability\(' components/tycho-compositor/src/tearing.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3AD: Add VRR/Tearing Output Config Schema, `outputs.toml` Loader, and Live IPC Toggles in `tycho-compositor`

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3AD: Extend `OutputProfileConfig` and `ResolvedOutput` with `VrrMode` / `allow_tearing` + `outputs.toml` loader (`toml = "0.8"`), and add `OutputInfo` VRR/tearing telemetry + session-lock-gated `IpcCommand::{SetOutputVrr, SetOutputTearing}` in `tycho-compositor` (`D9`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/Cargo.toml
  - components/tycho-compositor/Cargo.lock
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/output_config.rs
  - components/tycho-compositor/src/ipc.rs
  - components/tycho-compositor/src/drm_backend.rs
READ_ONLY_REFS:
  - components/session-entry/Cargo.toml:15-20 (toml = "0.8" offline cached dependency version)
  - components/tycho-compositor/src/output_config.rs:1-190 (OutputProfileConfig, ResolvedOutput, OutputConfigError, arrange_outputs)
  - components/tycho-compositor/src/ipc.rs:50-165,250-290,450-555 (IpcCommand, OutputInfo, IpcEvent, IpcServer lock gating & GetOutputs)
  - components/tycho-compositor/src/drm_backend.rs:1934-1951 (OutputProfileConfig test literal behind cfg(feature = "drm-kms"))
  - components/display-wallpaper/config/outputs.toml:1-53 (TOML [[outputs]] table layout)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `state.rs`, `shell.rs`, `tearing.rs`, `main.rs`, `components/display-wallpaper/*`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`. Only update the existing test literal in `drm_backend.rs` to supply default `vrr`/`allow_tearing` fields (do not alter DRM runtime logic in this step).

[PRE_GATE]
grep -q 'pub mod tearing;' components/tycho-compositor/src/lib.rs

[MUTATION_SPEC]
Goal: Provide declarative `outputs.toml` parsing with per-output VRR (`off` | `on` | `fullscreen-only`) and `allow_tearing` fields, and expose live session-lock-gated `SetOutputVrr` / `SetOutputTearing` IPC commands and `OutputInfo` VRR/tearing telemetry for `tycho-control` and `bar`.

Contract & Behavior:
  1. `components/tycho-compositor/Cargo.toml` & `Cargo.lock`:
     - Add `toml = "0.8"` under `[dependencies]` (already present in offline Cargo cache).
  2. `components/tycho-compositor/src/output_config.rs`:
     - Define `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)] #[serde(rename_all = "kebab-case")] pub enum VrrMode { #[default] Off, On, FullscreenOnly }`.
     - Define `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)] #[serde(rename_all = "kebab-case")] pub enum VrrSupportState { #[default] NotSupported, RequiresModeset, Supported }`.
     - Add `#[serde(default)] pub vrr: VrrMode` and `#[serde(default)] pub allow_tearing: bool` to `OutputProfileConfig` and `ResolvedOutput`, propagating both fields in `arrange_outputs`.
     - Add TOML file wrapper & loader functions:
       - `OutputConfigError::Io(String)` and `OutputConfigError::TomlParse(String)` variants.
       - `pub fn load_output_profiles_from_str(contents: &str) -> Result<Vec<OutputProfileConfig>, OutputConfigError>`: parses `[[outputs]]` TOML table (`#[derive(Deserialize)] struct OutputProfilesFile { #[serde(default)] outputs: Vec<OutputProfileConfig> }`), validates via `arrange_outputs(&file.outputs)?`, and returns `file.outputs`.
       - `pub fn load_output_profiles_file(path: &Path) -> Result<Vec<OutputProfileConfig>, OutputConfigError>`: reads `path` and delegates to `load_output_profiles_from_str`.
  3. `components/tycho-compositor/src/ipc.rs`:
     - Add `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct OutputDisplayState` (default `name: "primary"`, `vrr_mode: VrrMode::Off`, `vrr_support: VrrSupportState::NotSupported`, `vrr_enabled: bool`, `allow_tearing: bool`, `tearing_supported: bool`, `tearing_active: bool`).
     - Extend `OutputInfo` with `#[serde(default)]` fields: `vrr_mode: VrrMode`, `vrr_support: VrrSupportState`, `vrr_enabled: bool`, `allow_tearing: bool`, `tearing_supported: bool`, `tearing_active: bool` (preserving backwards-compatible deserialization of older `OutputInfo` JSON).
     - Add two `IpcCommand` variants:
       - `SetOutputVrr { output: Option<String>, mode: VrrMode }`
       - `SetOutputTearing { output: Option<String>, allow_tearing: bool }`
     - Enforce session-lock gating: both `SetOutputVrr` and `SetOutputTearing` MUST return `IpcResponse::Error { code: "session_locked", .. }` while `self.locked == true`.
     - Target matching on `SetOutputVrr` / `SetOutputTearing`: when `output` is `None`, matches the active primary output; when `output` is `Some(ref wanted)`, matches iff `wanted == self.output_display.name || wanted == "primary"`; otherwise returns `IpcResponse::Error { version: IPC_PROTOCOL_VERSION, code: "output_not_found", message: ... }`.
     - When accepted, update `self.output_display.vrr_mode` or `self.output_display.allow_tearing`, return `IpcResponse::Ok { version: IPC_PROTOCOL_VERSION, payload: IpcPayload::Ack }`, and emit `IpcEvent::OutputsChanged` when the value actually changed.
     - Update `IpcCommand::GetOutputs` to populate `OutputInfo` from `self.output_display` and `workspaces` (`name`, `width`, `height`, `usable_area`, plus all 6 VRR/tearing fields).
     - Expose accessors on `IpcServer` for compositor runtime synchronization:
       - `pub fn sync_output_hardware_state(&mut self, name: impl Into<String>, vrr_support: VrrSupportState, vrr_enabled: bool, tearing_supported: bool, tearing_active: bool)` (preserves `vrr_mode` and `allow_tearing` policy while updating connector name and live hardware/active flags).
       - `pub fn set_output_display_policy(&mut self, vrr_mode: VrrMode, allow_tearing: bool)` (used on initial config load).
       - `pub fn output_display_state(&self) -> &OutputDisplayState`.
  4. `components/tycho-compositor/src/lib.rs` & `drm_backend.rs`:
     - Re-export `load_output_profiles_file`, `load_output_profiles_from_str`, `VrrMode`, `VrrSupportState`, and `OutputDisplayState` from `lib.rs`.
     - Update the existing `OutputProfileConfig` literal in `drm_backend.rs` (`drm_backend_rejects_invalid_output_profile_before_session_init`) with `vrr: VrrMode::Off, allow_tearing: false`.

Must still work:
  - Existing `outputs.toml` files without `vrr` or `allow_tearing` keys parse cleanly with defaults `vrr = VrrMode::Off` and `allow_tearing = false`.
  - Existing `GetOutputs`, `GetState`, `SubscribeEvents`, and `session_locked` IPC tests continue passing with zero breaking JSON wire changes.

Drops: none

Tests:
  - `load_output_profiles_parses_defaults_and_vrr_tearing_fields`: parse TOML with two `[[outputs]]` entries — one omitting `vrr`/`allow_tearing` (asserting `VrrMode::Off` and `false`) and one setting `vrr = "fullscreen-only"` and `allow_tearing = true` (asserting exact parsed values and propagated `ResolvedOutput` fields), plus verify invalid `vrr = "bogus"` or overlapping explicit positions return `Err`.
  - `ipc_set_output_vrr_and_tearing_updates_get_outputs_and_broadcasts_event`: connect subscriber + client to `IpcServer`, send `SetOutputVrr { output: None, mode: VrrMode::FullscreenOnly }` and `SetOutputTearing { output: Some("DP-1".into()), allow_tearing: true }` (after `sync_output_hardware_state("DP-1", ...)`), verify `Ack`, verify subscriber receives `IpcEvent::OutputsChanged`, verify `GetOutputs` reflects updated `vrr_mode`/`allow_tearing`/`vrr_support`, verify unknown connector returns `code == "output_not_found"`, and verify both commands return `code == "session_locked"` when `locked == true`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub enum VrrMode' components/tycho-compositor/src/output_config.rs && grep -qE 'pub fn load_output_profiles_file' components/tycho-compositor/src/output_config.rs && grep -qE 'SetOutputVrr' components/tycho-compositor/src/ipc.rs && grep -qE 'SetOutputTearing' components/tycho-compositor/src/ipc.rs && grep -qE 'fn load_output_profiles_parses_defaults_and_vrr_tearing_fields\(' components/tycho-compositor/src/output_config.rs && grep -qE 'fn ipc_set_output_vrr_and_tearing_updates_get_outputs_and_broadcasts_event\(' components/tycho-compositor/src/ipc.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3AE: Wire DRM/KMS VRR Detection & Application, Async-Flip Probing, `--outputs-config`, and Live IPC Sync in `tycho-compositor`

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 3AE: Wire DRM/KMS per-output Adaptive Sync detection (`vrr_supported`/`use_vrr`), `resolve_target_vrr_enabled`, async-flip driver capability probing, `--outputs-config <PATH>` CLI support, and live IPC VRR/tearing runtime sync in `tycho-compositor` (`D9`, `Carbon` escalation candidate).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/drm_backend.rs
  - components/tycho-compositor/src/main.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/tearing.rs:1-160 (TearingHint, evaluate_tearing_active)
  - components/tycho-compositor/src/output_config.rs:1-120 (VrrMode, VrrSupportState, OutputProfileConfig, load_output_profiles_file)
  - components/tycho-compositor/src/ipc.rs:60-165,250-300 (OutputDisplayState, sync_output_hardware_state, set_output_display_policy)
  - components/tycho-compositor/src/state.rs:1854-1955 (poll_ipc, active_tearing_surface_hint, should_tear_next_frame)
  - components/tycho-compositor/src/drm_backend.rs:650-1460 (run_drm_compositor, build_gbm_scanout_surface, reconfigure_scanout, render_and_queue_flip, main DRM loop)
  - components/tycho-compositor/src/main.rs:19-165,470-547 (CliArgs, parse_args_from, run_headless, run_winit, main)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `tearing.rs`, `ipc.rs`, `output_config.rs`, `shell.rs`, `lib.rs`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'SetOutputVrr' components/tycho-compositor/src/ipc.rs && grep -qE 'pub fn load_output_profiles_file' components/tycho-compositor/src/output_config.rs

[MUTATION_SPEC]
Goal: Connect `wp-tearing-control-v1`, `outputs.toml`, and `SetOutputVrr`/`SetOutputTearing` IPC into `TychoCompositorState`, the `drm-kms` scanout loop, and `tycho-compositor` CLI (`--outputs-config <PATH>`) while keeping `FramePacer`, `ScanoutBufferState`, VT switches, hotplug recovery, and `ext-session-lock-v1` blackout invariant-safe.

Contract & Behavior:
  1. `components/tycho-compositor/src/state.rs`:
     - Track `output_display: OutputDisplayState` on `TychoCompositorState` (initialized with defaults and kept synchronized with `IpcServer`):
       - `pub fn set_output_display_policy(&mut self, name: Option<String>, vrr_mode: VrrMode, allow_tearing: bool)`: updates connector name (if `Some`), `vrr_mode`, and `allow_tearing`, mirrors into `self.ipc_server`, recalculates `tearing_active`, and broadcasts `IpcEvent::OutputsChanged` if changed.
       - `pub fn update_output_hardware_caps(&mut self, name: impl Into<String>, vrr_support: VrrSupportState, vrr_enabled: bool, tearing_supported: bool)`: updates connector name and live DRM capabilities/active VRR flag, recalculates `tearing_active = self.should_tear_next_frame(self.output_display.allow_tearing, tearing_supported)`, syncs into `self.ipc_server`, and broadcasts `IpcEvent::OutputsChanged` when observable `OutputDisplayState` changes.
       - `pub fn output_display_state(&self) -> &OutputDisplayState`.
       - `pub fn has_fullscreen_window(&self) -> bool`: returns `true` iff `!self.is_session_locked()` and the active workspace's focused window is mapped in `WindowMode::Fullscreen`.
     - In `poll_ipc()`: before calling `ipc.poll_once(...)`, push current `output_display` hardware/active flags (`name`, `vrr_support`, `vrr_enabled`, `tearing_supported`, and freshly evaluated `tearing_active`) via `ipc.sync_output_hardware_state(...)`; after `ipc.poll_once(...)`, read back `ipc.output_display_state()` (`vrr_mode` and `allow_tearing`), and if either policy field changed, update `self.output_display` and call `self.request_redraw()` so the DRM backend applies the new VRR/tearing policy on the next cycle.
     - Recalculate `tearing_active` whenever `poll_ipc()` or `update_output_hardware_caps()` runs (and ensure `tearing_active` is always `false` while `self.is_session_locked()`).
  2. `components/tycho-compositor/src/drm_backend.rs`:
     - Add pure, feature-independent policy helper:
       `pub const fn resolve_target_vrr_enabled(mode: VrrMode, support: VrrSupportState, session_locked: bool, has_fullscreen_window: bool) -> bool`
       - Returns `false` when `matches!(support, VrrSupportState::NotSupported)` or `session_locked`.
       - Otherwise: `VrrMode::Off => false`, `VrrMode::On => true`, `VrrMode::FullscreenOnly => has_fullscreen_window`.
     - Under `#[cfg(feature = "drm-kms")]`:
       - Map `smithay::backend::drm::VrrSupport` -> `VrrSupportState` (`Supported`, `RequiresModeset`, `NotSupported`; `Err(_)` -> `NotSupported`).
       - Query DRM driver async page-flip capability via `smithay::reexports::drm::Device::get_driver_capability`: check `DriverCapability::ASyncPageFlip` when `gbm_surface.surface().is_legacy()` and `DriverCapability::AtomicASyncPageFlip` for atomic surfaces (`Ok(v) if v != 0`).
       - Store resolved connector name (e.g. `"DP-1"`), `vrr_support: VrrSupportState`, and `async_flip_supported: bool` on `ActiveScanout`.
       - Seed `bootstrap.state.set_output_display_policy(...)` from the matching `OutputProfileConfig` in `config.output_profiles` (matching resolved connector name, falling back to `config.output_profiles.first()`), and push initial hardware capabilities via `bootstrap.state.update_output_hardware_caps(...)`.
       - Implement `sync_vrr_and_tearing(&mut self)` on `DrmRuntime`:
         - If `self.scanout` is `Some(scanout)`: compute `desired_vrr = resolve_target_vrr_enabled(policy.vrr_mode, scanout.vrr_support, locked, has_fullscreen)`. If `desired_vrr != scanout.gbm_surface.vrr_enabled()`, call `scanout.gbm_surface.use_vrr(desired_vrr)` (logging a warning on `Err` without crashing or wedging `ScanoutBufferState`). Read actual `scanout.gbm_surface.vrr_enabled()` and call `self.bootstrap.state.update_output_hardware_caps(&scanout.connector_name, scanout.vrr_support, actual_vrr, scanout.async_flip_supported)`.
         - When `desired_vrr` changed successfully, call `self.bootstrap.state.request_redraw()` so the pending VRR change commits cleanly on the next scanout cycle (noting that Smithay 0.7's `GbmBufferedSurface::queue_buffer` handles atomic `commit_pending()` modesets automatically when `VrrSupport::RequiresModeset`, and continues submitting frames through `GbmBufferedSurface::queue_buffer` without violating `pending_fb` / `FramePacer` invariants).
       - Call `runtime.sync_vrr_and_tearing()` after initial scanout creation, after `reconfigure_scanout` / VT-switch reset (`ResetAfterVtSwitch`), and in the main DRM loop right after `poll_ipc()` and `cleanup_dead_lock_surfaces()` before checking `can_commit(...)`.
  3. `components/tycho-compositor/src/main.rs`:
     - Add `--outputs-config <PATH>` CLI flag to `CliArgs` and `parse_args_from` (with `--help` usage text updated; missing value returns `Err`).
     - When `--outputs-config <PATH>` is supplied, load and validate profiles via `load_output_profiles_file(&path)` upfront (including during `--check-init`, failing fast with non-zero exit code on missing/invalid TOML or overlapping/invalid outputs).
     - Pass loaded `output_profiles` into `DrmBackendConfig { output_profiles, ... }` for `Backend::Drm`, and apply the first loaded profile's `(Some(connector), vrr, allow_tearing)` policy onto `TychoCompositorState` for `Backend::Headless` and `Backend::Winit`.

Must still work:
  - `FramePacer`, `ScanoutBufferState`, VT-switch `ResetAfterVtSwitch`, hotplug `PreserveInFlightFlip`, and `ext-session-lock-v1` render/screencopy blackout remain completely intact with zero spin-loops or double-`pending_fb` regressions.
  - Default `--backend headless|winit|drm` without `--outputs-config` works identically to Phase 3D.
  - All existing `tycho-compositor` tests pass under default, `--no-default-features`, and `--all-features`.

Drops: none

Tests:
  - `resolve_target_vrr_enabled_respects_mode_support_fullscreen_and_lock`: verify every combination of `VrrMode::{Off, On, FullscreenOnly}` × `VrrSupportState::{NotSupported, RequiresModeset, Supported}` × `session_locked` × `has_fullscreen_window` -> returns `false` whenever `NotSupported` or `session_locked == true`, `true` for `On` when supported & unlocked, and matches `has_fullscreen_window` for `FullscreenOnly`.
  - `compositor_ipc_vrr_and_tearing_toggle_syncs_state_and_requests_redraw`: start headless `TychoCompositorState` with `IpcServer`, send `SetOutputVrr { output: None, mode: VrrMode::On }` and `SetOutputTearing { output: None, allow_tearing: true }`, call `poll_ipc()`, and verify `state.output_display_state()` updates, `state.needs_redraw()` becomes `true`, and `GetOutputs` reflects the updated state.
  - `parse_args_accepts_outputs_config_and_rejects_missing_value`: verify `--outputs-config /etc/tycho/outputs.toml` parses into `Some(PathBuf::from("/etc/tycho/outputs.toml"))`, omitting it yields `None`, and bare `--outputs-config` returns `Err`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo clippy --workspace --all-targets --no-default-features -- -D warnings && cargo test --workspace && cargo test --workspace --all-features) && grep -qE 'pub const fn resolve_target_vrr_enabled' components/tycho-compositor/src/drm_backend.rs && grep -qF -- '--outputs-config' components/tycho-compositor/src/main.rs && grep -qE 'fn resolve_target_vrr_enabled_respects_mode_support_fullscreen_and_lock\(' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn compositor_ipc_vrr_and_tearing_toggle_syncs_state_and_requests_redraw\(' components/tycho-compositor/src/state.rs && grep -qE 'fn parse_args_accepts_outputs_config_and_rejects_missing_value\(' components/tycho-compositor/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 3AF: Align `display-wallpaper` `outputs.toml`, Verifier, and Compositor/Display READMEs with VRR & Tearing Schema

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 3AF: Update `components/display-wallpaper/config/outputs.toml`, `tycho-display-wallpaper-verify.sh`, `components/display-wallpaper/README.md`, and `components/tycho-compositor/README.md` to declare and validate `vrr` and `allow_tearing` fields and document Phase 3E VRR/`wp-tearing-control-v1` contracts (`D9`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/display-wallpaper/config/outputs.toml
  - components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh
  - components/display-wallpaper/README.md
  - components/tycho-compositor/README.md
READ_ONLY_REFS:
  - components/tycho-compositor/src/output_config.rs:1-80 (OutputProfileConfig, VrrMode kebab-case values, allow_tearing)
  - components/tycho-compositor/src/ipc.rs:58-120 (SetOutputVrr, SetOutputTearing, OutputInfo fields)
  - components/display-wallpaper/config/outputs.toml:1-53 (existing 32:9, 21:9, 16:9 profiles)
  - components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh:104-120 (outputs.toml checks)
  - components/display-wallpaper/README.md:1-60 (schema documentation)
  - components/tycho-compositor/README.md:1-31 (protocol & IPC documentation)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify Rust source files, `Cargo.toml`, `Cargo.lock`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qF -- '--outputs-config' components/tycho-compositor/src/main.rs

[MUTATION_SPEC]
Goal: Keep `display-wallpaper/config/outputs.toml` 100% schema-aligned with `tycho-compositor`'s `OutputProfileConfig` (including `vrr` and `allow_tearing`), verify it automatically in both `tycho-display-wallpaper-verify.sh --self-test` and `tycho-compositor --outputs-config ... --check-init`, and update both component READMEs to document Phase 3E gaming display features.

Contract & Behavior:
  1. `components/display-wallpaper/config/outputs.toml`:
     - Document `vrr` (`"off" | "on" | "fullscreen-only"`, default `"off"`) and `allow_tearing` (`bool`, default `false`) in the header schema comment.
     - Add `vrr = "fullscreen-only"` and `allow_tearing = false` to the active `32:9` `DP-1` `[[outputs]]` profile, and add commented `vrr` / `allow_tearing` fields to the `21:9`, `16:9` QHD, and `16:9` FHD example profiles so every profile reflects the full `OutputProfileConfig` contract.
  2. `components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh`:
     - Extend section 4 (`outputs.toml` validation) to assert `vrr = "(off|on|fullscreen-only)"` and `allow_tearing = (true|false)` appear on active (non-commented) lines in `config/outputs.toml`.
     - Preserve zero `eval`, zero `python`/`python3`, zero hardcoded `/home/`, and all existing self-test checks.
  3. `components/display-wallpaper/README.md`:
     - Document the `vrr` (`off` | `on` | `fullscreen-only`) and `allow_tearing` fields in `outputs.toml` and note live toggling via `tycho-compositor` IPC (`SetOutputVrr` / `SetOutputTearing`) and `tycho-control`.
  4. `components/tycho-compositor/README.md`:
     - Update Target Phase to `Phase 1–2, 3E`, list `wp_tearing_control_v1` + DRM/KMS Adaptive Sync (VRR) under Responsibilities, and document `--outputs-config <PATH>` plus `SetOutputVrr` / `SetOutputTearing` IPC commands and Smithay 0.7's `GbmBufferedSurface` synchronous flip boundary.

Must still work:
  - `components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh --self-test` passes completely offline.
  - `tycho-compositor --backend headless --outputs-config ../display-wallpaper/config/outputs.toml --check-init` parses and validates `outputs.toml` cleanly and exits `0`.
  - Zero `eval`, `python`, hardcoded `/home/`, `swaymsg`, or `COSMIC` references introduced.

Drops: none

Tests:
  - `tycho-display-wallpaper-verify.sh --self-test`: validates active `vrr` and `allow_tearing` fields in `outputs.toml` alongside all existing wallpaper daemon checks.
  - `tycho-compositor --outputs-config ../display-wallpaper/config/outputs.toml --check-init`: end-to-end proof that `display-wallpaper/config/outputs.toml` parses cleanly through `tycho_compositor::output_config::load_output_profiles_file`.

[POST_GATE]
rktb --path . audit --strict && components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh --self-test && (cd components/tycho-compositor && tmp_rt="$(mktemp -d)" && XDG_RUNTIME_DIR="$tmp_rt" cargo run --quiet -- --backend headless --outputs-config ../display-wallpaper/config/outputs.toml --socket "$tmp_rt/tycho.sock" --check-init; rc=$?; rm -rf "$tmp_rt"; exit "$rc") && grep -qE '^vrr[[:space:]]*=[[:space:]]*"(off|on|fullscreen-only)"$' components/display-wallpaper/config/outputs.toml && grep -qE '^allow_tearing[[:space:]]*=[[:space:]]*(true|false)$' components/display-wallpaper/config/outputs.toml && grep -qF 'wp_tearing_control_v1' components/tycho-compositor/README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4A: Fix `tycho-compositor` DRM VRR Retry Latch & `poll_ipc` `tearing_active` Broadcast (`BUG-0079`, `BUG-0080`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0079`, `BUG-0080`

```text
[STEP_ID]
STEP 4A: Latch DRM `use_vrr()` attempts on `ActiveScanout` to eliminate per-tick failing ioctl/warn spam (`BUG-0079`) and broadcast `IpcEvent::OutputsChanged` in `TychoState::poll_ipc()` whenever `tearing_active` transitions (`BUG-0080`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/drm_backend.rs
  - components/tycho-compositor/src/state.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/drm_backend.rs:351-403 (VtSwitchSurfaceReset, try_reset_scanout_after_vt_switch)
  - components/tycho-compositor/src/drm_backend.rs:883-969 (ActiveScanout, build_gbm_scanout_surface)
  - components/tycho-compositor/src/drm_backend.rs:1072-1155 (sync_vrr_and_tearing, reconfigure_scanout)
  - components/tycho-compositor/src/state.rs:544-608 (set_output_display_policy, update_output_hardware_caps)
  - components/tycho-compositor/src/state.rs:2000-2065 (poll_ipc)
  - components/tycho-compositor/src/state.rs:6317-6419 (compositor_ipc_vrr_and_tearing_toggle_syncs_state_and_requests_redraw)
  - components/tycho-compositor/src/ipc.rs:865-915 (SetOutputVrr, SetOutputTearing, IpcEvent::OutputsChanged)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `ipc.rs`, `tearing.rs`, `output_config.rs`, `main.rs`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Stop failing DRM `use_vrr()` calls from retrying and spamming warnings on every event-loop tick, and ensure IPC event subscribers (`bar`, `tycho-control`) reliably receive `IpcEvent::OutputsChanged` whenever `tearing_active` transitions via `wp_tearing_control_v1` hints, fullscreen toggles, or session lock/unlock.

Contract & Behavior:
  1. `components/tycho-compositor/src/drm_backend.rs` (`BUG-0079`):
     - Define pure helper `pub fn should_attempt_vrr_update(desired_vrr: bool, actual_vrr: bool, last_attempted: Option<bool>) -> bool` (compiled unconditionally so default and `--features drm-kms` unit tests both exercise it): returns `true` if and only if `desired_vrr != actual_vrr && last_attempted != Some(desired_vrr)`.
     - Add `last_attempted_vrr: Option<bool>` to `ActiveScanout`, initialized to `None` in `build_gbm_scanout_surface()`.
     - In `DrmRuntime::sync_vrr_and_tearing()`:
       - Read `actual_vrr = scanout.gbm_surface.vrr_enabled()`.
       - When `desired_vrr == actual_vrr`, clear `scanout.last_attempted_vrr = None`.
       - Otherwise, call `scanout.gbm_surface.use_vrr(desired_vrr)` only when `should_attempt_vrr_update(desired_vrr, actual_vrr, scanout.last_attempted_vrr)` is `true`: record `scanout.last_attempted_vrr = Some(desired_vrr)` before/on failure; on `Ok(())`, set `vrr_changed = true` and clear `scanout.last_attempted_vrr = None`; on `Err(err)`, log the single `tracing::warn!` and keep `last_attempted_vrr = Some(desired_vrr)` so subsequent loop ticks do not retry or spam logs while `desired_vrr` remains unchanged.
     - Clear `last_attempted_vrr = None` on VT-switch surface reset (`ActiveScanout::reset_swapchain_buffers()`) and on `UnchangedScanoutAction::RefreshSurfaceState` in `reconfigure_scanout()` (rebuilt scanouts naturally start with `None`).
  2. `components/tycho-compositor/src/state.rs` (`BUG-0080`):
     - In `TychoState::poll_ipc()`:
       - Capture `prev_tearing_active = self.output_display.tearing_active` prior to computing `pre_poll_tearing_active = self.should_tear_next_frame(self.output_display.allow_tearing, self.output_display.tearing_supported)`.
       - Update `self.output_display.tearing_active = pre_poll_tearing_active`, sync hardware state into `ipc` via `ipc.sync_output_hardware_state(...)` before `ipc.poll_once(&mut self.workspaces)`, and record `tearing_changed_pre_poll = pre_poll_tearing_active != prev_tearing_active`.
       - After `ipc.poll_once(&mut self.workspaces)`, recompute `updated_tearing_active` and sync into `ipc` if it differs (`tearing_changed_post_poll`).
       - Whenever `(tearing_changed_pre_poll || tearing_changed_post_poll) && !display_policy_changed` (so `SetOutputVrr`/`SetOutputTearing` do not emit duplicate `OutputsChanged` events), call `ipc.broadcast_event(&IpcEvent::OutputsChanged)` before storing `self.ipc_server = Some(ipc)`, and call `self.request_redraw()`.

Must still work:
  - Existing DRM VRR transitions (`Off` / `On` / `FullscreenOnly`), `update_output_hardware_caps()`, `SetOutputVrr` / `SetOutputTearing` IPC toggles, and all existing `tycho-compositor` default and `--features drm-kms` tests continue passing unchanged.
  - No duplicate `IpcEvent::OutputsChanged` emitted when `SetOutputTearing` toggles `allow_tearing` or when steady-state `poll_ipc()` ticks run with unchanged `tearing_active`.

Drops: none

Tests:
  - `should_attempt_vrr_update_latches_failed_attempts_and_resets` in `components/tycho-compositor/src/drm_backend.rs`: asserts `should_attempt_vrr_update` returns `true` for `(true, false, None)` and `(false, true, Some(true))`, and returns `false` for `(true, false, Some(true))`, `(false, true, Some(false))`, `(true, true, None)`, and `(false, false, Some(true))`.
  - `poll_ipc_broadcasts_outputs_changed_when_tearing_active_transitions` in `components/tycho-compositor/src/state.rs`: attaches a live `IpcServer` and `SubscribeEvents` client to `TychoState` with `allow_tearing = true`, `tearing_supported = true`, and a focused fullscreen `xdg_toplevel`; commits `wp_tearing_control_v1` `PresentationHint::Async`, calls `poll_ipc()`, asserts the subscriber receives `IpcEvent::OutputsChanged` and `GetOutputs` reports `tearing_active == true`; runs another `poll_ipc()` with no change and asserts no spurious event is queued; then commits `PresentationHint::Vsync` (or drops fullscreen), calls `poll_ipc()`, and asserts `IpcEvent::OutputsChanged` is broadcast again with `tearing_active == false`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo clippy --features drm-kms --all-targets -- -D warnings && cargo test --features drm-kms --lib) && grep -qE 'pub fn should_attempt_vrr_update' components/tycho-compositor/src/drm_backend.rs && grep -qF 'last_attempted_vrr' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn should_attempt_vrr_update_latches_failed_attempts_and_resets' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn poll_ipc_broadcasts_outputs_changed_when_tearing_active_transitions' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4B: Implement `network` Core Crate (`NetworkBackend`, `systemd-networkd` + `iwd`, `bluetui`/`bluez`, JSON CLI) (`D7`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 4B: Create standalone Rust crate `tycho-network` (`tycho-network-ctl` CLI) under `components/network/` implementing the swappable `NetworkBackend` trait, Debian `systemd-networkd` + `iwd` backend, `bluetui`/`bluez` Bluetooth status & slot launcher, and versioned JSON `NetworkSnapshot` contract (`D7`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/network/Cargo.toml (NEW)
  - components/network/Cargo.lock (NEW)
  - components/network/src/lib.rs (NEW)
  - components/network/src/backend.rs (NEW)
  - components/network/src/main.rs (NEW)
READ_ONLY_REFS:
  - components/network/README.md:1-19 (network responsibilities and out-of-scope boundaries)
  - .rocket/components/network.toml:1-36 (component metadata and network_f1)
  - components/audio-media/Cargo.toml:1-18 (offline-cached dependency pattern)
  - components/audio-media/src/lib.rs:1-60 (versioned JSON contract and CommandRunner/error pattern)
  - docs/DE_ARCHITECTURE.md:17,29,74,128 (non-workspace isolation and D7 networking/Bluetooth spec)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` workspace and NEVER add path dependencies to other components. Resolve `Cargo.lock` strictly offline (`CARGO_NET_OFFLINE=true`) using pre-cached crates (`serde`, `serde_json`, `toml`, `thiserror`). Do not modify `.rocket/*`, `.tracker/*`, `components/network/README.md`, `components/network/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver an isolated, testable networking & Bluetooth Rust library and CLI (`tycho-network-ctl`) backed by a swappable `NetworkBackend` trait defaulting to Debian's `systemd-networkd` + `iwd` + `bluez`/`bluetui` so `tycho-control` and `bar` can inspect and control networking without coupling to a hardcoded daemon.

Contract & Behavior:
  1. Standalone crate manifest (`components/network/Cargo.toml`, `Cargo.lock`):
     - Package `tycho-network`, `edition = "2021"`, `[lib] name = "tycho_network"`, `[[bin]] name = "tycho-network-ctl" path = "src/main.rs"`.
     - Direct dependencies strictly from offline cache: `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`. Zero workspace, zero path deps, zero network fetches.
  2. Versioned JSON contract & command runner (`components/network/src/lib.rs`):
     - `pub const NETWORK_CONTRACT_VERSION: u32 = 1;`
     - `pub enum NetworkError` (`thiserror::Error`) with variants covering `Validation(String)`, `ParseError(String)`, `CommandSpawn { program: String, source: std::io::Error }`, `CommandFailed { command: String, code: Option<i32>, stderr: String }`, `NotFound(String)`, `Unsupported(String)`, and `Io(#[from] std::io::Error)`.
     - `pub struct CommandOutput { pub status_code: i32, pub stdout: String, pub stderr: String }`
     - `pub trait CommandRunner { fn run(&self, program: &str, args: &[&str], stdin: Option<&[u8]>) -> Result<CommandOutput, NetworkError>; }` + `pub struct SystemCommandRunner` executing real OS commands (piping `stdin` when `Some`).
     - Serializable structs (`#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]`):
       - `pub struct NetworkLink { pub index: u32, pub name: String, pub link_type: String, pub operational_state: String, pub setup_state: String }`
       - `pub struct WifiNetwork { pub ssid: String, pub security: String, pub signal_bars: u8, pub connected: bool }`
       - `pub struct BluetoothStatus { pub powered: bool, pub discoverable: bool, pub connected_devices: Vec<String>, pub tui_command: String }`
       - `pub struct NetworkSnapshot { pub version: u32, pub backend: String, pub links: Vec<NetworkLink>, pub wifi_interface: Option<String>, pub active_ssid: Option<String>, pub bluetooth: BluetoothStatus }`
     - Re-export `pub mod backend;` and primary `backend` symbols.
  3. Swappable `NetworkBackend` trait & Debian `systemd-networkd` + `iwd` backend (`components/network/src/backend.rs`):
     - `pub trait NetworkBackend`:
       - `fn backend_name(&self) -> &'static str;`
       - `fn list_links(&self) -> Result<Vec<NetworkLink>, NetworkError>;`
       - `fn scan_wifi(&self, iface: &str) -> Result<Vec<WifiNetwork>, NetworkError>;`
       - `fn connect_wifi(&self, iface: &str, ssid: &str, passphrase: Option<&str>) -> Result<(), NetworkError>;`
       - `fn disconnect_wifi(&self, iface: &str) -> Result<(), NetworkError>;`
       - `fn bluetooth_status(&self) -> Result<BluetoothStatus, NetworkError>;`
       - `fn set_bluetooth_power(&self, powered: bool) -> Result<(), NetworkError>;`
       - `fn snapshot(&self) -> Result<NetworkSnapshot, NetworkError>;`
     - Input validators:
       - `pub fn validate_interface_name(iface: &str) -> Result<(), NetworkError>`: enforces `1..=15` ASCII chars matching `^[A-Za-z0-9][A-Za-z0-9._-]{0,14}$` (rejecting empty, leading `-`/`.`, spaces, `/`, control chars).
       - `pub fn validate_ssid(ssid: &str) -> Result<(), NetworkError>`: enforces non-empty UTF-8 string `<= 32` bytes containing no NUL (`\0`), `\r`, or `\n`.
       - `pub fn resolve_bluetooth_tui_command(override_cmd: Option<&str>) -> Result<String, NetworkError>`: defaults to `"bluetui"` when `None`, accepts a non-empty trimmed command with no NUL/newline/control chars when `Some`, and rejects empty/whitespace-only or control-char strings.
     - Parsers:
       - `pub fn parse_networkctl_list(output: &str) -> Vec<NetworkLink>`: parses `networkctl list --no-legend --no-pager` rows (`IDX LINK TYPE OPERATIONAL SETUP`), skipping blank/header/malformed lines.
       - `pub fn parse_iwctl_get_networks(output: &str) -> Vec<WifiNetwork>`: strips ANSI CSI escape codes, skips header/separator lines, detects connected `>` marker, preserves spaces in SSIDs, extracts security column and signal bar count (`0..=4` from `*` characters).
       - `pub fn parse_bluetoothctl_show(output: &str) -> (bool, bool)` and `pub fn parse_bluetoothctl_devices(output: &str) -> Vec<String>`: extract `(powered, discoverable)` from `Powered: yes|no` / `Discoverable: yes|no` and device names from `Device <MAC> <Name>` lines.
     - `pub struct SystemdIwdBackend<'a>` over `&'a dyn CommandRunner` (with optional `bluetooth_tui_override: Option<String>`):
       - `backend_name()` returns `"systemd-networkd+iwd"`.
       - `list_links()` invokes `networkctl list --no-legend --no-pager`.
       - `scan_wifi(iface)` validates `iface`, runs `iwctl station <iface> scan` (best-effort; ignore transient scan-in-progress stderr if `get-networks` succeeds) and `iwctl station <iface> get-networks`.
       - `connect_wifi(iface, ssid, passphrase)` validates `iface`, `ssid`, and rejects NUL/newline in `passphrase`; invokes `iwctl [--passphrase <pass>] station <iface> connect <ssid>` (never logging passphrase in errors).
       - `disconnect_wifi(iface)` validates `iface` and invokes `iwctl station <iface> disconnect`.
       - `bluetooth_status()` queries `bluetoothctl show` and `bluetoothctl devices Connected` (gracefully returning `powered: false, discoverable: false, connected_devices: []` if `bluetoothctl` reports no default controller) and populates `tui_command` via `resolve_bluetooth_tui_command(...)`.
       - `set_bluetooth_power(powered)` runs `bluetoothctl power on|off`.
       - `snapshot()` composes `NetworkSnapshot` with `version: NETWORK_CONTRACT_VERSION`, `links`, first `"wlan"` link as `wifi_interface`, active SSID from `get-networks` when a Wi-Fi link is present, and `bluetooth` status.
  4. CLI (`components/network/src/main.rs` — `tycho-network-ctl`):
     - Honors `TYCHO_BLUETOOTH_TUI` env var for the `bluetui` slot override.
     - Subcommands: `status`, `wifi scan <IFACE>`, `wifi connect <IFACE> <SSID> [--passphrase-stdin]`, `wifi disconnect <IFACE>`, `bt status`, `bt power <on|off>`, `bt launch-cmd`, plus `--dry-run` and `--help`/`-h`.
     - Prints single-line JSON to stdout; `--dry-run` validates all inputs and prints a planned JSON object without spawning system commands (redacting any passphrase).

Must still work:
  - `rktb --path . audit --strict` exits `0`; zero live `systemd-networkd`, `iwd`, or `bluez` daemons required for `cargo test --workspace`.
  - No real IPs, MACs, SSIDs, or hostnames in tests (use reserved placeholders such as `example-wifi`, `02:00:00:00:00:01`).

Drops: none

Tests:
  - `parse_networkctl_and_iwctl_outputs_accurately` in `components/network/src/backend.rs`: feeds realistic `networkctl list --no-legend --no-pager` output (loopback, `eth0` `ether`, `wlan0` `wlan`) and ANSI-colored `iwctl station wlan0 get-networks` output (including connected `>` row and multi-word SSID `"Office Guest Net"`) and asserts exact parsed `NetworkLink` and `WifiNetwork` structs.
  - `systemd_iwd_backend_snapshot_and_wifi_validation` in `components/network/src/backend.rs`: drives `SystemdIwdBackend` with a mock `CommandRunner`, verifies `snapshot()` returns `version == 1`, `backend == "systemd-networkd+iwd"`, `wifi_interface == Some("wlan0")`, and `active_ssid == Some("Office Guest Net")`, and asserts `validate_interface_name` / `validate_ssid` reject `../eth0`, `-bad`, empty, and newline-injected values.
  - `bluetooth_status_and_bluetui_slot_override` in `components/network/src/backend.rs`: verifies `bluetooth_status()` parses `Powered: yes`, `Discoverable: no`, and connected device names from `bluetoothctl`, defaults `tui_command` to `"bluetui"`, honors a valid custom slot override (`"custom-bt-tui"`), and rejects empty or newline-containing overrides.

[POST_GATE]
rktb --path . audit --strict && (cd components/network && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub trait NetworkBackend' components/network/src/backend.rs && grep -qE 'pub struct SystemdIwdBackend' components/network/src/backend.rs && grep -qE 'pub struct NetworkSnapshot' components/network/src/lib.rs && grep -qE 'fn parse_networkctl_and_iwctl_outputs_accurately' components/network/src/backend.rs && grep -qE 'fn systemd_iwd_backend_snapshot_and_wifi_validation' components/network/src/backend.rs && grep -qE 'fn bluetooth_status_and_bluetui_slot_override' components/network/src/backend.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4C: Add WireGuard/OpenVPN Manual & File Ingestion, Privileged Rust Polkit Helper, Policy XML & README to `network` (`D7`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 4C: Add WireGuard (`.conf` via `wg-quick@`) and OpenVPN (`.ovpn` via `openvpn-client@`) manual entry + config-file upload ingestion, hardened Rust Polkit helper (`tycho-network-helper`), Polkit policy XML, CLI `vpn` subcommands, and README updates to `components/network/` (`D7`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/network/Cargo.toml
  - components/network/Cargo.lock
  - components/network/src/vpn.rs (NEW)
  - components/network/src/bin/tycho-network-helper.rs (NEW)
  - components/network/src/lib.rs
  - components/network/src/main.rs
  - components/network/polkit/org.tycho.network.policy (NEW)
  - components/network/README.md
READ_ONLY_REFS:
  - components/network/src/lib.rs:1-120 (NetworkError, CommandRunner, NETWORK_CONTRACT_VERSION)
  - components/network/src/backend.rs:1-80 (SystemdIwdBackend, validators)
  - components/portals-polkit/README.md:24-43 (Polkit agent & install path conventions)
  - docs/DE_ARCHITECTURE.md:29,74,128 (D7 WireGuard/OpenVPN + Polkit helper requirements)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` workspace and NEVER add path dependencies to other components. Resolve `Cargo.lock` strictly offline (`CARGO_NET_OFFLINE=true`). Do not modify `.rocket/*`, `.tracker/*`, `components/network/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/network/Cargo.toml && grep -qE 'pub trait NetworkBackend' components/network/src/backend.rs

[MUTATION_SPEC]
Goal: Enable safe WireGuard (`.conf`) and OpenVPN (`.ovpn`) profile ingestion (both structured manual entry and config-file upload) plus systemd tunnel control through a hardened, least-privilege Rust Polkit helper (`tycho-network-helper`) and Polkit policy XML.

Contract & Behavior:
  1. `components/network/Cargo.toml`:
     - Add second binary target `[[bin]] name = "tycho-network-helper" path = "src/bin/tycho-network-helper.rs"`.
     - If adding `tempfile = "3"` under `[dev-dependencies]`, resolve strictly offline (`CARGO_NET_OFFLINE=true`).
  2. VPN ingestion, validation & profile management (`components/network/src/vpn.rs`):
     - `pub const MAX_VPN_CONFIG_BYTES: usize = 64 * 1024;`
     - `pub enum VpnKind { WireGuard, OpenVpn }` (serde `kebab-case`: `"wireguard"`, `"openvpn"`), with `pub fn systemd_unit(&self, profile: &str) -> Result<String, NetworkError>` validating `profile` and returning `"wg-quick@{profile}.service"` or `"openvpn-client@{profile}.service"`.
     - `pub enum VpnServiceAction { Up, Down, Enable, Disable, Status }` (serde `kebab-case`).
     - `pub fn validate_vpn_profile_name(name: &str) -> Result<(), NetworkError>`: requires `1..=32` ASCII chars matching `^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$` and forbids `".."` anywhere (blocking path traversal, hidden files, leading `-`, `/`, `@`, whitespace, and shell metacharacters).
     - Manual entry structs & deterministic renderers:
       - `pub struct WireGuardManualConfig { pub address: String, pub private_key: String, pub dns: Vec<String>, pub peer_public_key: String, pub preshared_key: Option<String>, pub endpoint: String, pub allowed_ips: Vec<String>, pub persistent_keepalive: Option<u16> }`
       - `pub fn render_wireguard_manual_config(cfg: &WireGuardManualConfig) -> Result<String, NetworkError>`: rejects empty required fields (`address`, `private_key`, `peer_public_key`, `endpoint`, `allowed_ips`) or any field containing `\r`, `\n`, `\0`, or `[` / `]`, renders valid `[Interface]` + `[Peer]` INI text, and validates via `validate_wireguard_conf`.
       - `pub struct OpenVpnManualConfig { pub remote_host: String, pub remote_port: u16, pub proto: String, pub cipher: Option<String>, pub ca_cert_pem: String, pub client_cert_pem: Option<String>, pub client_key_pem: Option<String>, pub tls_auth_key: Option<String> }`
       - `pub fn render_openvpn_manual_config(cfg: &OpenVpnManualConfig) -> Result<String, NetworkError>`: requires `remote_port > 0`, `proto` in `{"udp", "tcp", "udp4", "udp6", "tcp-client"}`, non-empty `remote_host` and `ca_cert_pem`, rejects control chars/newlines in single-line fields and closing-tag injection in PEM blocks, renders valid `.ovpn` with `client`, `dev tun`, `proto`, `remote <host> <port>`, optional `cipher`, and inline `<ca>` / optional `<cert>` / `<key>` / `<tls-auth>`, and validates via `validate_openvpn_conf`.
     - Upload validators & capped file reader:
       - `pub fn validate_wireguard_conf(raw: &str) -> Result<(), NetworkError>`: enforces `1..=MAX_VPN_CONFIG_BYTES`, rejects NUL bytes, requires `[Interface]` and `[Peer]` sections plus `PrivateKey` and `PublicKey` entries, and **rejects** shell-hook directives (`PreUp`, `PostUp`, `PreDown`, `PostDown`, case-insensitive key check) to prevent root command execution via Polkit upload.
       - `pub fn validate_openvpn_conf(raw: &str) -> Result<(), NetworkError>`: enforces `1..=MAX_VPN_CONFIG_BYTES`, rejects NUL bytes, requires at least one `remote ` directive, and **rejects** script/plugin execution directives (`script-security`, `up`, `down`, `route-up`, `route-pre-down`, `ipchange`, `client-connect`, `client-disconnect`, `learn-address`, `tls-verify`, `auth-user-pass-verify`, `plugin`, case-insensitive first token outside `<...>` inline blocks).
       - `pub fn read_vpn_file_capped(path: &Path) -> Result<String, NetworkError>`: reads at most `MAX_VPN_CONFIG_BYTES + 1` bytes and returns `Err(NetworkError::Validation(_))` if empty or exceeding `MAX_VPN_CONFIG_BYTES`.
     - Testable directory-scoped install/remove/list & service control:
       - `pub fn install_vpn_profile_in_dir(dir: &Path, kind: VpnKind, profile: &str, raw_config: &str) -> Result<PathBuf, NetworkError>`: validates `profile` and `raw_config`, creates `dir` with `0o700` on Unix if absent, refuses if target `<dir>/<profile>.conf` is a symlink (`symlink_metadata`), writes atomically via a temporary file in `dir` created with `0o600` (`OpenOptionsExt::mode(0o600)`) and `fs::rename` to `<dir>/<profile>.conf`.
       - `pub fn remove_vpn_profile_in_dir(dir: &Path, profile: &str) -> Result<bool, NetworkError>`: validates `profile`, refuses symlink target, removes `<dir>/<profile>.conf` if present and returns whether a file was deleted.
       - `pub fn list_vpn_profiles_in_dir(dir: &Path, kind: VpnKind) -> Result<Vec<String>, NetworkError>`: returns sorted valid `<profile>` stems for `.conf` files in `dir` (empty vec if `dir` does not exist).
       - `pub fn control_vpn_service(runner: &dyn CommandRunner, kind: VpnKind, profile: &str, action: VpnServiceAction) -> Result<(), NetworkError>`: invokes `systemctl <start|stop|enable|disable|is-active> <unit>` using `kind.systemd_unit(profile)?`.
  3. Privileged Rust Polkit helper (`components/network/src/bin/tycho-network-helper.rs`):
     - Hardcodes canonical target directories `/etc/wireguard` and `/etc/openvpn/client` (Debian `openvpn-client@<name>.service` reads `/etc/openvpn/client/<name>.conf` even when uploaded from `.ovpn`). **NEVER** accepts target directory overrides via CLI flags or environment variables.
     - Supports exact subcommands:
       - `install <wireguard|openvpn> <PROFILE>` — reads raw config strictly from stdin capped at `MAX_VPN_CONFIG_BYTES + 1` (never via argv so secrets do not leak in `/proc/<pid>/cmdline`), calls `install_vpn_profile_in_dir`.
       - `remove <wireguard|openvpn> <PROFILE>` — best-effort stops/disables unit then calls `remove_vpn_profile_in_dir`.
       - `service <wireguard|openvpn> <PROFILE> <up|down|enable|disable>` — calls `control_vpn_service`.
       - `reload-networkd` — invokes `systemctl reload systemd-networkd.service`.
     - Rejects unknown or malformed arguments with exit code `1`.
  4. Library exports & CLI wiring (`components/network/src/lib.rs`, `components/network/src/main.rs`):
     - Export `pub mod vpn;` and core VPN types from `lib.rs`.
     - Extend `tycho-network-ctl` with `vpn list`, `vpn import-file <wireguard|openvpn> <PROFILE> <PATH>`, `vpn import-manual <wireguard|openvpn> <PROFILE> --json-stdin`, `vpn remove <wireguard|openvpn> <PROFILE>`, and `vpn <up|down|enable|disable> <wireguard|openvpn> <PROFILE>`: validates all inputs locally first, honors `--dry-run` (printing planned JSON action without spawning `pkexec` or exposing private keys), and otherwise invokes `pkexec /usr/libexec/tycho-network-helper ...` passing config content on stdin.
  5. Polkit policy XML & README (`components/network/polkit/org.tycho.network.policy`, `components/network/README.md`):
     - `polkit/org.tycho.network.policy`: valid PolicyKit 1.0 XML defining action `org.tycho.network.manage` (`allow_any=no`, `allow_inactive=no`, `allow_active=auth_admin_keep`, `org.freedesktop.policykit.exec.path=/usr/libexec/tycho-network-helper`).
     - Update `components/network/README.md` with crate binaries (`tycho-network-ctl`, `tycho-network-helper`), `NetworkBackend` trait boundary, JSON contract, WireGuard/OpenVPN manual + upload security policy (blocked hook directives, `0o600` install paths), Polkit install paths, and offline `cargo test` verification.

Must still work:
  - All `STEP 4B` `NetworkBackend`, `networkctl`/`iwctl`, and `bluetui` CLI subcommands and unit tests remain green.
  - Zero real keys, IPs, hostnames, or personal paths in code, tests, or README (use reserved `198.51.100.0/24`, `203.0.113.0/24`, `vpn.example.com`, placeholder base64/PEM strings).

Drops: none

Tests:
  - `wireguard_and_openvpn_manual_and_upload_validation_blocks_hooks` in `components/network/src/vpn.rs`: renders and validates valid `WireGuardManualConfig` (`198.51.100.2/32`, `203.0.113.10:51820`) and `OpenVpnManualConfig` (`vpn.example.com`, `1194`, `udp`), and asserts `validate_wireguard_conf` rejects `PostUp = ...` / `PreDown = ...` and `validate_openvpn_conf` rejects `script-security 2`, `up /bin/sh`, and `plugin /tmp/evil.so`.
  - `vpn_profile_install_enforces_0600_and_rejects_traversal_and_symlinks` in `components/network/src/vpn.rs`: uses a temporary directory to assert `install_vpn_profile_in_dir` writes `<profile>.conf` with Unix mode `0o600`, `list_vpn_profiles_in_dir` returns it, `remove_vpn_profile_in_dir` deletes it, invalid names (`../escape`, `.hidden`, `-flag`, `a@b`) and >64 KiB configs fail validation, and a pre-existing symlink target is rejected without modifying its destination.
  - `vpn_service_control_invokes_exact_systemd_units` in `components/network/src/vpn.rs`: drives `control_vpn_service` with a mock `CommandRunner` and asserts exact `systemctl start|stop|enable|disable` calls for `wg-quick@office.service` and `openvpn-client@corp.service`.

[POST_GATE]
rktb --path . audit --strict && (cd components/network && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && test -f components/network/polkit/org.tycho.network.policy && grep -qF '/usr/libexec/tycho-network-helper' components/network/polkit/org.tycho.network.policy && grep -qE 'pub fn validate_vpn_profile_name' components/network/src/vpn.rs && grep -qE 'pub fn install_vpn_profile_in_dir' components/network/src/vpn.rs && grep -qE 'fn wireguard_and_openvpn_manual_and_upload_validation_blocks_hooks' components/network/src/vpn.rs && grep -qE 'fn vpn_profile_install_enforces_0600_and_rejects_traversal_and_symlinks' components/network/src/vpn.rs && grep -qE 'fn vpn_service_control_invokes_exact_systemd_units' components/network/src/vpn.rs && grep -qF 'tycho-network-helper' components/network/README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4D: Implement `sharing` Core Crate, Declarative `sharing.toml` Schema, Samba Share Renderer & Pluggable Service Slots (`D8`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 4D: Create standalone Rust crate `tycho-sharing` (`tycho-sharing-ctl` CLI) under `components/sharing/` implementing the declarative `sharing.toml` schema/validator, deterministic Samba `tycho-shares.conf` & `systemd-resolved` mDNS renderers, pluggable `wayvnc`/FTP slots, and versioned JSON `SharingSnapshot` contract (`D8`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/sharing/Cargo.toml (NEW)
  - components/sharing/Cargo.lock (NEW)
  - components/sharing/src/lib.rs (NEW)
  - components/sharing/src/config.rs (NEW)
  - components/sharing/src/main.rs (NEW)
READ_ONLY_REFS:
  - components/sharing/README.md:1-19 (sharing responsibilities and out-of-scope boundaries)
  - .rocket/components/sharing.toml:1-37 (component metadata and sharing_f1)
  - components/audio-media/Cargo.toml:1-18 (offline-cached dependency pattern)
  - docs/DE_ARCHITECTURE.md:17,30,75,129 (non-workspace isolation and D8 sharing spec)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` workspace and NEVER add path dependencies to other components. Resolve `Cargo.lock` strictly offline (`CARGO_NET_OFFLINE=true`) using pre-cached crates (`serde`, `serde_json`, `toml`, `thiserror`). Do not modify `.rocket/*`, `.tracker/*`, `components/sharing/README.md`, `components/sharing/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver an isolated, declarative sharing core library and CLI (`tycho-sharing-ctl`) that validates `sharing.toml` configs, renders deterministic Samba share and `systemd-resolved` mDNS drop-ins, resolves pluggable `wayvnc` / FTP slots, and reports a versioned JSON `SharingSnapshot` for `tycho-control`.

Contract & Behavior:
  1. Standalone crate manifest (`components/sharing/Cargo.toml`, `Cargo.lock`):
     - Package `tycho-sharing`, `edition = "2021"`, `[lib] name = "tycho_sharing"`, `[[bin]] name = "tycho-sharing-ctl" path = "src/main.rs"`.
     - Direct dependencies strictly offline-cached: `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`. Zero workspace, zero path deps.
  2. Declarative schema, strict validation & renderers (`components/sharing/src/config.rs`):
     - All config structs derive `Debug, Clone, PartialEq, Eq, Serialize, Deserialize` with `#[serde(deny_unknown_fields)]` and safe-off defaults (`Default`):
       - `pub struct DiscoverabilityConfig { pub mdns_enabled: bool, pub wsdd_enabled: bool, pub lan_cidr: Option<String> }`
       - `pub struct RemoteDesktopSlot { pub enabled: bool, pub slot_command: String, pub bind_address: String, pub port: u16, pub extra_args: Vec<String> }` (defaults: `enabled = false`, `slot_command = "wayvnc"`, `bind_address = "127.0.0.1"`, `port = 5900`, `extra_args = []`)
       - `pub struct SshSftpConfig { pub enabled: bool, pub port: u16, pub sftp_enabled: bool }` (defaults: `enabled = false`, `port = 22`, `sftp_enabled = true`)
       - `pub struct FtpSlotConfig { pub enabled: bool, pub service_unit: String, pub port: u16, pub require_tls: bool }` (defaults: `enabled = false`, `service_unit = "vsftpd.service"`, `port = 21`, `require_tls = true`)
       - `pub struct SmbShare { pub name: String, pub path: String, pub read_only: bool, pub browseable: bool, pub guest_ok: bool, pub valid_users: Vec<String>, pub comment: Option<String> }` (defaults: `read_only = true`, `browseable = true`, `guest_ok = false`)
       - `pub struct SmbConfig { pub enabled: bool, pub shares: Vec<SmbShare> }`
       - `pub struct SharingConfig { pub discoverability: DiscoverabilityConfig, pub remote_desktop: RemoteDesktopSlot, pub ssh_sftp: SshSftpConfig, pub ftp: FtpSlotConfig, pub smb: SmbConfig }`
     - `pub fn validate_cidr(cidr: &str) -> Result<(), SharingError>`: validates `<ip>/<prefix>` using `std::net::IpAddr::from_str` and prefix bounds (`<= 32` for IPv4, `<= 128` for IPv6).
     - `SharingConfig::validate(&self) -> Result<(), SharingError>`:
       - Validates `lan_cidr` when `Some`.
       - Rejects `port == 0` on `remote_desktop`, `ssh_sftp`, and `ftp`; rejects empty/whitespace/control-char `slot_command` or `bind_address` (must parse as valid `IpAddr` or `"0.0.0.0"`/`"::"`); restricts `ftp.service_unit` to `{"vsftpd.service", "proftpd.service"}`.
       - For every `SmbShare`: `name` must match `^[A-Za-z0-9][A-Za-z0-9 _.-]{0,31}$`, must not equal reserved Samba sections (`global`, `homes`, `printers`, `print$`, case-insensitive), and must be unique (case-insensitive) across `smb.shares`; `path` must start with `'/'`, contain no `..` path components or control chars/newlines, and must not target sensitive system directories (`/`, `/etc`, `/proc`, `/sys`, `/dev`, `/boot`, `/root`, `/usr`, `/var/lib` or prefixes thereof when exact/under `/etc`, `/proc`, `/sys`, `/dev`, `/boot`, `/root`); every `valid_users` entry must match `^[a-z_][a-z0-9_-]{0,31}$`; when `!guest_ok`, `valid_users` must be non-empty (fail-closed permissions); optional `comment` must contain no control chars/newlines.
     - `pub fn load_sharing_config_from_str(raw: &str) -> Result<SharingConfig, SharingError>` and `pub fn load_sharing_config_file(path: &Path) -> Result<SharingConfig, SharingError>`: parse TOML and run `validate()`.
     - `pub fn render_samba_shares_conf(smb: &SmbConfig) -> Result<String, SharingError>`: validates shares and deterministically emits `/etc/samba/tycho-shares.conf` with a header comment and one `[<name>]` section per share (`path`, `read only = yes|no`, `browseable = yes|no`, `guest ok = yes|no`, `valid users = ...` when non-empty, `comment = ...` when present).
     - `pub fn render_resolved_mdns_conf(enabled: bool) -> String`: renders `[Resolve]\nMulticastDNS=yes\n` or `MulticastDNS=no\n`.
  3. Service status contract & pluggable `wayvnc` slot (`components/sharing/src/lib.rs`):
     - `pub const SHARING_CONTRACT_VERSION: u32 = 1;`
     - `pub enum SharingError` (`thiserror::Error`): `Validation(String)`, `ConfirmationRequired(String)`, `ParseError(String)`, `CommandSpawn { program: String, source: std::io::Error }`, `CommandFailed { command: String, code: Option<i32>, stderr: String }`, `Io(#[from] std::io::Error)`.
     - `pub struct CommandOutput { pub status_code: i32, pub stdout: String, pub stderr: String }` + `pub trait CommandRunner` + `pub struct SystemCommandRunner`.
     - `pub struct ServiceStatus { pub unit: String, pub active: bool, pub enabled: bool }`
     - `pub struct SharingSnapshot { pub version: u32, pub mdns_active: bool, pub wsdd: ServiceStatus, pub remote_desktop_slot: String, pub remote_desktop_active: bool, pub sshd: ServiceStatus, pub ftp: ServiceStatus, pub smbd: ServiceStatus }`
     - `pub fn build_remote_desktop_launch_argv(slot: &RemoteDesktopSlot) -> Result<Vec<String>, SharingError>`: validates `slot_command`/`bind_address`/`port`/`extra_args` (no control chars), builds `["wayvnc", "<bind_address>", "<port>", ...extra_args]` when `slot_command` ends with `"wayvnc"` (or equals `"wayvnc"`), or `[slot_command, ...extra_args]` for a custom pluggable remote-desktop slot.
     - `pub struct SharingManager<'a>` over `&'a dyn CommandRunner`:
       - `snapshot(&self, cfg: &SharingConfig) -> Result<SharingSnapshot, SharingError>`: queries `systemctl is-active` & `systemctl is-enabled` for `wsdd.service`, `sshd.service`, `cfg.ftp.service_unit`, `smbd.service`, queries `systemctl --user is-active wayvnc.service` for `remote_desktop_active`, and checks `resolvectl mdns` (parsing active mDNS `"yes"` state safely, defaulting `false` on non-zero exit).
  4. CLI (`components/sharing/src/main.rs` — `tycho-sharing-ctl`):
     - Subcommands: `status [--config <PATH>]`, `validate-config <PATH>`, `render-smb <PATH>`, `vnc launch-cmd [--config <PATH>]`, `--dry-run`, `--help`/`-h`. Emits single-line JSON (or raw Samba drop-in text for `render-smb`).

Must still work:
  - `rktb --path . audit --strict` exits `0`; zero live `systemd`, `wayvnc`, `smbd`, or `sshd` services required for unit tests.
  - Strictly reserved placeholders in all tests (`192.0.2.0/24`, `testuser`, `/srv/public`).

Drops: none

Tests:
  - `sharing_config_validates_shares_and_rejects_unsafe_paths_and_reserved_names` in `components/sharing/src/config.rs`: parses a valid TOML config with `lan_cidr = "192.0.2.0/24"`, `wayvnc`, SSH, `vsftpd.service`, and an SMB share (`/srv/public`, `valid_users = ["testuser"]`), then asserts rejection of reserved share names (`global`, `homes`), duplicate case-insensitive names, `..` traversal paths, `/etc` paths, empty `valid_users` when `guest_ok = false`, invalid CIDR, and unwhitelisted FTP service units.
  - `render_samba_shares_conf_emits_deterministic_stanzas` in `components/sharing/src/config.rs`: renders 2 shares (one read-only user-scoped, one read-write with comment) and asserts exact `[ShareName]`, `path`, `read only`, `browseable`, `guest ok`, and `valid users` output plus `render_resolved_mdns_conf(true/false)`.
  - `sharing_manager_snapshot_and_wayvnc_slot_argv` in `components/sharing/src/lib.rs`: drives `SharingManager::snapshot()` with a mock `CommandRunner` and asserts `version == 1`, `mdns_active`, service active/enabled booleans, default `wayvnc` launch argv (`["wayvnc", "127.0.0.1", "5900"]`), and custom pluggable slot argv override.

[POST_GATE]
rktb --path . audit --strict && (cd components/sharing && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct SharingConfig' components/sharing/src/config.rs && grep -qE 'pub fn render_samba_shares_conf' components/sharing/src/config.rs && grep -qE 'pub struct SharingSnapshot' components/sharing/src/lib.rs && grep -qE 'fn sharing_config_validates_shares_and_rejects_unsafe_paths_and_reserved_names' components/sharing/src/config.rs && grep -qE 'fn render_samba_shares_conf_emits_deterministic_stanzas' components/sharing/src/config.rs && grep -qE 'fn sharing_manager_snapshot_and_wayvnc_slot_argv' components/sharing/src/lib.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4E: Add User-Confirmed `ufw` Firewall Planner, Privileged Rust Polkit Helper, Policy XML, Sample Config & README to `sharing` (`D8`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 4E: Add the user-confirmed `ufw` firewall planner (`ConfirmationRequired` gate), hardened Rust Polkit helper (`tycho-sharing-helper`), Polkit policy XML, default `config/sharing.toml`, CLI `firewall`/`service`/`apply-smb` subcommands, and README updates to `components/sharing/` (`D8`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/sharing/Cargo.toml
  - components/sharing/Cargo.lock
  - components/sharing/src/firewall.rs (NEW)
  - components/sharing/src/bin/tycho-sharing-helper.rs (NEW)
  - components/sharing/src/lib.rs
  - components/sharing/src/main.rs
  - components/sharing/polkit/org.tycho.sharing.policy (NEW)
  - components/sharing/config/sharing.toml (NEW)
  - components/sharing/README.md
READ_ONLY_REFS:
  - components/sharing/src/config.rs:1-140 (SharingConfig, SmbConfig, render_samba_shares_conf, validate_cidr)
  - components/sharing/src/lib.rs:1-120 (SharingError, CommandRunner, SharingManager)
  - components/portals-polkit/README.md:24-43 (Polkit conventions)
  - docs/DE_ARCHITECTURE.md:30,75,129 (D8 sharing + user-confirmed ufw + Polkit requirements)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` workspace and NEVER add path dependencies to other components. Resolve `Cargo.lock` strictly offline (`CARGO_NET_OFFLINE=true`). Do not modify `.rocket/*`, `.tracker/*`, `components/sharing/nebulous.component.toml`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/sharing/Cargo.toml && grep -qE 'pub fn render_samba_shares_conf' components/sharing/src/config.rs

[MUTATION_SPEC]
Goal: Complete `components/sharing` with a deterministic, confirmation-gated `ufw` firewall planner and hardened Rust Polkit helper (`tycho-sharing-helper`) so sharing services, declarative Samba shares, mDNS, and firewall rules can be applied safely by `tycho-control` or CLI while strictly preventing unconfirmed firewall mutations.

Contract & Behavior:
  1. `components/sharing/Cargo.toml`:
     - Add second binary target `[[bin]] name = "tycho-sharing-helper" path = "src/bin/tycho-sharing-helper.rs"`.
     - Resolve strictly offline (`CARGO_NET_OFFLINE=true`).
  2. Firewall planner & privileged config writers (`components/sharing/src/firewall.rs`):
     - `pub const MAX_SHARING_CONFIG_BYTES: usize = 64 * 1024;`
     - `pub enum FirewallProto { Tcp, Udp }` (serde lowercase `"tcp"` / `"udp"`).
     - `pub enum FirewallAction { Allow, DeleteAllow }` (serde `kebab-case`: `"allow"` / `"delete-allow"`).
     - `pub struct UfwRuleSpec { pub service: String, pub port: u16, pub proto: FirewallProto, pub from_cidr: Option<String>, pub action: FirewallAction }` with `pub fn to_ufw_args(&self) -> Result<Vec<String>, SharingError>`: validates `port > 0` and optional `from_cidr` via `validate_cidr`, emitting deterministic argument arrays (`["allow", "proto", "<proto>", "from", "<cidr>", "to", "any", "port", "<port>"]` when scoped to CIDR, or `["allow", "<port>/<proto>"]` when unscoped, prefixed with `["--force", "delete"]` for `DeleteAllow`) — zero shell interpolation.
     - `pub struct FirewallPlan { pub rules: Vec<UfwRuleSpec>, pub requires_confirmation: bool, pub summary_lines: Vec<String> }`
     - `pub fn build_firewall_plan(cfg: &SharingConfig) -> Result<FirewallPlan, SharingError>`: validates `cfg` and derives rules strictly from enabled services:
       - `discoverability.mdns_enabled`: `5353/udp` (`service = "mdns"`)
       - `discoverability.wsdd_enabled`: `3702/udp` and `5357/tcp` (`service = "wsdd"`)
       - `remote_desktop.enabled`: `remote_desktop.port/tcp` (`service = "remote-desktop"`) **only** when `remote_desktop.bind_address` is non-loopback (`!ip.is_loopback()`)
       - `ssh_sftp.enabled`: `ssh_sftp.port/tcp` (`service = "ssh"`)
       - `ftp.enabled`: `ftp.port/tcp` (`service = "ftp"`)
       - `smb.enabled`: `445/tcp` and `139/tcp` (`service = "smb"`)
       Applies `cfg.discoverability.lan_cidr.clone()` to each rule, populates human-readable `summary_lines`, and sets `requires_confirmation = !rules.is_empty()`.
     - `pub fn apply_firewall_plan(runner: &dyn CommandRunner, plan: &FirewallPlan, confirmed: bool) -> Result<Vec<Vec<String>>, SharingError>`:
       - **Hard D8 confirmation gate:** If `!plan.rules.is_empty() && !confirmed`, MUST return `Err(SharingError::ConfirmationRequired(...))` immediately WITHOUT calling `runner`.
       - When `confirmed == true`, runs `ufw <args>` for each rule via `runner` and returns the executed argument vectors.
     - Testable privileged config writers & service control:
       - `pub fn install_samba_shares_conf_in_dir(dir: &Path, smb: &SmbConfig) -> Result<PathBuf, SharingError>`: renders via `render_samba_shares_conf`, creates `dir` if needed, refuses symlink target at `<dir>/tycho-shares.conf`, and atomically writes (`0o644`) via temp file + rename.
       - `pub fn install_resolved_mdns_conf_in_dir(dir: &Path, enabled: bool) -> Result<PathBuf, SharingError>`: renders via `render_resolved_mdns_conf`, refuses symlink target at `<dir>/60-tycho-mdns.conf`, and atomically writes (`0o644`) via temp file + rename.
       - `pub fn control_sharing_service(runner: &dyn CommandRunner, unit: &str, enable: bool) -> Result<(), SharingError>`: strictly whitelists `{"systemd-resolved.service", "wsdd.service", "sshd.service", "smbd.service", "vsftpd.service", "proftpd.service"}` (rejecting all other units with `SharingError::Validation`), then runs `systemctl enable --now <unit>` or `systemctl disable --now <unit>`.
  3. Privileged Rust Polkit helper (`components/sharing/src/bin/tycho-sharing-helper.rs`):
     - Hardcodes canonical system directories `/etc/samba` and `/etc/systemd/resolved.conf.d` — NEVER accepts target directory overrides via CLI flags or environment variables.
     - Supports exact subcommands:
       - `install-smb-conf` (reads TOML `SharingConfig` from stdin capped at `MAX_SHARING_CONFIG_BYTES + 1`, validates, writes `/etc/samba/tycho-shares.conf`)
       - `set-mdns <on|off>` (writes `/etc/systemd/resolved.conf.d/60-tycho-mdns.conf` and restarts `systemd-resolved.service`)
       - `service <UNIT> <enable|disable>` (calls `control_sharing_service`)
       - `apply-firewall --confirm-firewall` (requires literal `--confirm-firewall` flag — refuses with non-zero exit if missing — reads TOML `SharingConfig` from stdin capped at `MAX_SHARING_CONFIG_BYTES + 1`, builds `FirewallPlan`, and runs `apply_firewall_plan(..., true)`).
  4. Library exports & CLI wiring (`components/sharing/src/lib.rs`, `components/sharing/src/main.rs`):
     - Export `pub mod firewall;` and core firewall types from `lib.rs`.
     - Extend `tycho-sharing-ctl` with:
       - `firewall plan --config <PATH>`: prints JSON `FirewallPlan` (never mutates `ufw`).
       - `firewall apply --config <PATH> [--confirm]`: refuses with exit code `2` and a clear confirmation message unless `--confirm` is passed; honors `--dry-run` (prints planned JSON without spawning `pkexec`); otherwise invokes `pkexec /usr/libexec/tycho-sharing-helper apply-firewall --confirm-firewall` passing validated config on stdin.
       - `apply-smb --config <PATH>` and `service <UNIT> <enable|disable>` (validating locally, honoring `--dry-run`, and delegating via `pkexec /usr/libexec/tycho-sharing-helper`).
  5. Polkit policy XML, default config & README (`components/sharing/polkit/org.tycho.sharing.policy`, `components/sharing/config/sharing.toml`, `components/sharing/README.md`):
     - `polkit/org.tycho.sharing.policy`: valid PolicyKit 1.0 XML defining `org.tycho.sharing.manage` (`allow_any=no`, `allow_inactive=no`, `allow_active=auth_admin_keep`, `org.freedesktop.policykit.exec.path=/usr/libexec/tycho-sharing-helper`).
     - `config/sharing.toml`: safe-off declarative template (all services disabled by default, `bind_address = "127.0.0.1"`, commented `lan_cidr = "192.0.2.0/24"` and commented `[[smb.shares]]` example using `/srv/public` and `valid_users = ["testuser"]`, zero real IPs/usernames) that passes `tycho-sharing-ctl validate-config config/sharing.toml`.
     - Update `components/sharing/README.md` documenting binaries (`tycho-sharing-ctl`, `tycho-sharing-helper`), `sharing.toml` schema, pluggable `wayvnc`/FTP slots, user-confirmed `ufw` + Polkit flow, install paths, and verification commands.

Must still work:
  - All `STEP 4D` config parsing, Samba rendering, `wayvnc` argv, and snapshot tests remain green.
  - `tycho-sharing-ctl validate-config config/sharing.toml` exits `0` offline.
  - Zero real IPs, hostnames, usernames, or internal paths in any config, test, or doc.

Drops: none

Tests:
  - `firewall_plan_derives_only_enabled_services_and_skips_loopback_vnc` in `components/sharing/src/firewall.rs`: builds plans for (a) all-disabled config -> `0` rules & `requires_confirmation == false`, (b) `wayvnc` bound to `127.0.0.1` -> no VNC firewall rule emitted, and (c) mDNS + wsdd + non-loopback `wayvnc` (`0.0.0.0`) + SSH + SMB with `lan_cidr = "192.0.2.0/24"` -> exact expected ports/protos/CIDR args.
  - `apply_firewall_plan_refuses_without_explicit_confirmation` in `components/sharing/src/firewall.rs`: asserts `apply_firewall_plan(&runner, &plan, false)` returns `Err(SharingError::ConfirmationRequired(_))` with zero `CommandRunner` invocations, and `apply_firewall_plan(&runner, &plan, true)` invokes `ufw` with the exact validated rule argument vectors.
  - `sharing_helper_writers_reject_symlinks_and_unwhitelisted_units` in `components/sharing/src/firewall.rs`: asserts `install_samba_shares_conf_in_dir` and `install_resolved_mdns_conf_in_dir` write atomically to a temp directory, refuse symlink targets without touching destinations, and `control_sharing_service` accepts `smbd.service`/`wsdd.service` while rejecting `arbitrary.service`.

[POST_GATE]
rktb --path . audit --strict && (cd components/sharing && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo run --quiet --bin tycho-sharing-ctl -- validate-config config/sharing.toml >/dev/null) && test -f components/sharing/polkit/org.tycho.sharing.policy && grep -qF '/usr/libexec/tycho-sharing-helper' components/sharing/polkit/org.tycho.sharing.policy && grep -qE 'pub fn build_firewall_plan' components/sharing/src/firewall.rs && grep -qE 'pub fn apply_firewall_plan' components/sharing/src/firewall.rs && grep -qE 'fn firewall_plan_derives_only_enabled_services_and_skips_loopback_vnc' components/sharing/src/firewall.rs && grep -qE 'fn apply_firewall_plan_refuses_without_explicit_confirmation' components/sharing/src/firewall.rs && grep -qE 'fn sharing_helper_writers_reject_symlinks_and_unwhitelisted_units' components/sharing/src/firewall.rs && grep -qF 'tycho-sharing-helper' components/sharing/README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 4F: Harden `network` OpenVPN Validator & Add WireGuard IPv6 Endpoint Support (`BUG-0085`, `BUG-0089`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0085`, `BUG-0089`

```text
[STEP_ID]
STEP 4F: Harden `validate_openvpn_conf` against `config` include, quoted/escaped directive names, privileged file-write/management/chroot/env directives, and unknown inline tags while validating `<connection>` blocks (`BUG-0085`), and accept bracketed IPv6 endpoints in `render_wireguard_manual_config` (`BUG-0089`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/network/src/vpn.rs
  - components/network/src/lib.rs
  - components/network/README.md
READ_ONLY_REFS:
  - components/network/src/vpn.rs:136-232 (WireGuardManualConfig, validate_wireguard_field, render_wireguard_manual_config)
  - components/network/src/vpn.rs:453-539 (BLOCKED_OPENVPN_DIRECTIVES, validate_openvpn_conf)
  - components/network/src/vpn.rs:790-839 (wireguard_and_openvpn_manual_and_upload_validation_blocks_hooks)
  - components/network/src/lib.rs:15-21 (vpn re-exports)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `backend.rs`, `main.rs`, `tycho-network-helper.rs`, `polkit/*`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/network/Cargo.toml && grep -qE 'pub fn validate_openvpn_conf' components/network/src/vpn.rs

[MUTATION_SPEC]
Goal: Close the root command-execution and arbitrary file-write bypasses in `validate_openvpn_conf` (`BUG-0085`), accept legitimate `<connection>...</connection>` `.ovpn` profiles, and allow bracketed IPv6 WireGuard endpoints (`[addr]:port`) during manual WireGuard entry (`BUG-0089`).

Contract & Behavior:
  1. OpenVPN validator hardening (`components/network/src/vpn.rs`, `BUG-0085`):
     - Expand `BLOCKED_OPENVPN_DIRECTIVES` to block all 12 existing directives (`script-security`, `up`, `down`, `route-up`, `route-pre-down`, `ipchange`, `client-connect`, `client-disconnect`, `learn-address`, `tls-verify`, `auth-user-pass-verify`, `plugin`) **plus** `config`, `tls-crypt-v2-verify`, `management`, `log`, `log-append`, `writepid`, `status`, `setenv`, `setenv-safe`, `cd`, `chroot`, and `tmp-dir`. Also reject any directive normalized to start with `"management-"`.
     - Directive token normalization & obfuscation defense (on every non-empty, non-comment directive line outside opaque inline blocks, including inside `<connection>`):
       - Inspect the first whitespace-delimited token: strip an optional leading `"--"`, and reject with `NetworkError::Validation` if the remaining directive token is empty or contains any character outside ASCII `[A-Za-z0-9_-]` (this rejects double-quoted `"script-security"`, single-quoted `'plugin'`, backslash-escaped `u\p`, `--"up"`, etc.).
       - Lowercase the directive token and reject if matched by `BLOCKED_OPENVPN_DIRECTIVES` or prefixed with `"management-"`.
     - Inline block handling:
       - Restrict opaque inline data blocks (whose inner lines are PEM/key/credential payloads rather than OpenVPN directives) strictly to the allowlist: `ca`, `cert`, `key`, `extra-certs`, `tls-auth`, `tls-crypt`, `tls-crypt-v2`, `crl-verify`, `dh`, `pkcs12`, `secret`, `http-proxy-user-pass` (case-insensitive). Reject any unclosed opaque block and reject any stray closing tag `</...>` outside an open block.
       - Handle `<connection>` ... `</connection>` (case-insensitive) as a **structured directive block**: validate every non-empty, non-comment line inside `<connection>` through the exact same directive-token and blocklist checks as top-level lines; recognize `remote <host> ...` (where the next token exists and does not start with `#` or `;`) inside `<connection>` as satisfying `has_remote = true`; reject nested `<...>` opening tags inside `<connection>`, reject stray `</connection>` when not inside `<connection>`, and reject unclosed `<connection>` at EOF.
       - Reject any unknown inline opening tag `<...>` (not `"connection"` and not in the opaque allowlist) with `NetworkError::Validation`.
  2. WireGuard IPv6 endpoint validation (`components/network/src/vpn.rs`, `components/network/src/lib.rs`, `BUG-0089`):
     - Add `pub fn validate_wireguard_endpoint(value: &str) -> Result<&str, NetworkError>` and re-export it from `components/network/src/lib.rs`.
     - Rules for `validate_wireguard_endpoint`:
       - Reject any control character (`\r`, `\n`, `\0`, or `char::is_control()`), empty trimmed input, or internal whitespace.
       - If the trimmed value parses as `std::net::SocketAddr` (covering IPv4 `203.0.113.10:51820` and bracketed IPv6 `[2001:db8::1]:51820`), require `port > 0` and return `Ok(trimmed)`.
       - Otherwise, reject any value containing `'['` or `']'`, split on the last `':'` via `rsplit_once(':')`, and require: non-empty `host` containing no `':'`, consisting strictly of ASCII `[A-Za-z0-9.-]`, not starting or ending with `'.'` or `'-'`, and containing no `".."`, plus `port` parsing as `u16` with `port > 0`.
     - Call `validate_wireguard_endpoint(&cfg.endpoint)?` in `render_wireguard_manual_config` while keeping `validate_wireguard_field` (rejecting `[` and `]`) for all other WireGuard fields (`address`, `private_key`, `peer_public_key`, `allowed_ips`, `dns`, `preshared_key`).
  3. Documentation (`components/network/README.md`):
     - Update the WireGuard & OpenVPN Security Policy section to document the expanded OpenVPN blocklist (`config`, file-write, management, env, chroot), rejection of quoted/escaped directive tokens and unknown inline tags, `<connection>` validation, and bracketed IPv6 WireGuard endpoint support.

Must still work:
  - All existing WireGuard and OpenVPN validation, rendering, `0o600` install, and systemd unit tests in `components/network/src/vpn.rs` remain green.
  - `render_openvpn_manual_config` output (`<ca>`, `<cert>`, `<key>`, `<tls-auth>`) continues to pass `validate_openvpn_conf`.
  - All non-endpoint WireGuard manual fields continue to reject `[` and `]` (preventing INI section injection).

Drops: none

Tests:
  - `openvpn_validator_blocks_config_quoted_directives_file_writes_and_accepts_connection_blocks` in `components/network/src/vpn.rs`: asserts `validate_openvpn_conf` rejects (a) `config /tmp/evil.ovpn`, (b) `"script-security" 2`, `'up' /tmp/pwn.sh`, `u\p /tmp/pwn.sh`, `--"plugin" /tmp/evil.so`, (c) `tls-crypt-v2-verify`, `management`, `management-up-down`, `log`, `log-append`, `writepid`, `status`, `setenv`, `setenv-safe`, `cd`, `chroot`, `tmp-dir`, (d) unknown inline tag `<evil>...</evil>` and blocked directive placed inside `<connection>...</connection>`, and (e) accepts a valid `.ovpn` profile whose only `remote` directive is inside `<connection>...</connection>` alongside `<ca>...</ca>`.
  - `wireguard_manual_config_accepts_ipv6_endpoints_and_rejects_malformed_brackets` in `components/network/src/vpn.rs`: asserts `render_wireguard_manual_config` accepts `[2001:db8::1]:51820`, `203.0.113.10:51820`, and `vpn.example.com:51820`, and rejects `[2001:db8::1]:0`, `[2001:db8::1]`, `[not-an-ip]:51820`, `2001:db8::1:51820`, `[Peer]\nPostUp = id`, and `[` inside `address` / `private_key`.

[POST_GATE]
rktb --path . audit --strict && (cd components/network && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn validate_wireguard_endpoint' components/network/src/vpn.rs && grep -qE 'validate_wireguard_endpoint' components/network/src/lib.rs && grep -qE 'fn openvpn_validator_blocks_config_quoted_directives_file_writes_and_accepts_connection_blocks' components/network/src/vpn.rs && grep -qE 'fn wireguard_manual_config_accepts_ipv6_endpoints_and_rejects_malformed_brackets' components/network/src/vpn.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4G: Fix Unprivileged `tycho-network-ctl vpn list` Against `0o700` VPN Directories via Read-Only Polkit Helper Fallback (`BUG-0086`)

* **Recommended Command:** `/boost`
* **Advances:** `BUG-0086`

```text
[STEP_ID]
STEP 4G: Add a read-only `list` subcommand to `tycho-network-helper` (emitting validated profile stems JSON only from hardcoded VPN directories) and wire `tycho-network-ctl vpn list` to fall back to `pkexec /usr/libexec/tycho-network-helper list` on `PermissionDenied` (`BUG-0086`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/network/src/vpn.rs
  - components/network/src/lib.rs
  - components/network/src/bin/tycho-network-helper.rs
  - components/network/src/main.rs
  - components/network/README.md
READ_ONLY_REFS:
  - components/network/src/vpn.rs:678-708 (list_vpn_profiles_in_dir)
  - components/network/src/bin/tycho-network-helper.rs:12-160 (HelperCommand, parse_helper_args, execute_command)
  - components/network/src/main.rs:435-454 (run_polkit_helper)
  - components/network/src/main.rs:601-608 (dry_run VpnList)
  - components/network/src/main.rs:850-866 (CliAction::VpnList execution)
  - components/network/polkit/org.tycho.network.policy:1-19 (org.tycho.network.manage action)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER weaken `0o700` directory permissions or `0o600` config file permissions. NEVER leak VPN file contents in `list` output. Do NOT modify `Cargo.toml`, `Cargo.lock`, `backend.rs`, `polkit/*`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn validate_wireguard_endpoint' components/network/src/vpn.rs

[MUTATION_SPEC]
Goal: Allow unprivileged desktop users (`tycho-control` and CLI) to run `tycho-network-ctl vpn list` on Debian hosts where `/etc/wireguard` and `/etc/openvpn/client` are `0o700 root:root`, without weakening directory permissions or exposing secret config contents.

Contract & Behavior:
  1. Shared profile list type & helper (`components/network/src/vpn.rs`, `components/network/src/lib.rs`):
     - Define `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct VpnProfileList { pub wireguard: Vec<String>, pub openvpn: Vec<String> }`.
     - Add `pub fn list_vpn_profiles_from_dirs(wg_dir: &Path, ovpn_dir: &Path) -> Result<VpnProfileList, NetworkError>` calling `list_vpn_profiles_in_dir` for both directories.
     - Re-export `VpnProfileList` and `list_vpn_profiles_from_dirs` from `components/network/src/lib.rs`.
  2. Read-only `list` subcommand in privileged helper (`components/network/src/bin/tycho-network-helper.rs`):
     - Add `HelperCommand::List` parsed from exact single argument `["list"]` (rejecting any extra flags or directory overrides).
     - Execute `HelperCommand::List` by reading strictly from hardcoded `WIREGUARD_DIR` (`/etc/wireguard`) and `OPENVPN_CLIENT_DIR` (`/etc/openvpn/client`) via `list_vpn_profiles_from_dirs`, serializing `VpnProfileList` as a single-line JSON object to stdout (`{"wireguard":[...],"openvpn":[...]}`), and NEVER opening or reading any `.conf` file contents.
     - Extract a testable helper function (e.g., `format_vpn_list_json(wg_dir: &Path, ovpn_dir: &Path) -> Result<String, NetworkError>`) so unit tests verify the serialized JSON output contains strictly sorted validated profile stems and zero secret file contents.
  3. Unprivileged `vpn list` fallback (`components/network/src/main.rs`):
     - Add `run_polkit_helper_stdout(runner: &dyn CommandRunner, helper_args: &[&str], stdin: Option<&[u8]>) -> Result<String, NetworkError>` (reused by `run_polkit_helper`) returning captured stdout on status `0` or `NetworkError::CommandFailed` otherwise.
     - Extract testable `resolve_vpn_list` / `resolve_vpn_list_with` used by `CliAction::VpnList`:
       - First attempt direct unprivileged listing of `wg_dir` and `ovpn_dir` via `list_vpn_profiles_in_dir`.
       - If both succeed (including `NotFound` -> empty `Vec`), return immediately with **zero** `pkexec` invocations.
       - If **either** returns `Err(NetworkError::Io(err))` with `err.kind() == io::ErrorKind::PermissionDenied`, invoke `run_polkit_helper_stdout(runner, &["list"], None)?`, parse JSON into `VpnProfileList` (`NetworkError::ParseError` on malformed JSON), validate every returned profile stem via `validate_vpn_profile_name`, sort both vectors, and return the validated `VpnProfileList`.
       - Propagate any non-`PermissionDenied` error directly without masking it.
     - Update `build_dry_run_payload` for `CliAction::VpnList` to include `PlannedCommand { program: "pkexec", args: [POLKIT_HELPER_PATH, "list"], stdin_redacted: None }` so `--dry-run` reflects the privileged fallback path.
     - Keep `tycho-network-ctl vpn list` stdout JSON schema identical: `VpnListPayload { version: NETWORK_CONTRACT_VERSION, wireguard, openvpn }`.
  4. Documentation (`components/network/README.md`):
     - Document `list` on `tycho-network-helper` and note that `tycho-network-ctl vpn list` reads directly when permitted and falls back to `pkexec /usr/libexec/tycho-network-helper list` on `0o700` directories (returning profile names only, never file contents).

Must still work:
  - `install_vpn_profile_in_dir` continues creating missing directories with `0o700` and installing files atomically with `0o600`.
  - All existing `tycho-network-helper` argument parser tests and `tycho-network-ctl` CLI tests remain green.
  - Readable or nonexistent VPN directories still list with zero `pkexec` calls.

Drops: none

Tests:
  - `helper_list_subcommand_parses_and_emits_stems_only_without_file_contents` in `components/network/src/bin/tycho-network-helper.rs`: asserts `parse_helper_args(["list"])` returns `HelperCommand::List`, `parse_helper_args(["list", "/tmp"])` fails, and `format_vpn_list_json` against temp dirs containing `.conf` files with sentinel secret text emits sorted profile names in JSON while strictly omitting file contents.
  - `vpn_list_falls_back_to_polkit_helper_on_permission_denied` in `components/network/src/main.rs`: verifies (a) readable temp dirs return profiles with zero `CommandRunner` calls, (b) `PermissionDenied` (exercised both via a real `0o000` temp dir when non-root with `0o700` restored before cleanup, and via injected `ErrorKind::PermissionDenied` for root-container determinism) invokes `pkexec /usr/libexec/tycho-network-helper list` and parses/validates returned stems, (c) malformed helper JSON or invalid profile stem (`../evil`) from helper stdout returns `Err`, and (d) `vpn list --dry-run` includes the planned `pkexec` helper command.

[POST_GATE]
rktb --path . audit --strict && (cd components/network && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct VpnProfileList' components/network/src/vpn.rs && grep -qE 'HelperCommand::List' components/network/src/bin/tycho-network-helper.rs && grep -qE 'fn helper_list_subcommand_parses_and_emits_stems_only_without_file_contents' components/network/src/bin/tycho-network-helper.rs && grep -qE 'fn vpn_list_falls_back_to_polkit_helper_on_permission_denied' components/network/src/main.rs && grep -qF 'list' components/network/README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4H: Make `SystemdIwdBackend::snapshot()` Degrade Gracefully on Unavailable Wi-Fi/Bluetooth & Scan All `wlan` Links (`BUG-0090`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0090`

```text
[STEP_ID]
STEP 4H: Update `SystemdIwdBackend::snapshot()` to probe across all `wlan` links (preferring connected / `routable` / `carrier` links) and degrade non-fatal `iwctl`/`bluetoothctl` spawn or service-inactive failures to `active_ssid: None` and offline `BluetoothStatus` (`BUG-0090`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/network/src/backend.rs
READ_ONLY_REFS:
  - components/network/src/backend.rs:275-289 (get_wifi_networks)
  - components/network/src/backend.rs:365-446 (bluetooth_status, snapshot)
  - components/network/src/backend.rs:567-723 (existing snapshot & bluetooth unit tests)
  - components/network/src/lib.rs:27-51 (NetworkError variants)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `lib.rs`, `vpn.rs`, `main.rs`, `tycho-network-helper.rs`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/network/Cargo.toml && grep -qE 'pub struct SystemdIwdBackend' components/network/src/backend.rs

[MUTATION_SPEC]
Goal: Ensure continuous `tycho-network-ctl status` polling from Phase 4B `bar` and `tycho-control` never fails hard when `iwd` is stopped/rfkill-blocked/unmanaged or when `bluetoothctl`/`bluetoothd` is absent/inactive, and accurately reports `wifi_interface` + `active_ssid` on multi-adapter Wi-Fi hosts.

Contract & Behavior:
  1. Multi-`wlan` link selection & graceful Wi-Fi degradation in `SystemdIwdBackend::snapshot()` (`components/network/src/backend.rs`):
     - Continue calling `self.list_links()?` (errors from `networkctl` still propagate).
     - Collect all links with `link.link_type == "wlan"` ordered with `operational_state` in `{"routable", "carrier"}` first (preserving `links` order within each tier), followed by remaining `wlan` links.
     - Iterate candidates in order and call `self.get_wifi_networks(&link.name)`:
       - If `Ok(networks)` contains a network with `connected == true`, select `wifi_interface = Some(link.name.clone())` and `active_ssid = Some(net.ssid)` and stop probing further `wlan` links.
       - If `Err(NetworkError::CommandSpawn { .. } | NetworkError::CommandFailed { .. })` (e.g., `iwctl` absent, `iwd.service` stopped, rfkill blocked, unmanaged interface), treat that interface as having no active SSID and continue probing any remaining `wlan` links.
       - Propagate any other `NetworkError` variant.
     - If no `wlan` link reported a connected network, set `wifi_interface = candidates.first().map(|link| link.name.clone())` and `active_ssid = None`.
  2. Graceful Bluetooth degradation in `SystemdIwdBackend::snapshot()` (`components/network/src/backend.rs`):
     - Resolve `tui_command = resolve_bluetooth_tui_command(self.bluetooth_tui_override.as_deref())?` first so invalid `TYCHO_BLUETOOTH_TUI` overrides still surface `NetworkError::Validation`.
     - Call `self.bluetooth_status()`:
       - On `Ok(status)` -> use `status`.
       - On `Err(NetworkError::CommandSpawn { .. } | NetworkError::CommandFailed { .. })` (e.g., `bluetoothctl` missing or `bluetooth.service` stopped returning non-zero without `"no default controller"`), degrade to offline `BluetoothStatus { powered: false, discoverable: false, connected_devices: Vec::new(), tui_command }`.
       - Propagate any other `NetworkError` variant (such as `NetworkError::Validation`).
  3. Direct command methods unchanged:
     - `scan_wifi`, `connect_wifi`, `disconnect_wifi`, `bluetooth_status`, and `set_bluetooth_power` preserve their existing strict error-reporting behavior when invoked directly.

Must still work:
  - Existing `parse_networkctl_and_iwctl_outputs_accurately`, `systemd_iwd_backend_snapshot_and_wifi_validation`, and `bluetooth_status_and_bluetui_slot_override` tests in `components/network/src/backend.rs` remain green with identical single-`wlan` command call sequence.
  - `list_links()` failures and invalid `bluetooth_tui_override` values still return `Err`.

Drops: none

Tests:
  - `snapshot_degrades_on_unavailable_wifi_and_bluetooth_and_scans_multiple_wlans` in `components/network/src/backend.rs`:
    1. Multi-`wlan` scenario (`wlan0` `no-carrier` where `iwctl` fails or returns disconnected; `wlan1` `routable` connected to `"Office Guest Net"`): asserts `snapshot()` returns `wifi_interface == Some("wlan1")` and `active_ssid == Some("Office Guest Net")`.
    2. Stopped `iwd` + missing `bluetoothctl` (`CommandSpawn` `ErrorKind::NotFound`): asserts `snapshot()` succeeds with `wifi_interface == Some("wlan0")`, `active_ssid == None`, and offline `BluetoothStatus { powered: false, discoverable: false, connected_devices: [], tui_command: "bluetui" }`.
    3. Inactive `bluetooth.service` (`CommandFailed` with stderr `"Failed to connect to org.bluez"` rather than `"no default controller"`): asserts `snapshot()` degrades to offline `BluetoothStatus` instead of returning `Err`, while invalid `bluetooth_tui_override` still returns `Err(NetworkError::Validation(_))`.

[POST_GATE]
rktb --path . audit --strict && (cd components/network && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'fn snapshot_degrades_on_unavailable_wifi_and_bluetooth_and_scans_multiple_wlans' components/network/src/backend.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4I: Harden `sharing` SMB Validation Against Merged-Usr Symlinks, `/run`, Backslash Continuation & Trailing-Space Names (`BUG-0091`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0091`

```text
[STEP_ID]
STEP 4I: Harden `components/sharing/src/config.rs` SMB validation to block Debian merged-usr paths (`/bin`, `/sbin`, `/lib`, `/lib64`), `/run`, Samba backslash line-continuation in `path`/`comment`, and trailing whitespace in share names (`BUG-0091`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/sharing/src/config.rs
READ_ONLY_REFS:
  - components/sharing/src/config.rs:11-16 (SENSITIVE_SYSTEM_DIRS, RESERVED_SAMBA_SECTIONS)
  - components/sharing/src/config.rs:248-387 (is_valid_share_name, validate_smb_share, validate_smb_config)
  - components/sharing/src/config.rs:470-652 (existing config & renderer unit tests)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `lib.rs`, `firewall.rs`, `main.rs`, `tycho-sharing-helper.rs`, `config/sharing.toml`, `polkit/*`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/sharing/Cargo.toml && grep -qE 'pub fn render_samba_shares_conf' components/sharing/src/config.rs

[MUTATION_SPEC]
Goal: Close Samba `tycho-shares.conf` validation gaps (`BUG-0091`) before Phase 4B `tycho-control` exposes SMB share editing UI.

Contract & Behavior:
  1. Sensitive system directories (`components/sharing/src/config.rs`):
     - Extend `SENSITIVE_SYSTEM_DIRS` to include `"/bin"`, `"/sbin"`, `"/lib"`, `"/lib64"`, and `"/run"` alongside existing `"/etc"`, `"/proc"`, `"/sys"`, `"/dev"`, `"/boot"`, `"/root"`, `"/usr"`, `"/var/lib"`, blocking exact matches and any subpath under them (e.g., `/lib/systemd`, `/run/dbus`, `/bin/sh`).
  2. Backslash line-continuation defense (`validate_smb_share`):
     - Reject any `share.path` containing `'\\'` (prevents Samba trailing `\` line continuation from merging `read only = yes` into `path = ...`).
     - Reject any `share.comment` where `comment.trim_end().ends_with('\\')` (prevents Samba trailing `\` line continuation in rendered `comment = ...` lines).
  3. Trailing-space share name & deduplication defense (`is_valid_share_name`, `validate_smb_share`, `validate_smb_config`):
     - Reject trailing whitespace in `is_valid_share_name` (`!name.ends_with(' ')`) so `"Public "` and `"global "` are rejected with `SharingError::Validation`, while preserving valid internal spaces such as `"Team Share"`.
     - Ensure `RESERVED_SAMBA_SECTIONS` checks and case-insensitive duplicate detection in `validate_smb_config` compare trimmed lowercase keys (`share.name.trim().to_ascii_lowercase()`).

Must still work:
  - Existing `sharing_config_validates_shares_and_rejects_unsafe_paths_and_reserved_names` and `render_samba_shares_conf_emits_deterministic_stanzas` tests in `components/sharing/src/config.rs` remain green.
  - Valid share names with internal spaces (e.g., `"Team Share"`), normal `/srv/public` paths, and normal prose comments remain accepted.
  - `tycho-sharing-ctl validate-config config/sharing.toml` continues to exit `0`.

Drops: none

Tests:
  - `smb_validation_rejects_merged_usr_run_backslash_and_trailing_space` in `components/sharing/src/config.rs`: asserts `SharingConfig::validate()` rejects (a) `/bin`, `/sbin`, `/lib`, `/lib/systemd`, `/lib64`, `/run`, `/run/dbus`, (b) `path = "/srv/public\\"` and `path = "/srv/public\\ "` and `comment = Some("Shared \\".to_string())`, (c) share names `"Public "` and `"global "` (and duplicate `"Public"` + `"Public "`), while accepting share name `"Team Share"` at `"/srv/team"` with comment `"Team files"`.

[POST_GATE]
rktb --path . audit --strict && (cd components/sharing && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo run --quiet --bin tycho-sharing-ctl -- validate-config config/sharing.toml >/dev/null) && grep -qE 'fn smb_validation_rejects_merged_usr_run_backslash_and_trailing_space' components/sharing/src/config.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4J: Wire `set-mdns` in `tycho-sharing-ctl` & Canonicalize Debian `ssh.service` (`BUG-0087`, `BUG-0088`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0087`, `BUG-0088`

```text
[STEP_ID]
STEP 4J: Add `set-mdns <on|off>` to `tycho-sharing-ctl` (`BUG-0087`) and canonicalize Debian `ssh.service` (accepting `sshd.service` as a compatibility alias) across `ALLOWED_SHARING_UNITS`, `SharingManager::snapshot()`, `control_sharing_service()`, CLI, and README (`BUG-0088`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/sharing/src/firewall.rs
  - components/sharing/src/lib.rs
  - components/sharing/src/main.rs
  - components/sharing/README.md
READ_ONLY_REFS:
  - components/sharing/src/firewall.rs:18-25 (ALLOWED_SHARING_UNITS)
  - components/sharing/src/firewall.rs:342-368 (validate_sharing_unit, control_sharing_service)
  - components/sharing/src/lib.rs:164-185 (SharingManager::snapshot)
  - components/sharing/src/bin/tycho-sharing-helper.rs:45-83,104-116 (set-mdns and service helper contract)
  - components/sharing/src/main.rs:15-93,110-237,305-491 (CliAction, usage_text, parse_args, run_cli)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT modify `Cargo.toml`, `Cargo.lock`, `config.rs`, `tycho-sharing-helper.rs`, `config/sharing.toml`, `polkit/*`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'fn smb_validation_rejects_merged_usr_run_backslash_and_trailing_space' components/sharing/src/config.rs

[MUTATION_SPEC]
Goal: Expose `systemd-resolved` mDNS toggling through `tycho-sharing-ctl set-mdns <on|off>` (`BUG-0087`) and fix SSH enable/disable and status reporting on Debian where `ssh.service` is the real unit and `sshd.service` is an alias (`BUG-0088`).

Contract & Behavior:
  1. Debian `ssh.service` canonicalization (`components/sharing/src/firewall.rs`, `components/sharing/src/lib.rs`, `BUG-0088`):
     - Update `ALLOWED_SHARING_UNITS` in `firewall.rs` to include `"ssh.service"` alongside `"sshd.service"` (kept as a compatibility alias): `["systemd-resolved.service", "wsdd.service", "ssh.service", "sshd.service", "smbd.service", "vsftpd.service", "proftpd.service"]`.
     - Add `pub fn canonicalize_sharing_unit(unit: &str) -> Result<&'static str, SharingError>` in `firewall.rs` and re-export it from `lib.rs`:
       - Maps `"sshd.service"` -> `Ok("ssh.service")` and maps every other entry in `ALLOWED_SHARING_UNITS` to its canonical `&'static str`.
       - Rejects any unwhitelisted unit with `SharingError::Validation`.
     - Update `control_sharing_service(runner, unit, enable)` to resolve `let canonical = canonicalize_sharing_unit(unit)?;` and execute `systemctl <enable|disable> --now <canonical>` (so both `"ssh.service"` and `"sshd.service"` operate on Debian's real `ssh.service` unit).
     - Update `SharingManager::snapshot()` in `lib.rs` to query `self.query_system_service("ssh.service")?` for `SharingSnapshot.sshd` (preserving JSON field name `sshd` with `unit == "ssh.service"`).
  2. CLI `set-mdns <on|off>` & `ssh.service` wiring (`components/sharing/src/main.rs`, `BUG-0087`, `BUG-0088`):
     - Add `CliAction::SetMdns { enabled: bool }` parsed from `set-mdns <on|off>` (accepting strictly `"on"` or `"off"` with zero extra arguments; rejecting missing, invalid, or extra arguments).
     - Update `usage_text()` to document `set-mdns <on|off>`.
     - Extract a testable dry-run payload builder or helper (e.g., `build_dry_run_payload`) or handle `CliAction::SetMdns` in `run_cli`:
       - When `--dry-run` is set: emit `DryRunPayload { version: SHARING_CONTRACT_VERSION, dry_run: true, action: "set-mdns", commands: [PlannedCommand { program: "pkexec", args: [POLKIT_HELPER_PATH, "set-mdns", "on"|"off"] }] }` without spawning `pkexec`.
       - Otherwise: invoke `run_polkit_helper(&["set-mdns", "on"|"off"], None)?` and print `ActionStatusPayload { version: SHARING_CONTRACT_VERSION, action: "set-mdns", status: "on"|"off", unit: Some("systemd-resolved.service"), rule_count: None }`.
     - In `CliAction::Status` (`--dry-run`): emit `"ssh.service"` instead of `"sshd.service"` in the planned `systemctl` commands.
     - In `CliAction::Service { unit, enable }`: canonicalize via `let canonical = canonicalize_sharing_unit(&unit)?;` and pass `canonical` to dry-run output, `run_polkit_helper(&["service", canonical, verb], None)`, and `ActionStatusPayload.unit`.
  3. Documentation (`components/sharing/README.md`):
     - Document `set-mdns <on|off>` under `tycho-sharing-ctl` and update `status` and `tycho-sharing-helper` unit whitelist docs to specify `ssh.service` (accepting `sshd.service` as an alias).

Must still work:
  - `tycho-sharing-helper` (`src/bin/tycho-sharing-helper.rs`) continues compiling and passing all tests unchanged (its `validate_sharing_unit` and `control_sharing_service` calls automatically accept and canonicalize `ssh.service` / `sshd.service`).
  - Existing `firewall plan`, `firewall apply --confirm` (and exit-code-2 refusal without `--confirm`), `validate-config config/sharing.toml`, `render-smb`, `apply-smb`, and `vnc launch-cmd` CLI behaviors remain intact.

Drops: none

Tests:
  - `ssh_service_canonicalization_maps_sshd_alias_to_debian_ssh_unit` in `components/sharing/src/firewall.rs`: asserts `canonicalize_sharing_unit("ssh.service") == Ok("ssh.service")`, `canonicalize_sharing_unit("sshd.service") == Ok("ssh.service")`, `canonicalize_sharing_unit("arbitrary.service").is_err()`, and `control_sharing_service(&runner, "sshd.service", true)` invokes `systemctl enable --now ssh.service`.
  - Update `sharing_manager_snapshot_and_wayvnc_slot_argv` in `components/sharing/src/lib.rs` to assert `SharingManager::snapshot()` queries `ssh.service` and reports `snap.sshd.unit == "ssh.service"`.
  - `cli_parses_set_mdns_and_canonicalizes_sshd_service_dry_run` in `components/sharing/src/main.rs`: asserts `parse_args` parses `set-mdns on` / `set-mdns off` (and rejects `set-mdns maybe`, `set-mdns`), verifies `set-mdns on --dry-run` plans `pkexec /usr/libexec/tycho-sharing-helper set-mdns on`, and verifies `service sshd.service enable --dry-run` canonicalizes the planned helper argv to `pkexec /usr/libexec/tycho-sharing-helper service ssh.service enable`.

[POST_GATE]
rktb --path . audit --strict && (cd components/sharing && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo run --quiet --bin tycho-sharing-ctl -- validate-config config/sharing.toml >/dev/null) && grep -qE 'pub fn canonicalize_sharing_unit' components/sharing/src/firewall.rs && grep -qE 'canonicalize_sharing_unit' components/sharing/src/lib.rs && grep -qE 'CliAction::SetMdns' components/sharing/src/main.rs && grep -qE 'fn ssh_service_canonicalization_maps_sshd_alias_to_debian_ssh_unit' components/sharing/src/firewall.rs && grep -qE 'fn cli_parses_set_mdns_and_canonicalizes_sshd_service_dry_run' components/sharing/src/main.rs && grep -qF 'set-mdns' components/sharing/README.md && grep -qF 'ssh.service' components/sharing/README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 4K: Close OpenVPN Inline-Tag Parser Differential & Missing File-Writing Directives (`BUG-0097`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0097`

```text
[STEP_ID]
STEP 4K: Harden `validate_openvpn_conf` in `components/network/src/vpn.rs` to eliminate the OpenVPN 2.6.19 `< ca >` / non-ASCII whitespace inline-tag parser differential and block `genkey`, `memstats`, and `ifconfig-pool-persist` (`BUG-0097`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/network/src/vpn.rs
READ_ONLY_REFS:
  - components/network/src/vpn.rs:521-678 (BLOCKED_OPENVPN_DIRECTIVES, ALLOWED_OPENVPN_OPAQUE_TAGS, validate_openvpn_directive_line, validate_openvpn_conf)
  - .phased/reviews/phase-4A.1.md:18-27 (verified OpenVPN 2.6.19 bypasses: Finding 1 and Finding 2)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT block legitimate `ignore-unknown-option` globally (e.g., `ignore-unknown-option block-outside-dns`). Do NOT modify `Cargo.toml`, `Cargo.lock`, `lib.rs`, `backend.rs`, `main.rs`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Close both verified root security bypasses in `validate_openvpn_conf` before `tycho-control` exposes OpenVPN `.ovpn` upload: reject spaced/mixed-case/non-ASCII-prefixed inline tags and nested tags inside opaque blocks, and block the arbitrary file-writing directives `genkey`, `memstats`, and `ifconfig-pool-persist`.

Contract & Behavior:
  1. Expanded denylist (`components/network/src/vpn.rs`):
     - Add `"genkey"`, `"memstats"`, and `"ifconfig-pool-persist"` to `BLOCKED_OPENVPN_DIRECTIVES`.
  2. Strict ASCII whitespace & exact inline-tag parsing (`validate_openvpn_conf` & `validate_openvpn_directive_line`):
     - Replace Unicode `.trim()` in `validate_openvpn_conf` with ASCII horizontal/CR trimming only (`raw_line.trim_matches(|c| matches!(c, ' ' | '\t' | '\r'))`), so leading non-ASCII whitespace such as `\u{00A0}<ca>` is never treated as an inline tag or comment.
     - In `validate_openvpn_directive_line`, split directive tokens on ASCII `' ' | '\t'` (ignoring empty pieces) rather than Unicode `split_whitespace()`, so any token prefixed with non-ASCII whitespace (e.g., `\u{00A0}remote` or `\u{00A0}<ca>`) fails the ASCII `[A-Za-z0-9_-]` directive validation check.
     - Require exact lowercase ASCII tag tokens with zero interior whitespace for inline tags (do NOT `.trim()` or `.to_ascii_lowercase()` inside `<...>`):
       - Opening `<connection>` must match `line == "<connection>"`, and closing `</connection>` must match `line == "</connection>"`.
       - Opening opaque tags must match `line.starts_with('<') && line.ends_with('>') && line.len() > 2` where `&line[1..line.len() - 1]` is an exact member of `ALLOWED_OPENVPN_OPAQUE_TAGS` (all lowercase, zero whitespace). Any other `<...>` line (such as `< ca >`, `<ca >`, `<CA>`, `</ ca >`, `<evil>`) is rejected with `NetworkError::Validation`.
       - While `in_opaque_tag` is `Some(tag)`: only the exact line `format!("</{tag}>")` (after ASCII `' ' | '\t' | '\r'` trimming) closes the opaque block; any other line inside the opaque block starting with `'<'` (such as a nested `<cert>`, `<ca>`, or mismatched `</key>`) MUST return `Err(NetworkError::Validation(_))`.

Must still work:
  - All existing tests in `components/network` (`cargo test --workspace`) remain green without weakening assertions.
  - Legitimate `.ovpn` profiles containing lowercase `<ca>...</ca>`, `<cert>...</cert>`, `<key>...</key>`, `<tls-crypt>...</tls-crypt>`, `<connection>...</connection>`, and `ignore-unknown-option block-outside-dns` still pass `validate_openvpn_conf`.
  - `render_openvpn_manual_config` output continues to pass `validate_openvpn_conf`.

Drops: none

Tests:
  - `openvpn_validator_rejects_spaced_unicode_tags_nested_opaque_tags_and_file_write_directives` in `components/network/src/vpn.rs`: asserts `validate_openvpn_conf` returns `Err(NetworkError::Validation(_))` for:
    (a) `ignore-unknown-option <` + `< ca >` + `script-security 2` + `up /bin/id` + `<ca>\nCERT\n</ca>` + `remote 192.0.2.1 1194`,
    (b) `\u{00A0}<ca>\nscript-security 2\n</ca>\nremote 192.0.2.1 1194`,
    (c) uppercase `<CA>\nCERT\n</CA>\nremote 192.0.2.1 1194` and mismatched `</CA>`,
    (d) `<ca>\n<cert>\n</ca>\nremote 192.0.2.1 1194` (nested `<` inside opaque block),
    (e) `remote 192.0.2.1 1194` combined with each of `genkey secret /tmp/out`, `--genkey secret /tmp/out`, `memstats /tmp/out`, and `ifconfig-pool-persist /tmp/out`;
    and asserts a valid `.ovpn` with `ignore-unknown-option block-outside-dns`, `<connection>\nremote 192.0.2.1 1194\n</connection>`, and exact `<ca>\n-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n</ca>` returns `Ok(())`.

[POST_GATE]
rktb --path . audit --strict && (cd components/network && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE '"genkey"' components/network/src/vpn.rs && grep -qE '"memstats"' components/network/src/vpn.rs && grep -qE '"ifconfig-pool-persist"' components/network/src/vpn.rs && grep -qE 'fn openvpn_validator_rejects_spaced_unicode_tags_nested_opaque_tags_and_file_write_directives' components/network/src/vpn.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4L: Implement `components/tycho-control` Core: Declarative Slot Registry & `user.d/`-Preserving Config Compiler

* **Recommended Command:** `/goal`
* **Advances:** `FEAT-0025`, `FEAT-0026`, `TASK-0025`

```text
[STEP_ID]
STEP 4L: Create the standalone `components/tycho-control` Rust crate with the declarative `SlotRegistry` (canonical shell, session, app, and `tui-suite` defaults) and atomic `user.d/`-preserving config compiler (`slots.toml`, `outputs.toml`, `input.conf`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-control/Cargo.toml (NEW)
  - components/tycho-control/Cargo.lock (NEW)
  - components/tycho-control/src/lib.rs (NEW)
  - components/tycho-control/src/slots.rs (NEW)
  - components/tycho-control/src/compiler.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:21-35,74-85,134-146 (D6-D11, tycho-control isolation and user.d/ preservation)
  - components/display-wallpaper/config/outputs.toml:1-30 (exact [[outputs]] TOML schema with vrr and allow_tearing)
  - components/input-config/config/input.conf:1-38 (exact TYCHO_* KEY="VALUE" schema)
  - components/tycho-control/nebulous.component.toml:1-24
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` workspace. NEVER add path dependencies to any other crate under `components/`. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Establish the standalone `tycho-control` library core providing validated declarative slot definitions and a `user.d/`-preserving atomic config compiler whose generated files match the schemas already consumed by `tycho-compositor`, `display-wallpaper`, and `input-config`.

Contract & Behavior:
  1. Standalone Cargo package (`components/tycho-control/Cargo.toml`, `Cargo.lock`):
     - Package `name = "tycho-control"`, `version = "0.1.0"`, `edition = "2021"`, `[lib] name = "tycho_control" path = "src/lib.rs"`.
     - Dependencies (all cached offline): `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`. Zero path dependencies on sibling components; zero root workspace.
  2. Crate root (`components/tycho-control/src/lib.rs`):
     - Export `pub mod slots;`, `pub mod compiler;`, `pub const CONTROL_CONTRACT_VERSION: u32 = 1;`.
     - Define `#[derive(Debug, Error)] pub enum ControlError` with variants: `Io(#[from] std::io::Error)`, `TomlDe(#[from] toml::de::Error)`, `TomlSer(#[from] toml::ser::Error)`, `Json(#[from] serde_json::Error)`, `Validation(String)`, `NotFound(String)`, `CommandSpawn { program: String, #[source] source: std::io::Error }`, `CommandFailed { command: String, code: Option<i32>, stderr: String }`, and `Ipc(String)`.
     - Re-export public types and functions from `slots` and `compiler`.
  3. Declarative slot registry (`components/tycho-control/src/slots.rs`):
     - Define `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum SlotCategory { Shell, Session, App, TuiSuite }`.
     - Define `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct SlotSpec { pub id: String, pub category: SlotCategory, pub command: String, #[serde(default)] pub args: Vec<String>, #[serde(default)] pub env: BTreeMap<String, String>, #[serde(default)] pub description: String }`.
     - Define `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct SlotRegistry { #[serde(default = "default_contract_version")] pub version: u32, #[serde(default)] pub slots: BTreeMap<String, SlotSpec> }`.
     - `SlotRegistry::default()` MUST populate all canonical Project-Tycho Phase 4 defaults:
       - `Shell`: `bar` (`tycho-bar`), `launcher` (`tycho-launcher`), `notifications` (`tycho-notifications`), `osd` (`tycho-osd`), `display_wallpaper` (`tycho-wallpaper-daemon`).
       - `Session`: `greeter` (`regreet`), `power_menu` (`tycho-power-session`, args `["--menu"]`), `lock` (`tycho-lock`).
       - `App`: `terminal` (`rio`), `browser` (`chromium`), `file_manager` (`yazi` — temporary Phase 4 placeholder for Phase 5A `tycho-files`).
       - `TuiSuite`: `system_monitor` (`btop`), `bluetooth` (`bluetui`), `mixer` (`wiremix`), `network_tui` (`tycho-network-ctl`), `git_tui` (`lazygit`), `editor` (`nvim`).
     - Validation functions:
       - `pub fn validate_slot_id(id: &str) -> Result<(), ControlError>`: 1..=64 bytes, ASCII lowercase alphanumeric/`_`/`-`, cannot start with `-`.
       - `pub fn validate_slot_spec(spec: &SlotSpec) -> Result<(), ControlError>`: valid `id`, trimmed `command` non-empty, no NUL or ASCII control chars (`\n`, `\r`, `\0`) in `command`, `args`, or `env` keys/values; `env` keys non-empty ASCII `[A-Za-z_][A-Za-z0-9_]*`.
     - Methods on `SlotRegistry`: `load_from_str(&str) -> Result<Self, ControlError>` (validates all entries and key == `spec.id`), `to_toml_string(&self) -> Result<String, ControlError>`, `get(&self, id: &str) -> Option<&SlotSpec>`, `set(&mut self, spec: SlotSpec) -> Result<(), ControlError>`, and `merge_overlay(&mut self, overlay: &SlotRegistry) -> Result<(), ControlError>` (validates and replaces/inserts only slots present in `overlay`, preserving all other slots).
  4. `user.d/`-preserving atomic config compiler (`components/tycho-control/src/compiler.rs`):
     - Define `OutputEntry` (`connector: String`, `physical_px: [u32; 2]`, `refresh_mhz: u32`, `scale: f64`, `position: Option<[i32; 2]>`, `#[serde(default = "default_vrr_off")] vrr: String`, `#[serde(default)] allow_tearing: bool`) aligned with `components/display-wallpaper/config/outputs.toml` (`vrr` in `["off", "on", "fullscreen-only"]`, `physical_px` dims > 0, `refresh_mhz > 0`, `scale.is_finite() && scale > 0.0`, non-empty connector without whitespace/control chars).
     - Define `InputSettings` with `Default` matching `components/input-config/config/input.conf` (`xkb_rules = "evdev"`, `xkb_model = "pc105"`, `xkb_layout = "us"`, `xkb_variant = ""`, `xkb_options = ""`, `kb_repeat_delay_ms = 300`, `kb_repeat_rate = 30`, `pointer_accel_profile = "flat"`, `pointer_accel_speed = 0.0`, `pointer_natural_scroll = false`, `touchpad_tap_to_click = true`, `ime_enable = false`, `ime_backend = "fcitx5"`), validating `pointer_accel_profile` in `["flat", "adaptive"]`, `pointer_accel_speed.is_finite() && (-1.0..=1.0).contains(&speed)`, `kb_repeat_delay_ms > 0`, `kb_repeat_rate > 0`, `ime_backend` in `["fcitx5", "none"]`, and rejecting `"`, `` ` ``, `$`, `\`, or newlines in string values rendered into `KEY="VALUE"`.
     - Define `ControlConfig { #[serde(default = "default_contract_version")] pub version: u32, #[serde(default)] pub slots: SlotRegistry, #[serde(default)] pub outputs: Vec<OutputEntry>, #[serde(default)] pub input: InputSettings, #[serde(default = "default_power_profile")] pub power_profile_default: String }` (`power_profile_default` in `["performance", "balanced", "power-saver"]`), with `ControlConfig::load_from_str`, `ControlConfig::validate`, `render_outputs_toml`, and `render_input_conf`.
     - Define `pub struct CompileReport { pub version: u32, pub written_files: Vec<PathBuf>, pub preserved_user_d_files: Vec<PathBuf> }`.
     - Implement `pub fn compile_configs(config: &ControlConfig, output_dir: &Path) -> Result<CompileReport, ControlError>`:
       - Validates `config` completely before creating/modifying any file.
       - Rejects any existing symlink at target paths (`slots.toml`, `outputs.toml`, `input.conf`) via `fs::symlink_metadata`.
       - Writes `slots.toml`, `outputs.toml`, and `input.conf` atomically (write unique temp file in `output_dir`, `sync_all`, rename over target) so a failure never leaves half-written configs.
       - NEVER creates, edits, truncates, or removes anything under `output_dir.join("user.d")`. If `output_dir.join("user.d")` exists as a directory, lists its sorted regular file paths in `preserved_user_d_files`.
     - Implement `pub fn load_effective_slots(base_dir: &Path) -> Result<SlotRegistry, ControlError>`:
       - Starts from `SlotRegistry::default()`, overlays `base_dir.join("slots.toml")` if present, then overlays every regular `.toml` file in `base_dir.join("user.d")` sorted lexicographically by filename so user drop-ins always win without being overwritten by recompilation.

Must still work:
  - `rktb --path . audit --strict` passes with zero errors and zero `HierarchyDrift` warnings.
  - Zero root `Cargo.toml` exists; no other component under `components/` is modified.

Drops: none

Tests:
  - `slot_registry_defaults_and_validation` in `components/tycho-control/src/slots.rs`: verifies `SlotRegistry::default()` contains `bar`, `launcher`, `notifications`, `osd`, `terminal` (`rio`), `browser` (`chromium`), `system_monitor` (`btop`), `bluetooth` (`bluetui`), and `file_manager`; verifies TOML round-trip and `merge_overlay` preservation of untouched defaults; asserts `validate_slot_id` / `validate_slot_spec` reject `-bad`, `../escape`, empty commands, newline injection, and invalid env var names.
  - `compiler_writes_atomically_and_preserves_user_d_dropins` in `components/tycho-control/src/compiler.rs`: creates a temp dir containing `user.d/99-custom.toml` (overriding `terminal` to `alacritty`) and `user.d/README.txt`, invokes `compile_configs` with a `DP-1` `fullscreen-only` output and custom `InputSettings`, verifies `slots.toml`, `outputs.toml`, and `input.conf` content, verifies `user.d/` files remain byte-for-byte untouched and appear in `preserved_user_d_files`, verifies `load_effective_slots` resolves `terminal` to `alacritty` while keeping `browser = chromium`, and verifies invalid `InputSettings` or a symlink at `input.conf` returns `Err` without clobbering existing files.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-control && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub struct SlotRegistry' components/tycho-control/src/slots.rs && grep -qE 'pub fn compile_configs' components/tycho-control/src/compiler.rs && grep -qE 'pub fn load_effective_slots' components/tycho-control/src/compiler.rs && grep -qE 'fn slot_registry_defaults_and_validation' components/tycho-control/src/slots.rs && grep -qE 'fn compiler_writes_atomically_and_preserves_user_d_dropins' components/tycho-control/src/compiler.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4M: Add `tycho-control` Live Subsystem Bridge (`ControlBackend`) & CLI (`tycho-control`)

* **Recommended Command:** `/boost`
* **Advances:** `FEAT-0025`, `FEAT-0026`, `TASK-0025`

```text
[STEP_ID]
STEP 4M: Add process-isolated subsystem adapters (`ControlBackend` + `SystemControlBackend` over `TYCHO_COMPOSITOR_SOCK` and component CLIs with graceful degradation and explicit firewall confirmation), the `tycho-control` CLI binary, and component README.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-control/Cargo.toml
  - components/tycho-control/Cargo.lock
  - components/tycho-control/src/lib.rs
  - components/tycho-control/src/bridge.rs (NEW)
  - components/tycho-control/src/main.rs (NEW)
  - components/tycho-control/README.md (NEW)
READ_ONLY_REFS:
  - components/tycho-control/src/slots.rs (SlotRegistry, SlotSpec, SlotCategory)
  - components/tycho-control/src/compiler.rs (ControlConfig, compile_configs, load_effective_slots)
  - components/tycho-compositor/src/ipc.rs:51-200 (IpcRequest, IpcCommand::{GetOutputs, SetOutputVrr, SetOutputTearing}, IpcResponse, IpcPayload::Outputs, OutputInfo, IPC_SOCKET_ENV)
  - components/tycho-compositor/src/output_config.rs:16-35 (VrrMode and VrrSupportState kebab-case serde encoding)
  - components/audio-media/src/lib.rs:30-40 (AudioStatus JSON fields)
  - components/power-session/src/main.rs:41-66 (tycho-power-session --profile get|set|cycle)
  - components/network/src/main.rs:22-117 (tycho-network-ctl status, vpn list, vpn import-file, bt power)
  - components/sharing/src/main.rs:81-95 (tycho-sharing-ctl status, set-mdns, service, firewall plan/apply)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER add path dependencies to sibling crates under `components/`. NEVER invoke `tycho-sharing-ctl firewall apply --confirm` unless `confirmed == true`. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE '"genkey"' components/network/src/vpn.rs && grep -qE 'pub fn compile_configs' components/tycho-control/src/compiler.rs

[MUTATION_SPEC]
Goal: Connect `tycho-control` to live Project-Tycho subsystems strictly across Unix-socket IPC and versioned CLI boundaries so both CLI callers and the upcoming Phase 4B dual UIs can inspect and mutate Display/VRR/Tearing, Audio, Power Profiles, Input, Network/VPN/BT, Sharing/SMB/Firewall, and Slots with graceful degradation when a daemon is offline.

Contract & Behavior:
  1. Binary target (`components/tycho-control/Cargo.toml`, `src/lib.rs`):
     - Add `[[bin]] name = "tycho-control" path = "src/main.rs"`.
     - Export `pub mod bridge;` and re-export bridge types from `src/lib.rs`.
  2. Subsystem bridge (`components/tycho-control/src/bridge.rs`):
     - Define JSON-serializable view structs matching the exact wire formats of existing components:
       - `DisplayOutputView` (`name`, `width`, `height`, `vrr_mode`, `vrr_support`, `vrr_enabled`, `allow_tearing`, `tearing_supported`, `tearing_active`, matching `tycho-compositor`'s `OutputInfo` with `#[serde(default)]` resilience and kebab-case strings `"off" | "on" | "fullscreen-only"` / `"not-supported" | "requires-modeset" | "supported"`).
       - `AudioStatusView` (`volume_pct: u16`, `muted: bool`, `node_name: Option<String>`, `node_description: Option<String>`).
       - `PowerProfileView` (`active: String`, `available: Vec<String>`, `backend: String`).
       - `NetworkSummaryView` (`active_ssid: Option<String>`, `link_count: usize`, `bluetooth_powered: bool`, `bluetooth_tui: String`).
       - `VpnProfilesView` (`wireguard: Vec<String>`, `openvpn: Vec<String>`).
       - `SharingSummaryView` (`mdns_active: bool`, `wsdd_active: bool`, `remote_desktop_slot: String`, `remote_desktop_active: bool`, `ssh_active: bool`, `smb_active: bool`).
       - `ControlSnapshot` (`version: u32`, `outputs: Vec<DisplayOutputView>`, `audio: Option<AudioStatusView>`, `power_profile: Option<PowerProfileView>`, `network: Option<NetworkSummaryView>`, `vpn_profiles: Option<VpnProfilesView>`, `sharing: Option<SharingSummaryView>`, `slots: SlotRegistry`, `warnings: Vec<String>`).
     - Implement newline-delimited JSON compositor IPC client (`TYCHO_COMPOSITOR_SOCK`, 64 KiB line cap, 2s timeouts) sending exact `{"version":1,"command":"GetOutputs"}`, `{"version":1,"command":{"SetOutputVrr":{"output":...,"mode":...}}}`, and `{"version":1,"command":{"SetOutputTearing":{"output":...,"allow_tearing":...}}}` frames matching `tycho-compositor`'s `IpcRequest`/`IpcCommand` serde representation (`VrrMode` kebab-case `"off" | "on" | "fullscreen-only"`).
     - Define `pub trait ControlBackend` + `pub struct SystemControlBackend` (with configurable socket path and binary paths defaulting to `tycho-audio-ctl`, `tycho-power-session`, `tycho-input-apply`, `tycho-network-ctl`, `tycho-sharing-ctl`):
       - `snapshot(&self, config_dir: &Path) -> ControlSnapshot`: queries compositor outputs, audio, power profile, network status, vpn list, sharing status, and `load_effective_slots(config_dir)`. Any unavailable socket/binary or non-zero subsystem error MUST degrade that field to `None` (or empty `outputs`) and append a descriptive string to `warnings` rather than failing the whole snapshot.
       - `set_output_vrr(&self, output: Option<&str>, mode: &str) -> Result<(), ControlError>` (validates `"off" | "on" | "fullscreen-only"`).
       - `set_output_tearing(&self, output: Option<&str>, allow_tearing: bool) -> Result<(), ControlError>`.
       - `set_audio_volume(&self, pct: u16) -> Result<AudioStatusView, ControlError>` (clamps/validates `0..=150`), `toggle_audio_mute(&self) -> Result<AudioStatusView, ControlError>`.
       - `set_power_profile(&self, profile: &str) -> Result<PowerProfileView, ControlError>` (validates `"performance" | "balanced" | "power-saver"`).
       - `apply_input_config(&self, config_path: &Path) -> Result<(), ControlError>`.
       - `set_bluetooth_power(&self, powered: bool) -> Result<(), ControlError>`.
       - `import_vpn_file(&self, kind: &str, profile: &str, path: &Path) -> Result<(), ControlError>` (validates `kind` in `["wireguard", "openvpn"]` and non-empty safe profile name).
       - `set_sharing_mdns(&self, enabled: bool) -> Result<(), ControlError>`, `set_sharing_service(&self, unit: &str, enable: bool) -> Result<(), ControlError>`, `plan_sharing_firewall(&self, sharing_config: &Path) -> Result<String, ControlError>`, and `apply_sharing_firewall(&self, sharing_config: &Path, confirmed: bool) -> Result<(), ControlError>` (MUST return `Err(ControlError::Validation(_))` without spawning any command when `!confirmed`).
  3. CLI binary (`components/tycho-control/src/main.rs`) & docs (`components/tycho-control/README.md`):
     - Subcommands:
       - `status [--config-dir <DIR>]` -> JSON `ControlSnapshot`
       - `slots list [--config-dir <DIR>]` -> JSON effective `SlotRegistry`
       - `slots get <ID> [--config-dir <DIR>]` -> JSON `SlotSpec` (exit `1` if missing, `2` if invalid ID)
       - `slots set <ID> <CMD> [--category <shell|session|app|tui_suite>] [--arg <ARG>]... [--config-dir <DIR>] [--dry-run]` -> validates & atomically updates `slots.toml` without touching `user.d/`
       - `compile [--config <FILE>] [--output-dir <DIR>] [--dry-run]` -> compiles `ControlConfig` preserving `user.d/` and prints `CompileReport` JSON (or planned paths on `--dry-run`)
       - `display set-vrr <off|on|fullscreen-only> [--output <NAME>] [--dry-run]`
       - `display set-tearing <on|off> [--output <NAME>] [--dry-run]`
       - `power set-profile <performance|balanced|power-saver> [--dry-run]`
       - `-h | --help`
     - Exit `2` on usage/validation errors, `1` on runtime backend errors, `0` on success.
     - Author `components/tycho-control/README.md` documenting slot registry defaults, `user.d/` preservation, CLI subcommands, and IPC/CLI subsystem isolation.

Must still work:
  - All STEP 4L `slots` and `compiler` tests continue to pass unchanged.
  - Wire serialization for `GetOutputs`, `SetOutputVrr`, and `SetOutputTearing` matches `tycho-compositor/src/ipc.rs` + `output_config.rs` exactly.

Drops: none

Tests:
  - `bridge_compositor_ipc_roundtrip_and_snapshot_graceful_degradation` in `components/tycho-control/src/bridge.rs`: binds a real temp `UnixListener` responding with `tycho-compositor`'s exact `IpcResponse::Ok` JSON for `GetOutputs`, `SetOutputVrr`, and `SetOutputTearing`; configures `SystemControlBackend` with that socket and nonexistent binary paths for audio/power/network/sharing; asserts `snapshot()` returns the parsed output (`DP-1`, VRR `fullscreen-only`, `allow_tearing = true`), effective default slots, `None` for missing subsystems, and non-empty `warnings`; asserts `set_output_vrr` and `set_output_tearing` send valid JSON frames and succeed.
  - `bridge_firewall_apply_enforces_explicit_confirmation` in `components/tycho-control/src/bridge.rs`: verifies `apply_sharing_firewall(path, false)` returns `Err(ControlError::Validation(_))` without invoking any process, and verifies the command builder for `confirmed = true` produces `["firewall", "apply", "--config", <path>, "--confirm"]`.
  - `cli_parses_subcommands_and_dry_run_preserves_disk` in `components/tycho-control/src/main.rs`: verifies `parse_args` accepts `status`, `slots list`, `slots set terminal foot --arg -e --dry-run`, `compile --output-dir ... --dry-run`, `display set-vrr fullscreen-only`, `display set-tearing on`, and `power set-profile performance`, and rejects unknown flags/invalid modes.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-control && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo run --quiet --bin tycho-control -- --help >/dev/null) && grep -qE 'pub trait ControlBackend' components/tycho-control/src/bridge.rs && grep -qE 'fn bridge_compositor_ipc_roundtrip_and_snapshot_graceful_degradation' components/tycho-control/src/bridge.rs && grep -qE 'fn bridge_firewall_apply_enforces_explicit_confirmation' components/tycho-control/src/bridge.rs && grep -qE 'fn cli_parses_subcommands_and_dry_run_preserves_disk' components/tycho-control/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4N: Implement `tycho-control` Dual Settings UI: `ratatui` Control Deck + GTK 4 Settings App (`sway-settings` Port, Zero Animations)

* **Recommended Command:** `/boost`
* **Advances:** `FEAT-0026`, `TASK-0025`

```text
[STEP_ID]
STEP 4N: Add the `ratatui` Control Deck (`tui.rs`) and feature-gated zero-animation GTK 4 settings UI (`gui.rs`, `sway-settings` port) covering all 7 settings pages to `components/tycho-control` and wire `tycho-control tui` / `tycho-control gui`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-control/Cargo.toml
  - components/tycho-control/Cargo.lock
  - components/tycho-control/src/lib.rs
  - components/tycho-control/src/tui.rs (NEW)
  - components/tycho-control/src/gui.rs (NEW)
  - components/tycho-control/src/main.rs
  - components/tycho-control/README.md
READ_ONLY_REFS:
  - components/tycho-control/src/bridge.rs (ControlBackend, ControlSnapshot, DisplayOutputView, AudioStatusView, PowerProfileView, NetworkSummaryView, VpnProfilesView, SharingSummaryView)
  - components/tycho-control/src/slots.rs (SlotRegistry, SlotSpec)
  - components/power-session/Cargo.toml:15-25 (verified offline gtk4 = "0.9" + gtk4-ui feature pattern)
  - components/power-session/src/ui.rs:29-80 (zero-animation GTK 4 CSS style baseline)
  - docs/DE_ARCHITECTURE.md:33,136-146 (D11 dual settings UI, sway-settings GTK 4 port, zero Crossfade animations)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER enable GTK stack transitions (MUST use `StackTransitionType::None`). NEVER execute `apply_sharing_firewall` without explicit interactive confirmation. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub trait ControlBackend' components/tycho-control/src/bridge.rs

[MUTATION_SPEC]
Goal: Deliver full feature parity across both Project-Tycho settings interfaces inside `components/tycho-control` — the terminal `ratatui` Control Deck and the GTK 4 settings application (`sway-settings` port, zero animations) — covering Display/VRR, Audio, Power Profiles, Input, Network/VPN/BT, Sharing/SMB/Firewall, and Slots.

Contract & Behavior:
  1. Dependencies & features (`components/tycho-control/Cargo.toml`, `src/lib.rs`):
     - Add `ratatui = "0.29"` and `crossterm = "0.28"` (always enabled).
     - Add `[features] default = ["gtk4-ui"]` and `gtk4-ui = ["dep:gtk4"]`, with `gtk4 = { version = "0.9", optional = true }`.
     - Export `pub mod tui;` and `pub mod gui;` from `src/lib.rs`.
     - Crate MUST build and pass `cargo test` under BOTH default features (`gtk4-ui`) and `--no-default-features` with zero warnings.
  2. `ratatui` Control Deck (`components/tycho-control/src/tui.rs`):
     - Define `pub enum SettingsTab { Display, Audio, Power, Input, Network, Sharing, Slots }` with `SettingsTab::ALL: [SettingsTab; 7]` and `title(&self) -> &'static str`.
     - Define `pub struct ControlDeckApp` holding `active_tab: SettingsTab`, `selected_row: usize`, `snapshot: ControlSnapshot`, `status_message: String`, `pending_firewall_confirm: bool`, and `should_quit: bool`, with constructor `ControlDeckApp::new(snapshot: ControlSnapshot)`.
     - Top-down container layout in `pub fn render_control_deck(frame: &mut Frame, app: &ControlDeckApp)`:
       - Root vertical split (`Layout::vertical`):
         1. Header / Tab bar (`Constraint::Length(3)`) showing all 7 tabs with active highlight.
         2. Active page body (`Constraint::Min(0)`) rendering rows/details for the selected tab (Display outputs + VRR/tearing; Audio volume/mute/sink; Power active/available profiles; Input summary; Network SSID/links/BT + WireGuard/OpenVPN profile names; Sharing mDNS/WSDD/VNC/SSH/SMB + firewall confirmation prompt when armed; Slots table with `id -> command`).
         3. Status & keybind footer (`Constraint::Length(3)`).
       - Must safely clip/truncate long strings (long connector names, long SSIDs, long slot commands, long status lines) so rendering NEVER panics or overflows even at narrow terminal sizes (`60x18` and `80x24`).
     - Key handling `pub fn handle_key(&mut self, key: KeyEvent, backend: &dyn ControlBackend, config_dir: &Path)`:
       - `Tab`/`Right`/`l` next tab, `BackTab`/`Left`/`h` previous tab, `'1'`..`'7'` direct tab jump (all reset `selected_row = 0` and clear `pending_firewall_confirm`).
       - `Down`/`j` and `Up`/`k` navigate rows clamped to current tab's item count.
       - `Enter`/`' '` execute the selected tab's action via `ControlBackend` (Display: cycle VRR on selected output or toggle tearing; Audio: toggle mute; Power: cycle profile; Network: toggle Bluetooth power; Sharing: toggle mDNS or arm `pending_firewall_confirm` requiring explicit `'y'` keypress before calling `apply_sharing_firewall(..., true)`, with `'n'`/`Esc` cancelling).
       - `'+'`/`'-'` adjust audio volume by ±5% on the Audio tab.
       - `'r'` refreshes `self.snapshot = backend.snapshot(config_dir)`.
       - `'q'`/`Esc` (when no confirmation prompt is armed) sets `self.should_quit = true`.
     - Interactive runner `pub fn run_tui(backend: &dyn ControlBackend, config_dir: &Path) -> Result<(), ControlError>` entering raw mode + alternate screen and unconditionally restoring terminal state on exit or error.
  3. GTK 4 settings UI (`components/tycho-control/src/gui.rs`, `sway-settings` port, zero animations):
     - Constants: `pub const GUI_APP_ID: &str = "org.tycho.Control";`, `pub const MIN_WINDOW_WIDTH_PX: i32 = 720;`, `pub const MIN_WINDOW_HEIGHT_PX: i32 = 480;`, and `pub const SETTINGS_CSS: &str` enforcing `transition: none; animation: none;` on window, sidebar, stack, buttons, switches, and labels.
     - Always-compiled headless UI model: `pub struct GuiPageSummary { pub id: &'static str, pub title: &'static str, pub summary: String }` and `pub fn build_gui_page_summaries(snapshot: &ControlSnapshot) -> Vec<GuiPageSummary>` returning all 7 pages (`display`, `audio`, `power`, `input`, `network`, `sharing`, `slots`) with accurate live state and graceful `"Unavailable"` fallback text when an optional subsystem is `None`.
     - Under `#[cfg(feature = "gtk4-ui")]`: `pub fn run_gui(backend: Arc<dyn ControlBackend + Send + Sync>, config_dir: PathBuf) -> Result<(), ControlError>` creates a `gtk4::Application` (`GUI_APP_ID`) and `gtk4::ApplicationWindow` (default/min size `>= 720x480`) with a left navigation `gtk4::ListBox` and a right `gtk4::Stack` configured strictly with `stack.set_transition_type(gtk4::StackTransitionType::None)` and `stack.set_transition_duration(0)`, applies `SETTINGS_CSS`, populates all 7 pages wired to `ControlBackend` (including explicit confirmation toggle/step before calling `apply_sharing_firewall(..., true)`), and supports `Escape` / window close cleanly.
     - Under `#[cfg(not(feature = "gtk4-ui"))]`: `pub fn run_gui(_backend: Arc<dyn ControlBackend + Send + Sync>, _config_dir: PathBuf) -> Result<(), ControlError>` returns `Err(ControlError::Validation("gtk4-ui feature is not enabled in this build".to_owned()))`.
  4. CLI & documentation (`components/tycho-control/src/main.rs`, `components/tycho-control/README.md`):
     - Add `tui [--config-dir <DIR>] [--dry-run]` and `gui [--config-dir <DIR>] [--dry-run]` subcommands to `tycho-control` (with `--dry-run` emitting JSON describing mode, page IDs, and config_dir without opening a TTY or Wayland display).
     - Update `components/tycho-control/README.md` with `tui` / `gui` usage, `--no-default-features` build note, and zero-animation policy.

Must still work:
  - All STEP 4L and STEP 4M tests remain green.
  - `tycho-control` compiles cleanly with both default (`gtk4-ui`) and `--no-default-features` builds under `-D warnings`.

Drops: none

Tests:
  - `tui_renders_all_tabs_at_narrow_size_and_handles_long_text_and_keys` in `components/tycho-control/src/tui.rs`: builds a `ControlSnapshot` with long connector/SSID/slot names (`> 80` chars) and renders every `SettingsTab` into `ratatui::backend::TestBackend::new(60, 18)` and `TestBackend::new(80, 24)` asserting non-empty tab header & page content inside buffer without panics; dispatches real `KeyEvent`s (`Tab`, `Down`, `Enter`, `'+'`, `'r'`, `'q'`) against a mock `ControlBackend` asserting VRR/mute/profile mutations, firewall confirmation guard (`'n'` cancels, `'y'` confirms), and `should_quit == true`.
  - `gui_page_summaries_and_zero_animation_css` in `components/tycho-control/src/gui.rs`: calls `build_gui_page_summaries` on both populated and degraded (`None`) `ControlSnapshot` values asserting all 7 pages (`display`, `audio`, `power`, `input`, `network`, `sharing`, `slots`) are present with expected text, and asserts `SETTINGS_CSS` contains `transition: none;` and `animation: none;`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-control && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet --bin tycho-control -- tui --dry-run >/dev/null && cargo run --quiet --bin tycho-control -- gui --dry-run >/dev/null) && grep -qE 'pub fn render_control_deck' components/tycho-control/src/tui.rs && grep -qE 'StackTransitionType::None' components/tycho-control/src/gui.rs && grep -qE 'fn tui_renders_all_tabs_at_narrow_size_and_handles_long_text_and_keys' components/tycho-control/src/tui.rs && grep -qE 'fn gui_page_summaries_and_zero_animation_css' components/tycho-control/src/gui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4O: Pin Phase 4 App & `tui-suite` Slots (`rio`, `chromium`, `btop`, `bluetui`, Temp `file_manager`) & Align `desktop-compat` MIME Defaults

* **Recommended Command:** `/goal`
* **Advances:** `FEAT-0022`, `TASK-0008`

```text
[STEP_ID]
STEP 4O: Implement declarative `components/tui-suite` pinned Phase 4 app & TUI companion slots (`rio`, Debian `chromium` Wayland flags + hardening policy, `btop`, `bluetui`, temporary `file_manager` slot), `tycho-slot-launch`, and `--self-test` verifier, and align `components/desktop-compat` `tycho-mimeapps.list` to `chromium.desktop` primary.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tui-suite/config/slots.toml (NEW)
  - components/tui-suite/config/chromium-flags.conf (NEW)
  - components/tui-suite/config/chromium-policy.json (NEW)
  - components/tui-suite/bin/tycho-slot-launch (NEW)
  - components/tui-suite/bin/tycho-tui-suite-verify.sh (NEW)
  - components/tui-suite/README.md (NEW)
  - components/desktop-compat/config/tycho-mimeapps.list
  - components/desktop-compat/bin/tycho-desktop-compat-verify.sh
  - components/desktop-compat/README.md
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:31-35,81,131 (D9 btop, D10 rio, Debian chromium Wayland flags + hardening policy, temp file_manager -> tycho-files)
  - components/tycho-control/src/slots.rs (SlotRegistry TOML format and canonical slot IDs)
  - components/desktop-compat/config/tycho-mimeapps.list:1-17
  - components/desktop-compat/bin/tycho-desktop-compat-verify.sh:92-125
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER use `eval`, `python`, or `python3` in any shell script. NEVER hardcode `/home/`, `sway`, or `COSMIC` references. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub trait ControlBackend' components/tycho-control/src/bridge.rs && test -f components/tycho-control/src/main.rs

[MUTATION_SPEC]
Goal: Provide deployable, swappable Phase 4 app & TUI companion slot configurations (`rio`, Debian `chromium` with Wayland/PipeWire/keyring flags and hardening policy, `btop`, `bluetui`, temporary `file_manager` slot) and align desktop-scoped MIME defaults so web links open in Chromium by default while remaining cleanly swappable via `tycho-control` and `NovOS`.

Contract & Behavior:
  1. Declarative slot template (`components/tui-suite/config/slots.toml`):
     - Valid TOML matching `tycho_control::SlotRegistry` schema (`version = 1` + `[slots.<id>]` tables with `id`, `category`, `command`, `args`, `description`).
     - Pins Phase 4 defaults per D7/D9/D10: `terminal` (`rio`, `category = "app"`), `browser` (`chromium`, `category = "app"`), `file_manager` (`yazi`, `category = "app"`, explicitly documented as temporary Phase 4 placeholder superseded by `tycho-files` in Phase 5A), `system_monitor` (`btop`, `category = "tui_suite"`), `bluetooth` (`bluetui`, `category = "tui_suite"`), `mixer` (`wiremix`, `category = "tui_suite"`), `git_tui` (`lazygit`, `category = "tui_suite"`), and `editor` (`nvim`, `category = "tui_suite"`).
  2. Chromium Wayland flags & hardening policy (`components/tui-suite/config/chromium-flags.conf`, `components/tui-suite/config/chromium-policy.json`):
     - `chromium-flags.conf`: includes `--ozone-platform-hint=auto`, `--enable-features=UseOzonePlatform,WebRTCPipeWireCapturer`, and `--password-store=gnome-libsecret` (compatible with `/etc/chromium.d/` and `~/.config/chromium-flags.conf`).
     - `chromium-policy.json`: valid JSON managed policy (`/etc/chromium/policies/managed/tycho-hardening.json`) setting privacy/de-bloat defaults (`MetricsReportingEnabled: false`, `BackgroundModeEnabled: false`, `PrivacySandboxPromptEnabled: false`, `PrivacySandboxAdTopicsEnabled: false`, `AutofillCreditCardEnabled: false`, `DefaultNotificationsSetting: 2`) without breaking Wayland or PipeWire WebRTC capture.
  3. Slot launcher script (`components/tui-suite/bin/tycho-slot-launch`, executable `0755`, POSIX/Bash, zero `eval`, zero `python`/`python3`):
     - Usage: `tycho-slot-launch [--slots-file <PATH>] [--dry-run] [--in-terminal] <SLOT_ID> [-- <EXTRA_ARGS>...]` plus `-h|--help`.
     - Precedence for slots file: `--slots-file` > `$TYCHO_SLOTS_FILE` > `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/slots.toml` > `/etc/tycho/slots.toml` > sibling `../config/slots.toml`.
     - Validates `<SLOT_ID>` matches `^[a-z0-9][a-z0-9_-]*$`; exits `2` on invalid/missing/unknown slot ID or unrecognized flag.
     - Parses `[slots.<id>]` `command = "..."` safely without `eval`; when `--in-terminal` is passed, resolves the `terminal` slot command and constructs `<terminal_cmd> -e <slot_cmd> [EXTRA_ARGS...]`; on `--dry-run`, prints the resolved argv cleanly without executing; otherwise `exec`s the resolved command (exiting `127` if binary not found).
  4. Offline self-test verifier (`components/tui-suite/bin/tycho-tui-suite-verify.sh`, executable `0755`, `--self-test` / `--help`, zero `eval`, zero `python`/`python3`):
     - Checks required files & executable bits, `bash -n`, zero-`eval`/zero-`python`/zero-`/home/`/zero-`sway`/zero-`COSMIC` hygiene.
     - Validates `slots.toml` contains all pinned Phase 4 slots (`rio`, `chromium`, `btop`, `bluetui`, `file_manager`) and validates it via `tycho-control slots list --config-dir <tempdir>` (or checks `tycho-control` TOML compatibility if `cargo`/binary is available, plus structural grep checks).
     - Validates `chromium-flags.conf` required flags and `chromium-policy.json` JSON validity (via `jq empty` when `jq` is installed + required policy keys).
     - Exercises `tycho-slot-launch --dry-run` for `terminal` (`rio`), `browser` (`chromium`), `--in-terminal system_monitor` (`rio -e btop`), `--in-terminal bluetooth` (`rio -e bluetui`), custom `--slots-file` override swapping `browser` to `ungoogled-chromium`, and exit `2` on unknown/invalid slot IDs and unknown flags.
  5. `desktop-compat` MIME alignment (`components/desktop-compat/config/tycho-mimeapps.list`, `bin/tycho-desktop-compat-verify.sh`, `README.md`):
     - Update `text/html`, `x-scheme-handler/http`, and `x-scheme-handler/https` in `tycho-mimeapps.list` to `chromium.desktop;firefox.desktop;` (Chromium primary per D10, Firefox fallback retained).
     - Extend `tycho-desktop-compat-verify.sh` to assert `chromium.desktop;` is the primary handler for `text/html`, `x-scheme-handler/http`, and `x-scheme-handler/https`.
     - Update `components/desktop-compat/README.md` to note `chromium.desktop` primary web handler alignment with `tui-suite` / D10.
  6. Documentation (`components/tui-suite/README.md`):
     - Document pinned Phase 4 defaults, `tycho-control` slot swappability, Chromium Wayland flags/hardening policy install paths, `tycho-slot-launch` usage, and `--self-test` command.

Must still work:
  - `components/desktop-compat/bin/tycho-desktop-compat-verify.sh --self-test` exits `0` with all existing gsettings/systemd/fontconfig/hygiene checks intact.
  - `components/tui-suite/config/slots.toml` loads cleanly with `tycho_control::SlotRegistry::load_from_str`.

Drops: none

Tests:
  - `components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test`: validates files, syntax, hygiene, `slots.toml`, Chromium Wayland flags & JSON policy, `tycho-slot-launch --dry-run` (direct, `--in-terminal`, custom `--slots-file` override), and exit `2` rejections -> exits `0`.
  - `components/desktop-compat/bin/tycho-desktop-compat-verify.sh --self-test`: validates updated `tycho-mimeapps.list` (`chromium.desktop;` primary) and all existing `desktop-compat` checks -> exits `0`.

[POST_GATE]
rktb --path . audit --strict && components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test && components/desktop-compat/bin/tycho-desktop-compat-verify.sh --self-test && (cd components/tycho-control && export CARGO_NET_OFFLINE=true && cargo run --quiet --bin tycho-control -- slots list --config-dir ../tui-suite/config >/dev/null) && grep -qE '^text/html=chromium\.desktop;' components/desktop-compat/config/tycho-mimeapps.list && grep -qE '^x-scheme-handler/http=chromium\.desktop;' components/desktop-compat/config/tycho-mimeapps.list && grep -qE '^x-scheme-handler/https=chromium\.desktop;' components/desktop-compat/config/tycho-mimeapps.list

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 4P: Close OpenVPN Opaque-Tag Control-Character Bypass (`BUG-0101`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0101`

```text
[STEP_ID]
STEP 4P: Reject non-`\t`/`\n`/`\r` ASCII control characters (including VT `0x0b` and FF `0x0c`) in `components/network/src/vpn.rs` `validate_openvpn_conf` to eliminate the OpenVPN C `isspace()` opaque-tag parser differential.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/network/src/vpn.rs
READ_ONLY_REFS:
  - components/network/src/vpn.rs:598-685 (validate_openvpn_conf, ALLOWED_OPENVPN_OPAQUE_TAGS, BLOCKED_OPENVPN_DIRECTIVES)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT add a root `Cargo.toml`. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn validate_openvpn_conf' components/network/src/vpn.rs

[MUTATION_SPEC]
Goal: Guarantee `validate_openvpn_conf` rejects any OpenVPN `.ovpn` profile containing ASCII VT (`\x0b`), FF (`\x0c`), or any other ASCII control byte outside `\t`, `\n`, and `\r`, closing the privileged opaque-tag bypass (`<ca>\n\x0b</ca>\nscript-security 2\nup /bin/id\n</ca>`).

Contract & Behavior:
  1. `components/network/src/vpn.rs` (`validate_openvpn_conf`):
     - Reject any input byte `b` where `(b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 0x7f` (covering NUL `0x00`, VT `0x0b`, FF `0x0c`, ESC `0x1b`, DEL `0x7f`, and all other non-whitespace ASCII control bytes) anywhere in `raw` with `Err(NetworkError::Validation(...))`.
     - Preserve all existing OpenVPN validation rules: `1..=MAX_VPN_CONFIG_BYTES` byte limit, ASCII `[' ', '\t', '\r']` line trimming, exact lowercase `<tag>`/`</tag>` matching for `ALLOWED_OPENVPN_OPAQUE_TAGS` and `<connection>`, rejection of any nested `<...>` line inside opaque blocks, blocked directives (`script-security`, `up`, `down`, `genkey`, `memstats`, `ifconfig-pool-persist`, `management-*`, etc.), and required `remote` directive.

Must still work:
  - Valid `.ovpn` profiles using LF or CRLF line endings, space/tab indentation, `<connection>` blocks, and PEM blocks inside `<ca>`, `<cert>`, `<key>`, `<tls-auth>`, `<tls-crypt>`, `<tls-crypt-v2>`, `<extra-certs>`, `<crl-verify>`, and `<dh>` continue to pass `validate_openvpn_conf`.
  - All existing `components/network` unit tests remain green.

Drops: none

Tests:
  - `openvpn_validator_rejects_vt_ff_and_control_char_opaque_tag_bypass` in `components/network/src/vpn.rs`: calls `validate_openvpn_conf` with `<ca>\n\x0b</ca>\nscript-security 2\nup /bin/id\n</ca>\nremote 192.0.2.1 1194\n`, the `\x0c` (FF) variant, a directive line prefixed by `\x0b` or `\x0c`, and an ESC (`\x1b`) / DEL (`\x7f`) byte inside `<ca>` -> asserts `Err(NetworkError::Validation(_))` for each, while asserting a valid `\t`/`\r\n` `<ca>` profile returns `Ok(())`.

[POST_GATE]
rktb --path . audit --strict && (cd components/network && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'fn openvpn_validator_rejects_vt_ff_and_control_char_opaque_tag_bypass' components/network/src/vpn.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4Q: Harden `tycho-control` Input Env Scrubbing & CLI `slots set` Parsing (`BUG-0102`, `BUG-0110`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0102`, `BUG-0110`

```text
[STEP_ID]
STEP 4Q: Scrub all 13 inherited `TYCHO_*` input override env vars in `SystemControlBackend::apply_input_config` and harden `tycho-control` CLI `slots set` argument and help-flag parsing.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-control/src/bridge.rs
  - components/tycho-control/src/main.rs
READ_ONLY_REFS:
  - components/tycho-control/src/bridge.rs:288-318,585-589 (run_cli, apply_input_config)
  - components/input-config/bin/tycho-input-apply:66-93,177-206 (exact 13 TYCHO_* input override env vars)
  - components/tycho-control/src/main.rs:165-305,596-660,823-969 (parse_args, execute_command, CLI tests)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT add sibling crate path dependencies or a root `Cargo.toml`. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'fn apply_input_config' components/tycho-control/src/bridge.rs && grep -qE 'fn parse_args' components/tycho-control/src/main.rs

[MUTATION_SPEC]
Goal: Ensure live `tycho-control` input configuration updates are never silently reverted by inherited session `TYCHO_*` environment variables, and prevent malformed `tycho-control slots set` invocations (`slots set browser --dry-run`) from writing flag tokens to disk or hijacking `--arg -h`/`--arg --help`.

Contract & Behavior:
  1. `components/tycho-control/src/bridge.rs`:
     - Define `pub const INPUT_OVERRIDE_ENV_VARS: [&str; 13]` listing all 13 `tycho-input-apply` environment override keys: `TYCHO_XKB_RULES`, `TYCHO_XKB_MODEL`, `TYCHO_XKB_LAYOUT`, `TYCHO_XKB_VARIANT`, `TYCHO_XKB_OPTIONS`, `TYCHO_KB_REPEAT_DELAY_MS`, `TYCHO_KB_REPEAT_RATE`, `TYCHO_POINTER_ACCEL_PROFILE`, `TYCHO_POINTER_ACCEL_SPEED`, `TYCHO_POINTER_NATURAL_SCROLL`, `TYCHO_TOUCHPAD_TAP_TO_CLICK`, `TYCHO_IME_ENABLE`, and `TYCHO_IME_BACKEND`.
     - In `SystemControlBackend::apply_input_config`, construct the child `std::process::Command` for `self.input_bin` with `.env_remove(key)` for every key in `INPUT_OVERRIDE_ENV_VARS` and `.env("TYCHO_INPUT_CONFIG", config_path)` so stale session env vars exported at login never override `config_path`.
  2. `components/tycho-control/src/main.rs` (`parse_args`):
     - Remove the global `args.iter().any(|a| a == "-h" || a == "--help")` pre-scan. Recognize `-h` / `--help` only in command or option-flag positions (`args[0]` or subcommand flag loops) — NEVER when passed as the value argument to `--arg`, `--config-dir`, `--output-dir`, `--config`, `--output`, or `--category`.
     - In `slots set`:
       - Return `Ok(CliCommand::Help)` if `args.get(2)` or `args.get(3)` is `"-h"` or `"--help"`.
       - Reject any `<CMD>` (`args[3]`) starting with `'-'` (e.g., `--dry-run`, `--category`, `--arg`, `--config-dir`) with `Err(...)` (yielding exit code `2` in `main()`), preventing `slots set <ID> --dry-run` from writing `command = "--dry-run"` to `slots.toml`.
       - Allow `--arg -h` and `--arg --help` to be captured verbatim in `CliCommand::SlotsSet { args, .. }`.

Must still work:
  - `tycho-control -h`, `tycho-control --help`, `tycho-control slots --help`, `tycho-control slots set --help`, and all existing subcommands (`status`, `slots list|get|set`, `compile`, `display set-vrr|set-tearing`, `power set-profile`, `tui`, `gui`) continue to parse and work unchanged.
  - Both default (`gtk4-ui`) and `--no-default-features` builds of `components/tycho-control` pass clippy `-D warnings` and tests.

Drops: none

Tests:
  - `apply_input_config_scrubs_inherited_tycho_input_env_vars` in `components/tycho-control/src/bridge.rs`: verifies every key in `INPUT_OVERRIDE_ENV_VARS` is explicitly removed on the `Command` built for `apply_input_config` AND executes a temporary POSIX mock `input_bin` script via `SystemControlBackend::apply_input_config` confirming `TYCHO_INPUT_CONFIG` is passed while all 13 `INPUT_OVERRIDE_ENV_VARS` are unset in the child process.
  - `cli_slots_set_rejects_flag_as_cmd_allows_help_in_arg_and_writes_atomically` in `components/tycho-control/src/main.rs`: asserts `parse_args(["slots", "set", "browser", "--dry-run"])` and `parse_args(["slots", "set", "browser", "--category", "app"])` return `Err(_)` without touching disk; asserts `parse_args(["slots", "set", "mytool", "mycmd", "--arg", "-h", "--arg", "--help"])` parses `CliCommand::SlotsSet { args: vec!["-h", "--help"], .. }`; asserts `["--help"]`, `["slots", "--help"]`, and `["slots", "set", "--help"]` return `Ok(CliCommand::Help)`; and executes real non-dry-run `execute_command(SlotsSet { dry_run: false, .. })` against a temp `--config-dir`, verifying `slots.toml` is written atomically with `command = "mycmd"` and `args = ["-h", "--help"]`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-control && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features) && grep -qE 'pub const INPUT_OVERRIDE_ENV_VARS' components/tycho-control/src/bridge.rs && grep -qE 'fn apply_input_config_scrubs_inherited_tycho_input_env_vars' components/tycho-control/src/bridge.rs && grep -qE 'fn cli_slots_set_rejects_flag_as_cmd_allows_help_in_arg_and_writes_atomically' components/tycho-control/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4R: Harden `tycho-control` Dual UIs — TUI Narrow/Dispatch Fixes & Async GTK 4 State Sync (`BUG-0105`–`BUG-0109`)

* **Recommended Command:** `/boost`
* **Advances:** `BUG-0105`, `BUG-0106`, `BUG-0107`, `BUG-0108`, `BUG-0109`, `FEAT-0026`, `TASK-0025`

```text
[STEP_ID]
STEP 4R: Fix `tycho-control` TUI narrow tab header rendering (`60x18`), row-scoped action dispatch, degraded Power row count, and tab-switch firewall reset, and fix GTK 4 Display/Audio/Power label refresh, `Switch` error resync, non-blocking worker dispatch, and exit-code propagation.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-control/src/tui.rs
  - components/tycho-control/src/gui.rs
READ_ONLY_REFS:
  - components/tycho-control/src/tui.rs:99-390,466-650,960-1051 (ControlDeckApp, render_tabs_bar, narrow/key tests)
  - components/tycho-control/src/gui.rs:94-260,268-722 (build_gui_page_summaries, run_gui)
  - components/tycho-control/src/lib.rs:11-39 (ControlError)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do NOT enable GTK 4 animations or stack transitions (`StackTransitionType::None`, `transition: none;`, `animation: none;` must remain enforced). Do NOT add sibling crate path dependencies or a root `Cargo.toml`. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn render_control_deck' components/tycho-control/src/tui.rs && grep -qE 'pub fn build_gui_page_summaries' components/tycho-control/src/gui.rs

[MUTATION_SPEC]
Goal: Make both `tycho-control` UIs (`ratatui` Control Deck and zero-animation GTK 4 settings app) accurately reflect live state, never clip tabs at `60x18`, never trigger unintended hardware mutations from informational TUI rows, never freeze the GTK 4 UI thread on IPC/Polkit calls, and report non-zero GTK exit codes cleanly.

Contract & Behavior:
  1. `components/tycho-control/src/tui.rs` (`BUG-0108`, `BUG-0109`):
     - **Narrow-safe tab header (`render_tabs_bar`):**
       - For `area.width >= 63`: render full tab titles with default padding and `"|"` divider.
       - For `49 <= area.width < 63` (covering `60x18`): render all 7 full titles (`Display`, `Audio`, `Power`, `Input`, `Network`, `Sharing`, `Slots`) with `.padding("", "")` and `"|"` divider (47 inner chars + 2 borders = 49 cols), fitting completely inside header row `y = 1` with zero clipping.
       - For `area.width < 49`: render compact 3-letter titles (`Dsp`, `Aud`, `Pwr`, `Inp`, `Net`, `Shr`, `Slt`) with `.padding("", "")` and `"|"` divider (29 cols total) so no tab clips at ultra-narrow widths.
     - **Row counts, row-scoped action dispatch, and tab-switch confirmation cleanup:**
       - `item_count()` on `SettingsTab::Power`: return `1` when `self.snapshot.power_profile.is_none()` (matching the single rendered unavailable row) and `self.available_power_profiles().len().max(1)` when `Some(_)`.
       - `execute_selected_action()`:
         - `SettingsTab::Audio`: toggle mute only when `self.selected_row == 0`; on `selected_row > 0` (`Sink:` / hint row), perform no backend call and set a clear informational `status_message`.
         - `SettingsTab::Input`: apply input config only when `self.selected_row == 0`; on `selected_row > 0`, perform no backend call and set an informational `status_message`.
         - `SettingsTab::Network`: toggle Bluetooth power only when `self.selected_row == 0`; on `selected_row > 0` (`Active SSID`, `WireGuard`, `OpenVPN`), perform no backend call and set an informational `status_message`.
         - `SettingsTab::Power`: when `self.snapshot.power_profile.is_some()`, select the profile at `self.available_power_profiles().get(self.selected_row)` and pass it to `backend.set_power_profile` (updating the row label hint from `[Enter:cycle]` to `[Enter:select]`); when `self.snapshot.power_profile.is_none()`, retry via `self.next_power_profile()`.
       - `switch_tab()`: whenever `self.pending_firewall_confirm` was `true`, clear it to `false` AND update `self.status_message = "Firewall apply cancelled".to_string()` so stale confirmation prompts never linger in the footer.
  2. `components/tycho-control/src/gui.rs` (`BUG-0105`, `BUG-0106`, `BUG-0107`):
     - **Shared always-compiled formatters & exit-code helper:**
       - `pub fn format_output_row_label(name: &str, width: i32, height: i32, vrr_mode: &str, allow_tearing: bool) -> String` formatting `"{name} ({width}x{height}) — VRR: {vrr_mode}, Tearing: {on|off}"`.
       - `pub fn format_audio_summary(audio: &AudioStatusView) -> String` formatting `"{pct}% ({muted|unmuted}) — {sink}"` (preserving `node_description` -> `node_name` -> `"default-sink"`).
       - `pub fn format_power_summary(power: &PowerProfileView) -> String` formatting `"Active: {active} | Available: {available_or_none} (backend: {backend})"`.
       - `pub fn check_gtk_exit_code(code: i32) -> Result<(), ControlError>` returning `Ok(())` for `0` and `Err(ControlError::Ipc(format!("GTK 4 application exited with status {code}")))` for any non-zero exit code.
       - Reuse `format_audio_summary` and `format_power_summary` in both `build_gui_page_summaries` and GTK 4 Audio/Power button update callbacks; reuse `format_output_row_label` in initial Display row construction and in BOTH `Cycle VRR` and `Toggle Tearing` update callbacks (`BUG-0105`).
     - **Non-blocking GTK 4 backend dispatch (`BUG-0107`) & Switch error resync (`BUG-0106`):**
       - Under `#[cfg(feature = "gtk4-ui")]` in `run_gui`:
         - Run initial `backend.snapshot(&config_dir)` and every interactive `ControlBackend` mutation (`set_output_vrr`, `set_output_tearing`, `set_audio_volume`, `toggle_audio_mute`, `set_power_profile`, `apply_input_config`, `set_bluetooth_power`, `set_sharing_mdns`, `apply_sharing_firewall`) off the GTK 4 main thread (worker thread / `gio::spawn_blocking` + main-context callback), disabling the active button or switch while in flight and applying label/state/status updates on the GTK 4 main thread when done. Present the window immediately with `"Loading settings..."` in `status_label` and populate all 7 `Stack` pages once the initial snapshot completes (`status_label` -> `"Ready"`), keeping `StackTransitionType::None`, `transition_duration = 0`, and `SETTINGS_CSS` intact.
         - For `bt_switch` and `mdns_switch`: maintain a `Rc<Cell<bool>>` re-entrancy guard (ignoring `connect_state_set` while guarded). On user toggle, return `glib::Propagation::Stop`, disable the switch, dispatch the backend call off-thread, and on main-thread completion: re-enable the switch; on `Ok(())`, call `switch.set_state(active)` and update `status_label`; on `Err(err)`, set the guard, call `switch.set_active(!active)` and `switch.set_state(!active)`, clear the guard, and set the error `status_label` so `switch.is_active() == switch.state()` holds on both success and failure.
         - Pass `app.run_with_args::<&str>(&[]).value()` through `check_gtk_exit_code(...)` instead of discarding the exit code.

Must still work:
  - Both default (`gtk4-ui`) and `--no-default-features` builds of `components/tycho-control` compile cleanly under `cargo clippy --all-targets -- -D warnings` and pass all unit tests.
  - Zero-animation CSS (`transition: none;`, `animation: none;`), `StackTransitionType::None`, and explicit firewall confirmation guards remain intact in both TUI and GUI.

Drops: none

Tests:
  - `tui_renders_all_tabs_at_narrow_size_and_handles_long_text_and_keys` in `components/tycho-control/src/tui.rs`: asserts header row `y = 1` (extracted strictly from header `chunks[0]`, not the full buffer) contains all 7 full tab titles (`Display`, `Audio`, `Power`, `Input`, `Network`, `Sharing`, `Slots`) at `60x18` and `80x24`, asserts header row `y = 1` contains all 7 compact labels (`Dsp`..`Slt`) at `40x18`, and verifies key dispatch across Display, Audio, Power (row-selected profile), Sharing firewall guard, refresh, and quit.
  - `tui_row_scoped_dispatch_degraded_power_and_firewall_cancel_on_tab_switch` in `components/tycho-control/src/tui.rs`: presses `Enter` on `Network` rows 1–3, `Audio` row 1, and `Input` row 1 asserting zero backend mutations while row 0 of each mutates as expected; verifies degraded `Power` (`power_profile: None`) clamps `selected_row` to `0` (`item_count == 1`); verifies populated `Power` selects the highlighted row (`Down` to `power-saver` -> `set_power_profile("power-saver")`, `Up` to `performance` -> `set_power_profile("performance")`); and verifies switching tabs while `pending_firewall_confirm` is armed clears `pending_firewall_confirm` and replaces the `"Confirm firewall apply"` footer text with a cancelled message.
  - `gui_formatters_and_exit_code_propagation` in `components/tycho-control/src/gui.rs`: asserts `format_output_row_label` updates `Tearing: on`/`off` alongside `vrr_mode`, `format_audio_summary` retains sink description/name, `format_power_summary` retains `Available:` profiles, and `check_gtk_exit_code(0)` is `Ok(())` while `check_gtk_exit_code(1)` is `Err(ControlError::Ipc(_))`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-control && export CARGO_NET_OFFLINE=true && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features) && grep -qE 'pub fn format_output_row_label' components/tycho-control/src/gui.rs && grep -qE 'pub fn check_gtk_exit_code' components/tycho-control/src/gui.rs && grep -qE 'fn tui_row_scoped_dispatch_degraded_power_and_firewall_cancel_on_tab_switch' components/tycho-control/src/tui.rs && grep -qE 'fn gui_formatters_and_exit_code_propagation' components/tycho-control/src/gui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4S: Fix `tycho-slot-launch` Configured `args`/`env` Parsing & Layered `user.d/` Precedence (`BUG-0103`, `BUG-0104`)

* **Recommended Command:** `/goal`
* **Advances:** `BUG-0103`, `BUG-0104`, `FEAT-0022`, `TASK-0008`

```text
[STEP_ID]
STEP 4S: Update `components/tui-suite/bin/tycho-slot-launch` to parse configured `args = [...]` and `[slots.<id>.env]` safely without `eval` or Python and layer `user.d/*.toml` -> user `slots.toml` -> `/etc/tycho/` -> fallback, extending `tycho-tui-suite-verify.sh` and `README.md`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tui-suite/bin/tycho-slot-launch
  - components/tui-suite/bin/tycho-tui-suite-verify.sh
  - components/tui-suite/README.md
READ_ONLY_REFS:
  - components/tui-suite/bin/tycho-slot-launch:1-209
  - components/tui-suite/bin/tycho-tui-suite-verify.sh:1-209
  - components/tui-suite/config/slots.toml
  - components/tycho-control/src/slots.rs:20-39 (SlotSpec TOML layout: command, args, env)
  - components/tycho-control/src/compiler.rs:429-478 (load_effective_slots user.d/*.toml precedence)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER use `eval`, `python`, or `python3` in any shell script. NEVER hardcode `/home/`, `sway`, or `COSMIC` references. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -x components/tui-suite/bin/tycho-slot-launch && test -x components/tui-suite/bin/tycho-tui-suite-verify.sh

[MUTATION_SPEC]
Goal: Make `tycho-slot-launch` honor the full `tycho-control` `SlotSpec` contract (`command`, single/multi-line `args = [...]`, and `[slots.<id>.env]`) and layered `slots.toml` + `user.d/*.toml` precedence so compiled defaults (such as `power_menu` with `--menu`), `slots set ... --arg`, and partial per-user overrides resolve identically to `tycho-control`.

Contract & Behavior:
  1. `components/tui-suite/bin/tycho-slot-launch` (POSIX/Bash + `awk`, zero `eval`, zero `python`/`python3`, executable `0755`):
     - **Layered candidate resolution (`BUG-0104`):**
       - Explicit mode (`--slots-file <PATH>` or `$TYCHO_SLOTS_FILE` set): require `<PATH>` to exist and be readable (exit `2` otherwise). Build the candidate list as `<dirname(PATH)>/user.d/*.toml` in reverse lexicographical order (regular readable files only, when `basename(PATH) == "slots.toml"` and `<dirname(PATH)>/user.d` is a directory) followed by `<PATH>`.
       - Default mode (neither `--slots-file` nor `$TYCHO_SLOTS_FILE` set): build the candidate list in highest-to-lowest precedence (regular readable files only):
         1. `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/user.d/*.toml` (reverse lexicographical order so `90-override.toml` wins over `10-base.toml`, matching `tycho-control::load_effective_slots`)
         2. `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/slots.toml`
         3. `/etc/tycho/user.d/*.toml` (reverse lexicographical order)
         4. `/etc/tycho/slots.toml`
         5. `<script_dir>/../config/slots.toml` (built-in Phase 4 fallback)
       - Resolve `<SLOT_ID>` (and `terminal` independently when `--in-terminal` is passed) across the candidate list in precedence order: the highest-precedence file defining `[slots.<id>]` with a non-empty `command` wins for that slot ID, so a partial `~/.config/tycho/slots.toml` overriding only `[slots.browser]` still resolves `terminal` and unoverridden slots from `/etc/tycho/slots.toml` or fallback.
     - **Configured `args = [...]` and `[slots.<id>.env]` parsing (`BUG-0103`):**
       - Safely parse `[slots.<id>]` in `awk` without `eval` or Python:
         - `command = "..."` (basic TOML double-quoted string with `\"` and `\\` unescaping)
         - `args = [...]` supporting both single-line (`args = ["--menu"]`) and multi-line TOML arrays as emitted by `tycho-control` (`toml::to_string_pretty`), preserving each element verbatim as a separate argv token (including spaces or leading `-`).
         - Optional `[slots.<id>.env]` table (`KEY = "VALUE"`, accepting valid POSIX env names `^[A-Za-z_][A-Za-z0-9_]*$`, unescaping basic string escapes).
       - Construct final argv:
         - Direct: `<slot_cmd> [<slot_args>...] [<extra_args>...]`
         - `--in-terminal`: `<term_cmd> [<term_args>...] -e <slot_cmd> [<slot_args>...] [<extra_args>...]`
       - Environment merging & output:
         - Merge any `terminal` env and `<SLOT_ID>` env (slot env wins on key collision), sorted deterministically by key.
         - Under `--dry-run`: when env entries exist, prefix the printed command with `KEY=VALUE ... `; when env is empty, print exact space-separated argv (preserving existing `--dry-run` output verbatim).
         - Under real execution: verify `command -v "${ARGV[0]}"` (exit `127` if missing) and execute via `exec env KEY=VALUE ... "${ARGV[@]}"` (or `exec "${ARGV[@]}"` when env is empty).
  2. `components/tui-suite/bin/tycho-tui-suite-verify.sh`:
     - Retain all existing checks (files, executable bits, `bash -n`, zero-`eval`/zero-`python`/hygiene, `slots.toml`, Chromium flags/policy, existing `--dry-run` assertions, exit `2` rejections).
     - Add offline self-test cases verifying:
       - Single-line `args = ["--menu"]` (e.g. `power_menu` -> `tycho-power-session --menu`), multi-line `args = [...]`, `--in-terminal` preserving both `terminal` args and slot args, and `[slots.<id>.env]` propagation under `--dry-run`.
       - Partial XDG user overlay (`${XDG_CONFIG_HOME}/tycho/slots.toml` overriding only `[slots.browser]`) resolves `browser` to the override while `system_monitor` and `--in-terminal system_monitor` seamlessly fall back to `rio -e btop`.
       - `user.d/*.toml` drop-ins (`10-base.toml` vs `90-override.toml`) override `slots.toml` in lexicographical order, matching `tycho-control::load_effective_slots`.
       - Real execution against a temporary stub script on `PATH` confirms configured `args` (including an argument with spaces) and `env` reach the launched process verbatim without `eval`.
  3. `components/tui-suite/README.md`:
     - Update the `tycho-slot-launch` precedence list and usage notes to document layered `user.d/*.toml` + `slots.toml` resolution and configured `args` / `[slots.<id>.env]` support.

Must still work:
  - All existing `tycho-tui-suite-verify.sh --self-test` assertions pass verbatim (`rio`, `chromium`, `rio -e btop`, `rio -e bluetui`, `rio -e btop --utf-force`, `ungoogled-chromium`, and all exit `2` rejections).
  - Zero `eval`, zero `python`/`python3`, zero `/home/`/`sway`/`COSMIC` references across `components/tui-suite/`.

Drops: none

Tests:
  - `components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test`: validates files, syntax, hygiene, pinned defaults, Chromium flags/policy, configured `args` (single-line, multi-line, `--in-terminal`), `[slots.<id>.env]`, partial XDG `slots.toml` overlay, `user.d/*.toml` lexicographical precedence, real stub process execution, and exit `2` rejections -> exits `0`.

[POST_GATE]
rktb --path . audit --strict && components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test && grep -qE 'user\.d' components/tui-suite/bin/tycho-slot-launch && grep -qE 'user\.d' components/tui-suite/bin/tycho-tui-suite-verify.sh

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 4T: Implement `components/bar` Core Crate (Compositor IPC, Telemetry Bridge, Layout Formatting & D-Bus SNI Watcher)

* **Recommended Command:** `/goal`
* **Advances:** `FEAT-0002`, `TASK-0001`

```text
[STEP_ID]
STEP 4T: Create the standalone `components/bar` (`tycho-bar`) library crate implementing `BarConfig`, `BarSnapshot`, `tycho-compositor` IPC and subsystem telemetry/quick-action bridge, narrow-width/long-text layout formatting, and built-in D-Bus `org.kde.StatusNotifierWatcher` / SNI tray registry via `zbus`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/bar/Cargo.toml (NEW)
  - components/bar/Cargo.lock (NEW)
  - components/bar/src/lib.rs (NEW)
  - components/bar/src/sni.rs (NEW)
READ_ONLY_REFS:
  - components/tycho-compositor/src/ipc.rs:16-220 (IPC_PROTOCOL_VERSION, IPC_SOCKET_ENV, MAX_IPC_LINE_BYTES, IpcRequest, IpcCommand, IpcResponse, IpcPayload, WorkspaceSummary, CompositorStateSnapshot, IpcEvent)
  - components/audio-media/src/lib.rs:6-40 (AUDIO_CONTRACT_VERSION, AudioTarget, AudioStatus)
  - components/network/src/lib.rs:24-152 (NETWORK_CONTRACT_VERSION, NetworkSnapshot, NetworkLink, BluetoothStatus)
  - components/power-session/src/actions.rs:135-216 (POWER_PROFILE_CONTRACT_VERSION, PowerProfile, PowerProfileStatus)
  - components/power-session/Cargo.toml:1-25 (gtk4 = "0.9", gtk4-layer-shell = "0.5" optional feature convention)
  - components/bar/nebulous.component.toml:1-20 (component metadata and boundary)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` or add any cross-component `path = "../..."` dependency in `components/bar/Cargo.toml`. Do NOT modify `components/tycho-compositor/*`, `components/tycho-control/*`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide a standalone, process-isolated `tycho-bar` library crate that aggregates `tycho-compositor` workspaces/focus, clock, audio, network/Bluetooth, power-profile, and D-Bus `StatusNotifierItem` (SNI) tray state with graceful degradation and deterministic narrow-width formatting, ready for the GTK 4 `gtk4-layer-shell` panel UI in `STEP 4U`.

Contract & Behavior:
  1. `components/bar/Cargo.toml` (standalone crate, zero root workspace, zero path dependencies):
     - Package `name = "tycho-bar"`, `version = "0.1.0"`, `edition = "2021"`, `[lib] name = "tycho_bar" path = "src/lib.rs"`.
     - Features: `default = ["gtk4-ui"]`, `gtk4-ui = ["dep:gtk4", "dep:gtk4-layer-shell"]`.
     - Dependencies (matching offline Cargo cache): `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`, `chrono = "0.4"`, `zbus = "5"`, `gtk4 = { version = "0.9", optional = true }`, `gtk4-layer-shell = { version = "0.5", optional = true }`.
  2. `components/bar/src/lib.rs` (`pub mod sni;`):
     - Public constants: `BAR_CONTRACT_VERSION: u32 = 1`, `IPC_PROTOCOL_VERSION: u32 = 1`, `IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK"`, `MAX_IPC_LINE_BYTES: usize = 65_536`, `MIN_BAR_WIDTH_PX: u32 = 800`, `DEFAULT_BAR_HEIGHT_PX: i32 = 30`, `MIN_BAR_HEIGHT_PX: i32 = 20`, `MAX_BAR_HEIGHT_PX: i32 = 64`.
     - Public `BarError` (`thiserror::Error`): structured variants `Io`, `Json`, `Toml`, `Dbus(String)`, `IpcError { code: String, message: String }`, `FrameTooLarge`, `CommandSpawn { program: String, source: std::io::Error }`, `CommandFailed { command: String, code: Option<i32>, stderr: String }`, `Validation(String)`.
     - Public `BarPosition` (`Top` default, `Bottom`, `#[serde(rename_all = "kebab-case")]`) and `BarConfig` (`#[serde(default)]`, `from_toml_str(&str) -> Result<Self, BarError>`, `load_from_path(&Path) -> Result<Self, BarError>`, `validate(&self) -> Result<(), BarError>`):
       - Fields: `position: BarPosition`, `height_px: i32` (`30`, validated `MIN_BAR_HEIGHT_PX..=MAX_BAR_HEIGHT_PX`), `clock_format: String` (`"%a %b %d  %H:%M"`), `refresh_interval_ms: u64` (`2000`, validated `>= 250`), `audio_ctl_command: String` (`"tycho-audio-ctl"`), `network_ctl_command: String` (`"tycho-network-ctl"`), `power_session_command: String` (`"tycho-power-session"`), `slot_launch_command: String` (`"tycho-slot-launch"`), `control_command: String` (`"tycho-control"`), `show_sni_tray: bool` (`true`), `max_title_chars: usize` (`48`, validated `>= 8`).
     - Public telemetry & snapshot DTOs (`Debug`, `Clone`, `PartialEq`, `Eq`, `Serialize`, `Deserialize`):
       - `WorkspaceItem { pub index: u32, pub active: bool, pub window_count: usize }`
       - `AudioIndicator { pub volume_pct: u16, pub muted: bool, pub node_description: Option<String> }`
       - `NetworkIndicator { pub connected: bool, pub wifi_ssid: Option<String>, pub link_summary: String, pub bluetooth_powered: bool }`
       - `PowerIndicator { pub profile: String }`
       - `BarSnapshot { pub version: u32, pub workspaces: Vec<WorkspaceItem>, pub active_workspace: u32, pub focused_app_id: Option<String>, pub clock_text: String, pub audio: Option<AudioIndicator>, pub network: Option<NetworkIndicator>, pub power: Option<PowerIndicator>, pub tray_items: Vec<sni::SniItemSummary>, pub compositor_connected: bool }`
       - `QuickAction` enum (`Launcher`, `NetworkSettings`, `BluetoothTui`, `AudioMixer`, `SystemMonitor`, `PowerMenu`).
     - Public `BarBackend` trait + `SystemBarBackend`:
       - Methods: `query_compositor(&self) -> Result<(Vec<WorkspaceItem>, u32, Option<String>), BarError>`, `switch_workspace(&self, index: u32) -> Result<(), BarError>`, `query_audio(&self) -> Result<AudioIndicator, BarError>`, `toggle_audio_mute(&self) -> Result<AudioIndicator, BarError>`, `query_network(&self) -> Result<NetworkIndicator, BarError>`, `query_power_profile(&self) -> Result<PowerIndicator, BarError>`, `cycle_power_profile(&self) -> Result<PowerIndicator, BarError>`, `launch_quick_action(&self, action: QuickAction) -> Result<(), BarError>`.
       - `SystemBarBackend` communicates with `TYCHO_COMPOSITOR_SOCK` (or explicit `compositor_socket: Option<PathBuf>`) using newline-delimited version-1 `IpcRequest`/`IpcResponse` (`GetWorkspaces`, `GetState`, `SwitchWorkspace`) with `MAX_IPC_LINE_BYTES` framing enforcement and 2s read/write timeouts; queries `tycho-audio-ctl status` / `toggle-mute`, `tycho-network-ctl status`, `tycho-power-session --profile get` / `cycle`; spawns detached quick actions (`tycho-slot-launch launcher`, `tycho-control gui`, `tycho-slot-launch --in-terminal bluetooth`, `tycho-slot-launch --in-terminal mixer`, `tycho-slot-launch --in-terminal system_monitor`, `tycho-power-session --menu`).
       - Public `collect_bar_snapshot<B: BarBackend>(backend: &B, config: &BarConfig, tray_items: Vec<sni::SniItemSummary>, clock_text: String) -> BarSnapshot`: degrades any failing subsystem independently (`compositor_connected = false`, `audio = None`, `network = None`, `power = None`) without failing snapshot collection.
     - Public layout & narrow-width/long-text formatting helpers:
       - `truncate_label(text: &str, max_chars: usize) -> String` (Unicode scalar safe; appends `"..."` when truncated and `max_chars >= 4`, strips ASCII control characters).
       - `BarRenderedLabels { pub workspaces_summary: String, pub focused_title: String, pub clock: String, pub network: String, pub audio: String, pub power: String, pub tray_summary: String }`
       - `format_bar_summary(snapshot: &BarSnapshot, width_px: u32, max_title_chars: usize) -> BarRenderedLabels`: at narrow widths (`<= MIN_BAR_WIDTH_PX`, `800px`), caps `focused_title` to at most `18` chars and compacts `network` SSID to at most `12` chars and short `power` label (`"Perf"`/`"Bal"`/`"Save"`), while at wider widths uses full `max_title_chars` and descriptive labels (`"Performance"`/`"Balanced"`/`"Power Saver"`). Offline subsystems render deterministic non-empty fallbacks (`"Net: --"`, `"Vol: --"`, `"Pwr: --"`).
  3. `components/bar/src/sni.rs` (built-in D-Bus `StatusNotifierWatcher` & SNI tray state per D4):
     - Public `SniStatus` (`Passive`, `Active`, `NeedsAttention`, `#[serde(rename_all = "snake_case")]`) and `SniItemSummary { pub service: String, pub object_path: String, pub id: String, pub title: String, pub icon_name: String, pub status: SniStatus }`.
     - Public `SniState` (deterministic pure-Rust registry):
       - `register_item(&mut self, sender: &str, service_or_path: &str) -> Result<SniItemSummary, BarError>`: supports both SNI registration conventions — bus name (`"org.example.Tray"` -> `object_path = "/StatusNotifierItem"`) and object path (`"/StatusNotifierItem"` or `"/org/ayatana/NotificationItem/app"` -> `service = sender`); rejects empty strings, control chars, or missing sender when object-path form is used; deduplicates by `(service, object_path)`.
       - `unregister_item(&mut self, key: &str) -> bool`, `remove_by_owner(&mut self, bus_name: &str) -> usize`.
       - `register_host(&mut self, host_service: &str) -> Result<bool, BarError>`, `is_host_registered(&self) -> bool`, `protocol_version(&self) -> i32` (returns `0`), `registered_items(&self) -> Vec<String>` (sorted deterministic `"<service><object_path>"`), `update_metadata(&mut self, service: &str, object_path: &str, id: String, title: String, icon_name: String, status: SniStatus) -> bool`, `snapshot_items(&self) -> Vec<SniItemSummary>`.
     - Public `StatusNotifierWatcherDbus` implementing `#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]` (methods `register_status_notifier_item`, `register_status_notifier_host`; properties `registered_status_notifier_items`, `is_status_notifier_host_registered`, `protocol_version`; signals `status_notifier_item_registered`, `status_notifier_item_unregistered`, `status_notifier_host_registered`) and `spawn_sni_watcher` helper starting the D-Bus service on a background thread (returning `Err(BarError::Dbus(_))` cleanly if no session bus is available).

Must still work:
  - `rktb --path . audit --strict` remains green with zero `[ERROR]` and zero `[WARN] HierarchyDrift`.
  - No root `Cargo.toml` exists and `components/bar` compiles cleanly both with default features (`gtk4-ui`) and `--no-default-features`.

Drops: none

Tests:
  - `bar_snapshot_graceful_degradation_and_ipc_round_trip`: binds a real temporary `UnixListener` serving `GetWorkspaces`, `GetState`, and `SwitchWorkspace` frames matching `tycho-compositor`, verifies `SystemBarBackend::query_compositor` and `switch_workspace`, and verifies `collect_bar_snapshot` degrades offline audio/network/power cleanly while retaining compositor workspaces and SNI items -> assertions pass.
  - `bar_narrow_width_and_long_text_formatting`: runs `format_bar_summary` with a 120-char `focused_app_id`, 80-char SSID, and 9 workspaces at `width_px = 800` (`MIN_BAR_WIDTH_PX`) and `2560` -> verifies bounded ellipsis truncation (`<= 18` chars for title and compact indicators at `800px`) and full formatting at `2560px`, plus offline fallback labels.
  - `sni_registry_register_dedup_metadata_and_owner_cleanup`: tests bus-name (`"org.example.App"`) and object-path (`"/org/ayatana/NotificationItem/example"`) registrations, invalid input rejection, duplicate suppression, host registration, metadata updates, and `remove_by_owner` cleanup -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/bar && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features) && grep -qE 'fn bar_snapshot_graceful_degradation_and_ipc_round_trip' components/bar/src/lib.rs && grep -qE 'fn bar_narrow_width_and_long_text_formatting' components/bar/src/lib.rs && grep -qE 'fn sni_registry_register_dedup_metadata_and_owner_cleanup' components/bar/src/sni.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4U: Add `components/bar` GTK 4 `gtk4-layer-shell` Panel UI, `tycho-bar` CLI & README

* **Recommended Command:** `/boost`
* **Advances:** `FEAT-0002`, `TASK-0001`

```text
[STEP_ID]
STEP 4U: Implement the GTK 4 + `gtk4-layer-shell` status bar UI, `tycho-bar` CLI (`--status`, `--dry-run`, `--position`, `--height`, `--config`, `--socket`), and `components/bar/README.md` with zero animations and non-blocking async telemetry refresh.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/bar/Cargo.toml
  - components/bar/Cargo.lock
  - components/bar/src/lib.rs
  - components/bar/src/ui.rs (NEW)
  - components/bar/src/main.rs (NEW)
  - components/bar/README.md (NEW)
READ_ONLY_REFS:
  - components/bar/src/lib.rs:1-400 (BarConfig, BarSnapshot, BarBackend, SystemBarBackend, QuickAction, format_bar_summary, MIN_BAR_WIDTH_PX)
  - components/bar/src/sni.rs:1-300 (SniState, SniItemSummary, spawn_sni_watcher)
  - components/power-session/src/ui.rs:1-492 (GTK 4 + gtk4-layer-shell 0.9/0.5 initialization, zero-animation CSS, feature gating)
  - components/tycho-control/src/gui.rs:280-360 (non-blocking gio::spawn_blocking worker pattern and JoinError recovery)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER block the GTK 4 main thread with synchronous subprocess or socket I/O inside signal handlers. NEVER hardcode `/home/`, `sway`, or `COSMIC` references. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/bar/Cargo.toml && test -f components/bar/src/lib.rs && test -f components/bar/src/sni.rs

[MUTATION_SPEC]
Goal: Complete `components/bar` (`tycho-bar`) as a runnable GTK 4 `gtk4-layer-shell` status bar with live workspace switching, clock, SNI tray, quick-access controls (Network/`bluetui`, Audio, Power Profiles, `btop`, `tycho-control`, Power Menu), zero animations, and headless `--status`/`--dry-run` inspection modes.

Contract & Behavior:
  1. `components/bar/Cargo.toml` & `components/bar/src/lib.rs`:
     - Add `[[bin]] name = "tycho-bar" path = "src/main.rs"` to `components/bar/Cargo.toml` and expose `pub mod ui;` in `components/bar/src/lib.rs`.
  2. `components/bar/src/ui.rs`:
     - Public constants: `BAR_NAMESPACE: &str = "tycho-bar"`, `BAR_CSS: &str` (explicit `transition: none;` and `animation: none;` on all bar widgets, dark `#181a1f` surface, crisp `.workspace-btn.active` highlight, `.status-muted` / `.status-alert` states, zero `sway`/`cosmic` references).
     - Public toolkit-independent helpers (compiled under both default and `--no-default-features`):
       - `compute_bar_anchors(position: BarPosition) -> (&'static str, &'static str)` (returns `("top", "left|right|top")` or `("bottom", "left|right|bottom")`).
       - `format_bar_dry_run_summary(config: &BarConfig, snapshot: &BarSnapshot, compositor_socket: Option<&Path>) -> String`: prints namespace, layer (`top`), anchors, `exclusive_zone: auto`, height, compositor socket, narrow (`800px`) and wide (`1920px`) rendered labels, SNI tray count, and quick-action bindings.
     - Public `run_bar_ui(config: BarConfig, compositor_socket: Option<PathBuf>) -> Result<(), BarError>`:
       - Under `#[cfg(feature = "gtk4-ui")]`: initializes GTK 4, disables GTK animations (`settings.set_gtk_enable_animations(false)`), loads `BAR_CSS`, configures `gtk4::Window` with `init_layer_shell()`, `Layer::Top`, `namespace = BAR_NAMESPACE`, `Edge::Left | Edge::Right` + `Edge::Top` or `Edge::Bottom`, `auto_exclusive_zone_enable()`, `KeyboardMode::None`, `height_request = config.height_px`.
       - Builds top-down `gtk4::CenterBox` (`.tycho-bar-root`):
         - Start (`gtk4::Box` `.bar-left`): Apps launcher button (`QuickAction::Launcher`), dynamic workspace pill buttons (`1..=N`, clicking invokes `SwitchWorkspace` via non-blocking `gio::spawn_blocking`), and focused window/app label (`EllipsizeMode::End`, bounded `max_width_chars`).
         - Center (`gtk4::Label` `.bar-clock`): live local clock formatted via `chrono::Local::now().format(&config.clock_format)`.
         - End (`gtk4::Box` `.bar-right`): SNI tray icon container (updated from `SniState` when `config.show_sni_tray` is true) + quick-access controls: Network button (`QuickAction::NetworkSettings`), Bluetooth button (`QuickAction::BluetoothTui`), Audio mute toggle button (runs `toggle_audio_mute` off the main thread with in-flight guard and re-enables on both `Ok` and worker `Err`) + Mixer button (`QuickAction::AudioMixer`), Power Profile cycle button (runs `cycle_power_profile` off the main thread with in-flight guard and `Err` recovery), Monitor button (`QuickAction::SystemMonitor`), and Power Menu button (`QuickAction::PowerMenu`).
       - Starts `spawn_sni_watcher` (logging warning on D-Bus unavailability without aborting the bar), starts background `TYCHO_COMPOSITOR_SOCK` `SubscribeEvents` listener thread (reconnecting with bounded backoff and scheduling refresh on `WorkspaceChanged`/`FocusChanged`/`OutputsChanged`), and schedules periodic non-blocking telemetry refresh via `glib::timeout_add_local` + `gio::spawn_blocking`.
       - Under `#[cfg(not(feature = "gtk4-ui"))]`: returns `Err(BarError::Validation("gtk4-ui feature is disabled".to_owned()))`.
  3. `components/bar/src/main.rs`:
     - CLI options: `--position <top|bottom>`, `--height <PX>`, `--config <PATH>`, `--socket <PATH>`, `--status` (prints `BarSnapshot` JSON to stdout and exits `0`), `--dry-run` (prints `format_bar_dry_run_summary` to stdout and exits `0`), `-h`/`--help` (prints usage and exits `0`).
     - Rejects unknown flags, missing option values, invalid `--position`, or out-of-range `--height` with non-zero exit code and stderr diagnostic.
     - Propagates errors from `run_bar_ui` / config load as non-zero exit code.
  4. `components/bar/README.md`:
     - Concise documentation covering responsibility, zero-animation GTK 4 `gtk4-layer-shell` contract, `tycho-compositor` IPC + D-Bus `org.kde.StatusNotifierWatcher` + quick-access slot bindings, CLI usage (`--status`, `--dry-run`, `--position`), standalone non-workspace isolation, and out-of-scope boundaries.

Must still work:
  - All `STEP 4T` tests in `src/lib.rs` and `src/sni.rs` continue to pass under both default (`gtk4-ui`) and `--no-default-features` builds.
  - `rktb --path . audit --strict` remains green with zero `[ERROR]` and zero `[WARN] HierarchyDrift`.

Drops: none

Tests:
  - `bar_ui_layout_css_and_dry_run_summary`: verifies `BAR_CSS` contains `transition: none` and `animation: none` and zero `sway`/`cosmic` strings, verifies `compute_bar_anchors` for `Top` and `Bottom`, and verifies `format_bar_dry_run_summary` includes narrow (`800px`) truncated output for a long focused title and all quick-action bindings -> assertions pass.
  - `bar_cli_parses_flags_and_rejects_invalid_options`: exercises CLI parser with `--status`, `--dry-run`, `--position bottom --height 32 --socket /tmp/tycho.sock`, `--help`, and rejects `--position left`, `--height 5`, and unknown flags -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/bar && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet -- --dry-run >/dev/null && cargo run --quiet -- --status >/dev/null) && test -f components/bar/README.md && grep -qE 'fn bar_ui_layout_css_and_dry_run_summary' components/bar/src/ui.rs && grep -qE 'fn bar_cli_parses_flags_and_rejects_invalid_options' components/bar/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4V: Implement `components/launcher` Core Crate (XDG `.desktop` Parser, `$XDG_CURRENT_DESKTOP`, Spotlight Search, Slot Loader & Toggle Socket)

* **Recommended Command:** `/goal`
* **Advances:** `FEAT-0011`, `TASK-0004`

```text
[STEP_ID]
STEP 4V: Create the standalone `components/launcher` (`tycho-launcher`) library crate porting `sway-apps-menu`'s XDG `.desktop` parser and Spotlight search to `$XDG_CURRENT_DESKTOP` (`Tycho`), layered `slots.toml`/`user.d/` slot lookup, Tycho-native builtin actions, and a hardened `0o600` Unix toggle socket.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/launcher/Cargo.toml (NEW)
  - components/launcher/Cargo.lock (NEW)
  - components/launcher/src/lib.rs (NEW)
  - components/launcher/src/desktop.rs (NEW)
  - components/launcher/src/spotlight.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:136-146 (D6 sway-apps-menu GTK 3 -> GTK 4 adaptation map)
  - components/power-session/src/lib.rs:157-261 (ToggleGuard and 0o600 symlink_metadata acquire_or_toggle contract)
  - components/tycho-control/src/slots.rs:11-189 (canonical SlotRegistry defaults and SlotSpec schema)
  - components/tui-suite/config/slots.toml:1-65 (default slots.toml structure)
  - components/launcher/nebulous.component.toml:1-18 (component metadata and boundary)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` or add any cross-component `path = "../..."` dependency in `components/launcher/Cargo.toml`. NEVER hardcode personal paths (`/home/...`), `swaymsg`, `waybar`, `foot`, `OnlyShowIn=sway`, or `COSMIC` IDs. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide a standalone, process-isolated `tycho-launcher` library crate implementing XDG `.desktop` discovery with `$XDG_CURRENT_DESKTOP` filtering, XDG `Exec` field-code stripping and `Terminal=true` slot wrapping, ranked Spotlight search (`App`/`Action`/`Run`), Tycho-native slot-backed builtin actions, and a hardened `0o600` single-instance toggle socket.

Contract & Behavior:
  1. `components/launcher/Cargo.toml` (standalone crate, zero root workspace, zero path dependencies):
     - Package `name = "tycho-launcher"`, `version = "0.1.0"`, `edition = "2021"`, `[lib] name = "tycho_launcher" path = "src/lib.rs"`.
     - Features: `default = ["gtk4-ui"]`, `gtk4-ui = ["dep:gtk4", "dep:gtk4-layer-shell"]`.
     - Dependencies: `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`, `gtk4 = { version = "0.9", optional = true }`, `gtk4-layer-shell = { version = "0.5", optional = true }`.
  2. `components/launcher/src/lib.rs` (`pub mod desktop; pub mod spotlight;`):
     - Public constants: `LAUNCHER_CONTRACT_VERSION: u32 = 1`, `DEFAULT_DESKTOP_NAME: &str = "Tycho"`.
     - Public `LauncherError` (`thiserror::Error`): `Io`, `Toml`, `Json`, `NotASocket(PathBuf)`, `EmptyCommand`, `CommandSpawn { program: String, source: std::io::Error }`, `Validation(String)`.
     - Public `LauncherConfig` (`#[serde(default)]`, `from_toml_str`, `load_from_path`):
       - `pinned_ids: Vec<String>` (default `["chromium.desktop", "rio.desktop", "tycho-control.desktop"]`), `max_spotlight_results: usize` (`14`), `menu_width_px: i32` (`600`), `menu_height_px: i32` (`560`), `spotlight_width_px: i32` (`620`), `spotlight_max_height_px: i32` (`420`).
     - Public layered slot loader (`SlotCommand { pub command: String, pub args: Vec<String>, pub env: BTreeMap<String, String> }`, `LoadedSlots`, `load_slots_from_dirs(user_config_dir: Option<&Path>, system_config_dir: Option<&Path>) -> LoadedSlots`):
       - Seeds canonical Tycho defaults (`terminal`=`rio`, `browser`=`chromium`, `file_manager`=`yazi`, `system_monitor`=`btop`, `bluetooth`=`bluetui`, `mixer`=`wiremix`, `power_menu`=`tycho-power-session --menu`, `lock`=`tycho-lock`, `control`=`tycho-control`).
       - Layers `<system_config_dir>/slots.toml`, `<system_config_dir>/user.d/*.toml`, `<user_config_dir>/slots.toml`, `<user_config_dir>/user.d/*.toml` (lexicographical order within `user.d/`, later overrides earlier, matching `tycho-control::load_effective_slots`). Missing or unreadable optional files are skipped gracefully.
     - Public hardened `0o600` single-instance `ToggleGuard` + `acquire_or_toggle<F: Fn() + Send + 'static>(socket_path: &Path, on_toggle: F) -> Result<Option<ToggleGuard>, LauncherError>`:
       - Inspects via `fs::symlink_metadata`, refuses regular files/directories/symlinks (`Err(LauncherError::NotASocket(_))`), signals `"toggle\n"` to an active listener (`Ok(None)`), unlinks only verified stale sockets on `ConnectionRefused`, and binds with `0o600` permissions.
     - Public `LaunchPlan { pub program: String, pub args: Vec<String>, pub env: BTreeMap<String, String>, pub working_dir: Option<PathBuf> }`, `parse_exec_tokens(exec: &str) -> Vec<String>`, `build_desktop_launch_plan(entry: &desktop::DesktopEntry, slots: &LoadedSlots) -> Result<LaunchPlan, LauncherError>`, `CommandLauncher` trait + `SystemCommandLauncher`:
       - Parses Desktop Entry `Exec` quotes/escapes without shell `eval`, strips field codes (`%f`, `%F`, `%u`, `%U`, `%d`, `%D`, `%n`, `%N`, `%i`, `%c`, `%k`, `%v`, `%m`; unescapes `%%` to `%`), and when `entry.terminal` is `true` wraps argv via the resolved `terminal` slot (`<terminal.command> [terminal.args...] -e <argv...>`, merging `terminal.env`).
       - `SystemCommandLauncher` spawns detached processes with null stdio (or `/bin/sh -c <cmd>` strictly for explicit `SpotlightItem::ShellCmd`).
  3. `components/launcher/src/desktop.rs`:
     - Public `Category` enum (`All`, `Pinned`, `Development`, `Internet`, `Media`, `Games`, `Office`, `System`, `Other`) with `SIDEBAR_ORDER`, `label(self) -> &'static str`, `icon_name(self) -> &'static str`.
     - Public `DesktopEntry { pub id: String, pub path: PathBuf, pub name: String, pub comment: String, pub icon: String, pub exec: String, pub working_dir: Option<PathBuf>, pub terminal: bool, pub categories: Vec<String>, pub keywords: Vec<String> }` (`Serialize`, `Deserialize`).
     - Public `current_desktop_names(raw: Option<&str>) -> Vec<String>`: splits `XDG_CURRENT_DESKTOP` on `':'`, trimming non-empty names; defaults to `vec!["Tycho".to_owned()]` when unset or empty.
     - Public `parse_desktop_str(content: &str, id: String, path: PathBuf, active_desktops: &[String]) -> Option<DesktopEntry>` and `parse_desktop_file(path: &Path, active_desktops: &[String]) -> Option<DesktopEntry>`:
       - Parses `[Desktop Entry]` (`Type`, `Name`, `Comment`/`GenericName`, `Icon`, `Exec`, `Path`, `Terminal`, `NoDisplay`, `Hidden`, `OnlyShowIn`, `NotShowIn`, `Categories`, `Keywords`).
       - Filters `OnlyShowIn` / `NotShowIn` case-insensitively against `active_desktops` (ZERO hardcoded `sway`/`wlroots` filter).
     - Public `desktop_search_dirs() -> Vec<PathBuf>` (honoring `XDG_DATA_HOME` and `XDG_DATA_DIRS` with standard XDG/Flatpak fallbacks) and `load_desktop_entries_from_dirs(dirs: &[PathBuf], active_desktops: &[String]) -> Vec<DesktopEntry>`:
       - Higher-priority directories shadow lower-priority entries with the same filename `id` — including when the higher-priority file marks `Hidden=true` or `NoDisplay=true`. Results are sorted case-insensitively by `name` then `id`.
     - `DesktopEntry::matches_category(&self, cat: Category, pinned_ids: &[String]) -> bool` and `matches_query(&self, query: &str) -> bool`.
  4. `components/launcher/src/spotlight.rs`:
     - Public `SpotlightKind` (`App`, `Action`, `Run`, `badge(&self) -> &'static str`), `SpotlightAction { pub name: String, pub comment: String, pub icon: String, pub keywords: Vec<String>, pub program: String, pub args: Vec<String>, pub env: BTreeMap<String, String> }`, `SpotlightItem` (`App(DesktopEntry)`, `Action(SpotlightAction)`, `ShellCmd(String)`) with `title()`, `subtitle()`, `icon()`, `kind()`.
     - Public `builtin_actions(slots: &LoadedSlots) -> Vec<SpotlightItem>`: builds Tycho-native actions strictly from `slots` (`System Settings` -> `tycho-control gui`, `Control Deck (TUI)` -> terminal + `tycho-control tui`, `Terminal` -> `terminal` slot, `Web Browser` -> `browser` slot, `File Manager` -> terminal + `file_manager` slot, `System Monitor` -> terminal + `system_monitor` slot, `Bluetooth` -> terminal + `bluetooth` slot, `Power Menu` -> `power_menu` slot, `Lock Screen` -> `lock` slot). Zero hardcoded personal paths or sway commands.
     - Public `search_spotlight(apps: &[DesktopEntry], actions: &[SpotlightItem], pinned_ids: &[String], raw_query: &str, max_results: usize) -> Vec<SpotlightItem>`: supports `> <cmd>` Run prefix, empty-query defaults (up to 5 pinned apps + 3 builtin actions truncated to `max_results`), and deterministic 0..=4 match ranking (exact < prefix < word-prefix < substring < comment/keyword/id; alphabetical tie-break).

Must still work:
  - `rktb --path . audit --strict` remains green with zero `[ERROR]` and zero `[WARN] HierarchyDrift`.
  - No root `Cargo.toml` exists and `components/launcher` compiles cleanly under both default (`gtk4-ui`) and `--no-default-features`.

Drops: none

Tests:
  - `desktop_parser_honors_xdg_current_desktop_and_shadowing`: creates temporary high- and low-priority `.desktop` dirs verifying `OnlyShowIn=Tycho`, `NotShowIn=Tycho`, `OnlyShowIn=GNOME` exclusion, `NoDisplay=true` shadowing a lower-priority entry with the same `id`, XDG `Exec` field-code stripping (`%U`, `%%`), and `Terminal=true` wrapping with configured `terminal` slot -> assertions pass.
  - `spotlight_ranking_run_prefix_and_tycho_builtin_actions`: verifies prefix > word > substring ranking, `> echo hello` returning `SpotlightKind::Run`, empty-query pinned+action defaults, and asserts no `builtin_actions` program/arg/comment contains `swaymsg`, `waybar`, `foot`, or `/home/` -> assertions pass.
  - `launcher_toggle_socket_and_layered_slots_resolution`: verifies `0o600` socket permissions, running-instance toggle signal, refusal of regular files and symlinks (`NotASocket`), and `system -> user -> user.d/*.toml` slot precedence -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/launcher && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features) && grep -qE 'fn desktop_parser_honors_xdg_current_desktop_and_shadowing' components/launcher/src/desktop.rs && grep -qE 'fn spotlight_ranking_run_prefix_and_tycho_builtin_actions' components/launcher/src/spotlight.rs && grep -qE 'fn launcher_toggle_socket_and_layered_slots_resolution' components/launcher/src/lib.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4W: Add `components/launcher` GTK 4 `gtk4-layer-shell` App Menu & `--spotlight` UI, `tycho-launcher` CLI & README

* **Recommended Command:** `/boost`
* **Advances:** `FEAT-0011`, `TASK-0004`

```text
[STEP_ID]
STEP 4W: Implement the GTK 4 + `gtk4-layer-shell` App Menu and `--spotlight` launcher UI (ported from `sway-apps-menu` with zero animations and deferred post-dismissal launch), `tycho-launcher` CLI, and `components/launcher/README.md`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/launcher/Cargo.toml
  - components/launcher/Cargo.lock
  - components/launcher/src/lib.rs
  - components/launcher/src/ui.rs (NEW)
  - components/launcher/src/main.rs (NEW)
  - components/launcher/README.md (NEW)
READ_ONLY_REFS:
  - components/launcher/src/lib.rs:1-400 (LauncherConfig, LoadedSlots, ToggleGuard, acquire_or_toggle, LaunchPlan, build_desktop_launch_plan, CommandLauncher)
  - components/launcher/src/desktop.rs:1-300 (Category, DesktopEntry, current_desktop_names, load_desktop_entries_from_dirs)
  - components/launcher/src/spotlight.rs:1-300 (SpotlightItem, SpotlightKind, builtin_actions, search_spotlight)
  - components/power-session/src/ui.rs:209-492 (GTK 4 + gtk4-layer-shell 0.9/0.5 single-instance toggle, focus-out grace, GMainContext drain + display.sync() deferred execution)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER spawn launched apps while holding `KeyboardMode::Exclusive` (always close window, drain main context + sync display, drop `ToggleGuard`, then spawn). NEVER hardcode `/home/`, `sway`, or `COSMIC` references. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/launcher/Cargo.toml && test -f components/launcher/src/desktop.rs && test -f components/launcher/src/spotlight.rs

[MUTATION_SPEC]
Goal: Complete `components/launcher` (`tycho-launcher`) as a runnable GTK 4 `gtk4-layer-shell` categorized App Menu and `--spotlight` App/Action/Run launcher with zero animations, single-instance toggle sockets, deferred post-dismissal launching, and headless CLI inspection modes.

Contract & Behavior:
  1. `components/launcher/Cargo.toml` & `components/launcher/src/lib.rs`:
     - Add `[[bin]] name = "tycho-launcher" path = "src/main.rs"` to `components/launcher/Cargo.toml` and expose `pub mod ui;` in `components/launcher/src/lib.rs`.
  2. `components/launcher/src/ui.rs`:
     - Public constants: `APP_MENU_NAMESPACE: &str = "tycho-launcher"`, `SPOTLIGHT_NAMESPACE: &str = "tycho-spotlight"`, `MIN_MENU_WIDTH_PX: i32 = 600`, `MIN_MENU_HEIGHT_PX: i32 = 560`, `MIN_SPOTLIGHT_WIDTH_PX: i32 = 620`, `FOCUS_OUT_GRACE_MS: u64 = 200`, `LAUNCHER_CSS: &str` (explicit `transition: none;` and `animation: none;`, dark surface `#181a1f`, `.category-sidebar`, `.spotlight-frame`, `.spotlight-badge`, zero `sway`/`cosmic` references).
     - Public toolkit-independent UI state & key/layout helpers (compiled under both default and `--no-default-features`):
       - `LauncherMode` (`AppMenu`, `Spotlight`), `LauncherKey` (`Escape`, `Return`, `Up`, `Down`, `CtrlF`, `Slash`, `Other`), `LauncherDisposition` (`Close`, `ActivateSelected`, `MoveNext`, `MovePrev`, `FocusSearch`, `PassThrough`).
       - `handle_launcher_key(key: LauncherKey, search_focused: bool) -> LauncherDisposition`: `Escape` -> `Close`, `Return` -> `ActivateSelected`, `Up` -> `MovePrev`, `Down` -> `MoveNext`, `CtrlF` -> `FocusSearch`, `Slash` -> `FocusSearch` when `!search_focused` else `PassThrough`, `Other` -> `PassThrough`.
       - `should_close_on_focus_loss(elapsed: Duration) -> bool` (strictly `elapsed > Duration::from_millis(FOCUS_OUT_GRACE_MS)`).
       - `AppMenuState` (`new(entries: Vec<DesktopEntry>)`, `set_category`, `set_query`, `move_selection(delta: isize, pinned_ids: &[String])`, `filtered_entries<'a>(&'a self, pinned_ids: &[String]) -> Vec<&'a DesktopEntry>`, `selected_entry<'a>(&'a self, pinned_ids: &[String]) -> Option<&'a DesktopEntry>`).
       - `truncate_entry_text(text: &str, max_chars: usize) -> String` (Unicode-safe truncation with `"..."` when `max_chars >= 4`, strips ASCII control chars).
       - `default_toggle_socket_path(mode: LauncherMode) -> PathBuf` (`$XDG_RUNTIME_DIR/tycho-launcher.sock` for `AppMenu`, `$XDG_RUNTIME_DIR/tycho-spotlight.sock` for `Spotlight`, safe temp fallback when unset).
       - `format_launcher_dry_run_summary(mode: LauncherMode, config: &LauncherConfig, slots: &LoadedSlots, toggle_socket: &Path, entries_count: usize) -> String`.
       - `run_deferred_selection<L: CommandLauncher>(selected: Option<LaunchPlan>, launcher: &L) -> Result<(), LauncherError>`.
     - Public GTK 4 entry points (`run_app_menu`, `run_spotlight`):
       - Under `#[cfg(feature = "gtk4-ui")]`:
         - Acquire `ToggleGuard` first (`acquire_or_toggle`); if another instance is active, exit `Ok(())` cleanly.
         - Initialize GTK 4, disable animations (`settings.set_gtk_enable_animations(false)`), load `LAUNCHER_CSS`.
         - `run_app_menu`: `Layer::Top`, `namespace = APP_MENU_NAMESPACE`, `Edge::Top | Edge::Left`, margins `(4, 4)`, `KeyboardMode::Exclusive`, `default_size(config.menu_width_px.max(MIN_MENU_WIDTH_PX), config.menu_height_px.max(MIN_MENU_HEIGHT_PX))`. Top-down container tree: Root `Box(Vertical)` -> Header (`SearchEntry`) -> `Separator` -> Body `Box(Horizontal)` (Left category sidebar `width_request(198)` + Right `ScrolledWindow` -> `ListBox` with `EllipsizeMode::End` + bounded `max_width_chars`) -> Footer `Box(Horizontal)` (quick buttons wired to `tycho-control gui`, `terminal` slot, and `power_menu` slot).
         - `run_spotlight`: `Layer::Top`, `namespace = SPOTLIGHT_NAMESPACE`, `Edge::Top` (horizontally centered), top margin `96`, `KeyboardMode::Exclusive`, width `config.spotlight_width_px.max(MIN_SPOTLIGHT_WIDTH_PX)`, `ScrolledWindow` max height `config.spotlight_max_height_px`, live ranked `search_spotlight` rows with `SpotlightKind::badge()` pill and ellipsized title/subtitle.
         - Both modes close cleanly on `Escape`, focus loss after `FOCUS_OUT_GRACE_MS`, toggle socket signal, or row activation; drain `GMainContext`, call `display.sync()`, drop `window` and `ToggleGuard`, and ONLY THEN execute the deferred `LaunchPlan` (or print `[dry-run]` when `dry_run` is true).
       - Under `#[cfg(not(feature = "gtk4-ui"))]`: return `Err(LauncherError::Validation("gtk4-ui feature is disabled".to_owned()))`.
  3. `components/launcher/src/main.rs`:
     - CLI options: `--spotlight`, `--config <PATH>`, `--slots-dir <PATH>`, `--toggle-socket <PATH>`, `--list-apps` (prints JSON array of discovered `DesktopEntry` records), `--search <QUERY>` (prints JSON array of ranked `SpotlightItem` results), `--dry-run` (prints `format_launcher_dry_run_summary`), `-h`/`--help`.
     - Rejects unknown flags and missing flag arguments with non-zero exit code.
  4. `components/launcher/README.md`:
     - Concise documentation covering the GTK 4 `sway-apps-menu` port (`App Menu` + `--spotlight`), `$XDG_CURRENT_DESKTOP` filtering, `slots.toml`/`user.d/` slot integration, `0o600` toggle sockets, deferred post-dismissal launch, zero animations, CLI flags, and standalone isolation.

Must still work:
  - All `STEP 4V` tests in `src/lib.rs`, `src/desktop.rs`, and `src/spotlight.rs` continue to pass under both default (`gtk4-ui`) and `--no-default-features` builds.
  - `rktb --path . audit --strict` remains green with zero `[ERROR]` and zero `[WARN] HierarchyDrift`.

Drops: none

Tests:
  - `launcher_ui_key_dispatch_long_text_and_dry_run_summary`: verifies `AppMenuState` category/query filtering & wrapped selection bounds, `handle_launcher_key` (including `Slash` unfocused vs focused), `should_close_on_focus_loss` boundary at `200ms`, `LAUNCHER_CSS` zero-animation check, long title/comment truncation at narrow `600px`/`620px` sizes, `run_deferred_selection` mock invocation, and `format_launcher_dry_run_summary` for both `AppMenu` and `Spotlight` -> assertions pass.
  - `launcher_cli_parses_modes_and_rejects_unknown_flags`: tests `--spotlight`, `--list-apps`, `--search "> echo hi"`, `--dry-run`, `--help`, and rejects unknown flags and missing `--search` value -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/launcher && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet -- --dry-run >/dev/null && cargo run --quiet -- --spotlight --dry-run >/dev/null && cargo run --quiet -- --search "> echo test" >/dev/null) && test -f components/launcher/README.md && grep -qE 'fn launcher_ui_key_dispatch_long_text_and_dry_run_summary' components/launcher/src/ui.rs && grep -qE 'fn launcher_cli_parses_modes_and_rejects_unknown_flags' components/launcher/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4X: Implement `components/notifications` Standalone D-Bus `org.freedesktop.Notifications` + GTK 4 Layer-Shell Daemon

* **Recommended Command:** `/boost`
* **Advances:** `FEAT-0013`

```text
[STEP_ID]
STEP 4X: Implement standalone `components/notifications` (`tycho-notifications`) providing a full D-Bus `org.freedesktop.Notifications` server via `zbus`, urgency/replacement/expiration/DND state management, hardened `0o600` control socket, zero-animation GTK 4 `gtk4-layer-shell` stack UI, CLI, and updated README.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/notifications/Cargo.toml (NEW)
  - components/notifications/Cargo.lock (NEW)
  - components/notifications/src/lib.rs (NEW)
  - components/notifications/src/ui.rs (NEW)
  - components/notifications/src/main.rs (NEW)
  - components/notifications/README.md
READ_ONLY_REFS:
  - components/notifications/README.md:1-28 (component responsibilities, D-Bus interface, out-of-scope OSD boundary)
  - components/power-session/src/lib.rs:157-261 (0o600 Unix domain socket validation pattern)
  - components/power-session/Cargo.toml:1-25 (gtk4 = "0.9", gtk4-layer-shell = "0.5" optional feature convention)
  - components/notifications/nebulous.component.toml:1-19 (component metadata and boundary)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` or add any cross-component `path = "../..."` dependency in `components/notifications/Cargo.toml`. NEVER handle hardware OSD (volume/brightness/Caps Lock) inside `notifications`. NEVER hardcode `/home/`, `sway`, or `COSMIC` references. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver a custom, process-isolated GTK 4 `org.freedesktop.Notifications` desktop notification daemon (`tycho-notifications`) with urgency levels, replacement IDs, expiration timeouts, action buttons, Do Not Disturb (DND), bounded history, zero animations, and headless CLI/unit-test verification.

Contract & Behavior:
  1. `components/notifications/Cargo.toml` (standalone crate, zero root workspace, zero path dependencies):
     - Package `name = "tycho-notifications"`, `version = "0.1.0"`, `edition = "2021"`, `[lib] name = "tycho_notifications" path = "src/lib.rs"`, `[[bin]] name = "tycho-notifications" path = "src/main.rs"`.
     - Features: `default = ["gtk4-ui"]`, `gtk4-ui = ["dep:gtk4", "dep:gtk4-layer-shell"]`.
     - Dependencies: `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`, `zbus = "5"`, `gtk4 = { version = "0.9", optional = true }`, `gtk4-layer-shell = { version = "0.5", optional = true }`.
  2. `components/notifications/src/lib.rs`:
     - Public constants: `NOTIFICATIONS_CONTRACT_VERSION: u32 = 1`, `DBUS_BUS_NAME: &str = "org.freedesktop.Notifications"`, `DBUS_OBJECT_PATH: &str = "/org/freedesktop/Notifications"`, `SERVER_NAME: &str = "tycho-notifications"`, `SERVER_VENDOR: &str = "Project-Tycho"`, `SERVER_SPEC_VERSION: &str = "1.2"`, `MIN_CARD_WIDTH_PX: i32 = 320`, `MAX_CONTROL_LINE_BYTES: usize = 16_384`.
     - Public `NotificationError` (`thiserror::Error`): `Io`, `Json`, `Toml`, `Dbus(String)`, `NotASocket(PathBuf)`, `SocketInUse(PathBuf)`, `FrameTooLarge`, `Validation(String)`.
     - Public types (`Serialize`, `Deserialize`): `Urgency` (`Low = 0`, `Normal = 1`, `Critical = 2`), `CloseReason` (`Expired = 1`, `DismissedByUser = 2`, `ClosedByCall = 3`, `Undefined = 4`), `NotificationAction { pub key: String, pub label: String }`, `NotifyRequest`, `NotificationRecord { pub id: u32, pub app_name: String, pub app_icon: String, pub summary: String, pub body: String, pub actions: Vec<NotificationAction>, pub urgency: Urgency, pub expire_timeout_ms: Option<u64>, pub created_at_ms: u64, pub expires_at_ms: Option<u64> }`.
     - Public `NotificationsConfig` (`#[serde(default)]`, `from_toml_str`, `load_from_path`, `validate`): `default_timeout_ms: u64` (`5000`), `low_timeout_ms: u64` (`3000`), `critical_timeout_ms: Option<u64>` (`None`), `max_visible: usize` (`5`, validated `>= 1`), `max_history: usize` (`50`, validated `>= 1`), `card_width_px: i32` (`340`, validated `>= MIN_CARD_WIDTH_PX`), `margin_top_px: i32` (`8`), `margin_right_px: i32` (`8`), `dnd_suppress_non_critical: bool` (`true`).
     - Public `NotificationStore` (pure deterministic state machine):
       - `notify(&mut self, req: NotifyRequest, now_ms: u64) -> (u32, bool /* popup_visible */)`: allocates monotonic non-zero `u32` ID (wrapping past `0`); replaces active record in-place when `replaces_id > 0` matches; pairs even `[key, label]` action slices (ignoring trailing unpaired element); resolves timeout (`< 0` -> urgency default, `0` -> never expires, `> 0` -> explicit ms); appends to bounded history (`max_history`); under `dnd && dnd_suppress_non_critical && urgency != Urgency::Critical`, records in history without adding to visible popups (while `Critical` still pops up).
       - `close(&mut self, id: u32, reason: CloseReason) -> Option<(u32, CloseReason)>`, `close_all(&mut self, reason: CloseReason) -> Vec<(u32, CloseReason)>`, `expire_due(&mut self, now_ms: u64) -> Vec<(u32, CloseReason)>`, `set_dnd(&mut self, enabled: bool)`, `is_dnd(&self) -> bool`, `visible_notifications(&self) -> Vec<&NotificationRecord>` (ordered `Critical` first, then newest `created_at_ms` first, capped at `max_visible`), `history(&self) -> &[NotificationRecord]`.
     - Public `zbus` service `NotificationsDbusService` (`#[zbus::interface(name = "org.freedesktop.Notifications")]`):
       - Methods: `get_capabilities` (`["body", "actions", "persistence", "icon-static"]`), `notify` (parses `hints` `"urgency"` byte/u8/i32 safely, calls `NotificationStore::notify`, triggers UI refresh callback), `close_notification` (removes active notification and emits `notification_closed(id, 3)`), `get_server_information` (`(SERVER_NAME, SERVER_VENDOR, env!("CARGO_PKG_VERSION"), SERVER_SPEC_VERSION)`).
       - Signals: `notification_closed(emitter, id: u32, reason: u32)` and `action_invoked(emitter, id: u32, action_key: &str)`.
       - Helper `spawn_notifications_dbus` registering `DBUS_BUS_NAME` at `DBUS_OBJECT_PATH` on a background thread and exposing a channel/handle for emitting `NotificationClosed` and `ActionInvoked` signals from UI dismissals/expirations.
     - Public hardened `0o600` Unix control socket (`ControlRequest`: `Status`, `SetDnd { enabled: bool }`, `ToggleDnd`, `DismissAll`, `History`; `ControlResponse`; `ControlSocketServer` + `send_control_request`): verifies `symlink_metadata().file_type().is_socket()`, rejects non-sockets/symlinks (`NotASocket`), rejects active listener (`SocketInUse`), enforces `MAX_CONTROL_LINE_BYTES`, sets `0o600`.
  3. `components/notifications/src/ui.rs`:
     - Public constants: `NOTIFICATIONS_NAMESPACE: &str = "tycho-notifications"`, `NOTIFICATIONS_CSS: &str` (`transition: none;` and `animation: none;`, `.urgency-low`, `.urgency-normal`, `.urgency-critical`, zero `sway`/`cosmic`).
     - Public toolkit-independent helpers:
       - `FormattedCard { pub id: u32, pub app_label: String, pub summary: String, pub body: String, pub actions: Vec<(String, String)>, pub urgency_class: &'static str }`
       - `format_notification_card(record: &NotificationRecord, width_px: i32) -> FormattedCard`: strips ASCII control characters (normalizing body newlines to spaces or bounded lines), truncates `app_label`, `summary`, `body`, and action labels cleanly to fit `width_px.max(MIN_CARD_WIDTH_PX)` (`320px`) without horizontal blowup.
       - `default_control_socket_path() -> PathBuf` (`$XDG_RUNTIME_DIR/tycho-notifications.sock`), `format_daemon_dry_run_summary(config: &NotificationsConfig, control_socket: &Path) -> String`.
     - Public `run_notifications_daemon(config: NotificationsConfig, control_socket: PathBuf) -> Result<(), NotificationError>`:
       - Under `#[cfg(feature = "gtk4-ui")]`: initializes GTK 4, disables animations (`settings.set_gtk_enable_animations(false)`), loads `NOTIFICATIONS_CSS`, creates `gtk4::Window` on `Layer::Overlay`, `Edge::Top | Edge::Right`, `KeyboardMode::None`, `namespace = NOTIFICATIONS_NAMESPACE`, margins from config; hides window when visible stack is empty; renders visible cards with click-to-dismiss (`CloseReason::DismissedByUser` -> D-Bus `NotificationClosed`) and action buttons (`ActionInvoked` -> `CloseReason::DismissedByUser`); runs 250ms GLib timer driving `expire_due` and emitting `NotificationClosed(id, 1)`.
       - Under `#[cfg(not(feature = "gtk4-ui"))]`: returns `Err(NotificationError::Validation("gtk4-ui feature is disabled".to_owned()))`.
  4. `components/notifications/src/main.rs` & `components/notifications/README.md`:
     - CLI: `tycho-notifications [--config <PATH>] [--control-socket <PATH>] [--dry-run] [--status] [--dnd on|off|toggle] [--dismiss-all] [--notify-test <SUMMARY> [BODY]] [-h|--help]`.
     - Update `components/notifications/README.md` with implemented binary name (`tycho-notifications`), D-Bus interface, control socket commands, DND/urgency behavior, CLI usage, and standalone isolation while preserving existing out-of-scope boundaries.

Must still work:
  - `rktb --path . audit --strict` remains green with zero `[ERROR]` and zero `[WARN] HierarchyDrift`.
  - No root `Cargo.toml` exists and `components/notifications` compiles cleanly under both default (`gtk4-ui`) and `--no-default-features`.

Drops: none

Tests:
  - `notification_store_lifecycle_replaces_urgency_expiration_and_dnd`: tests non-zero ID allocation, in-place `replaces_id`, Critical-first visible ordering capped at `max_visible`, `expire_due` (`CloseReason::Expired`), `close` (`DismissedByUser`/`ClosedByCall`), `dnd` suppressing `Low`/`Normal` while keeping `Critical` visible and recording all in bounded history -> assertions pass.
  - `notification_card_narrow_width_long_text_and_control_socket`: verifies `format_notification_card` at `MIN_CARD_WIDTH_PX` (`320px`) with 200-char summary, 500-char body, and 4 long action labels, asserts `NOTIFICATIONS_CSS` has `transition: none` + `animation: none` and zero `sway`/`cosmic`, and verifies real `0o600` `ControlSocketServer` `SetDnd`/`Status`/`DismissAll` round-trip plus `NotASocket` refusal of regular files and symlinks -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/notifications && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet -- --dry-run >/dev/null) && grep -qE 'fn notification_store_lifecycle_replaces_urgency_expiration_and_dnd' components/notifications/src/lib.rs && grep -qE 'fn notification_card_narrow_width_long_text_and_control_socket' components/notifications/src/ui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4Y: Implement `components/osd` Standalone Transient GTK 4 `gtk4-layer-shell` OSD Daemon

* **Recommended Command:** `/boost`
* **Advances:** `FEAT-0014`

```text
[STEP_ID]
STEP 4Y: Implement standalone `components/osd` (`tycho-osd`) consuming versioned `OsdEnvelope` JSON (`power-session`) over a hardened `0o600` Unix socket and stdin plus `tycho-compositor` IPC `ModifiersChanged` (`caps_lock`) events, rendering instant non-interactive GTK 4 `gtk4-layer-shell` overlay pop-ups with zero animations, CLI, and updated README.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/osd/Cargo.toml (NEW)
  - components/osd/Cargo.lock (NEW)
  - components/osd/src/lib.rs (NEW)
  - components/osd/src/ui.rs (NEW)
  - components/osd/src/main.rs (NEW)
  - components/osd/README.md
READ_ONLY_REFS:
  - components/osd/README.md:1-30 (component responsibilities, out-of-scope notifications/bar boundary)
  - components/power-session/src/lib.rs:24-65 (OSD_EVENT_VERSION = 1, OsdEvent, OsdEnvelope exact serde JSON schema)
  - components/tycho-compositor/src/ipc.rs:16-220 (IPC_PROTOCOL_VERSION, IPC_SOCKET_ENV, IpcCommand::SubscribeEvents, IpcEvent::ModifiersChanged)
  - components/power-session/Cargo.toml:1-25 (gtk4 = "0.9", gtk4-layer-shell = "0.5" optional feature convention)
  - components/osd/nebulous.component.toml:1-17 (component metadata and boundary)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. NEVER create a root `Cargo.toml` or add any cross-component `path = "../..."` dependency in `components/osd/Cargo.toml`. NEVER implement `org.freedesktop.Notifications` inside `osd`. NEVER hardcode `/home/`, `sway`, or `COSMIC` references. Do NOT modify `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Deliver a lightweight, process-isolated GTK 4 `gtk4-layer-shell` transient OSD daemon (`tycho-osd`) that instantly displays volume, mic mute, brightness, media, Caps Lock, and power-profile pop-ups from `power-session` `OsdEnvelope` JSON and `tycho-compositor` IPC with zero animations and deterministic auto-hide.

Contract & Behavior:
  1. `components/osd/Cargo.toml` (standalone crate, zero root workspace, zero path dependencies):
     - Package `name = "tycho-osd"`, `version = "0.1.0"`, `edition = "2021"`, `[lib] name = "tycho_osd" path = "src/lib.rs"`, `[[bin]] name = "tycho-osd" path = "src/main.rs"`.
     - Features: `default = ["gtk4-ui"]`, `gtk4-ui = ["dep:gtk4", "dep:gtk4-layer-shell"]`.
     - Dependencies: `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`, `gtk4 = { version = "0.9", optional = true }`, `gtk4-layer-shell = { version = "0.5", optional = true }`.
  2. `components/osd/src/lib.rs`:
     - Public constants: `OSD_EVENT_VERSION: u32 = 1`, `IPC_PROTOCOL_VERSION: u32 = 1`, `IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK"`, `MAX_OSD_LINE_BYTES: usize = 16_384`, `MIN_OSD_WIDTH_PX: i32 = 240`, `DEFAULT_HIDE_TIMEOUT_MS: u64 = 1500`.
     - Public `OsdError` (`thiserror::Error`): `Io`, `Json`, `Toml`, `UnsupportedVersion(u32)`, `FrameTooLarge`, `NotASocket(PathBuf)`, `SocketInUse(PathBuf)`, `Validation(String)`.
     - Wire-compatible `OsdEnvelope { pub version: u32, pub event: OsdEvent }` and `OsdEvent` (`#[serde(tag = "kind", rename_all = "snake_case")]`) matching `components/power-session/src/lib.rs:30-64`:
       - `Volume { volume_pct: u16, muted: bool }`
       - `MicMute { muted: bool }`
       - `Brightness { brightness_pct: u16 }`
       - `Media { action: String }`
       - `CapsLock { active: bool }`
       - `PowerProfile { profile: String }`
     - Public `parse_osd_envelope_line(line: &str) -> Result<OsdEnvelope, OsdError>`: enforces `line.len() <= MAX_OSD_LINE_BYTES` (`FrameTooLarge`) and `version == OSD_EVENT_VERSION` (`UnsupportedVersion`).
     - Public `CapsLockTracker`: `handle_compositor_event_line(&mut self, line: &str) -> Option<OsdEnvelope>` parses `tycho-compositor` `IpcEvent::ModifiersChanged { caps_lock, num_lock }` and emits `Some(OsdEnvelope::new(OsdEvent::CapsLock { active: caps_lock }))` ONLY when `caps_lock` actually changes (ignoring `num_lock`-only changes and unrelated events).
     - Public `OsdConfig` (`#[serde(default)]`, `from_toml_str`, `load_from_path`, `validate`): `hide_timeout_ms: u64` (`1500`, validated `>= 250`), `width_px: i32` (`260`, validated `>= MIN_OSD_WIDTH_PX`), `margin_bottom_px: i32` (`64`), `subscribe_compositor_ipc: bool` (`true`), `socket_path: Option<PathBuf>`.
     - Public `OsdDisplayState`: `apply_event(&mut self, event: OsdEvent, now_ms: u64, timeout_ms: u64) -> &OsdEvent` (instantly replaces active event and resets `hide_deadline_ms = now_ms.saturating_add(timeout_ms)`), `active_event(&self) -> Option<&OsdEvent>`, `tick_expire(&mut self, now_ms: u64) -> bool` (clears active event when `now_ms >= deadline` and returns `true`).
     - Public hardened `0o600` Unix socket server & client (`OsdSocketServer::bind`, `OsdSocketServer::accept_one_line` / background reader loop, `send_osd_envelope(socket_path: &Path, envelope: &OsdEnvelope) -> Result<(), OsdError>`): verifies `symlink_metadata().file_type().is_socket()`, refuses regular files/directories/symlinks (`NotASocket`), rejects active listener (`SocketInUse`), unlinks only stale `ConnectionRefused` sockets, sets `0o600`, enforces `MAX_OSD_LINE_BYTES`.
  3. `components/osd/src/ui.rs`:
     - Public constants: `OSD_NAMESPACE: &str = "tycho-osd"`, `OSD_CSS: &str` (`transition: none;` and `animation: none;`, dark `#181a1f` pill, crisp `.osd-progress` bar, `.osd-muted` / `.osd-alert` classes, zero `sway`/`cosmic`).
     - Public toolkit-independent presentation helpers:
       - `OsdPresentation { pub icon_name: String, pub title: String, pub value_label: String, pub progress_fraction: Option<f64>, pub muted_or_alert: bool }`
       - `present_osd_event(event: &OsdEvent, width_px: i32) -> OsdPresentation`:
         - `Volume`: `title = "Volume"`, `value_label = "Muted"` when `muted` else `"{volume_pct}%"`, `progress_fraction = Some((f64::from(volume_pct.min(100)) / 100.0))` (or `0.0` when muted), `muted_or_alert = muted || volume_pct > 100`.
         - `MicMute`: `title = "Microphone"`, `value_label = "Muted"` / `"Active"`, `progress_fraction = None`.
         - `Brightness`: `title = "Brightness"`, `value_label = "{clamped}%"`, `progress_fraction = Some(clamped / 100.0)`.
         - `Media`: `title = "Media"`, truncates long `action` strings safely to narrow `width_px.max(MIN_OSD_WIDTH_PX)` (`240px`) budget with `"..."` and strips control chars.
         - `CapsLock`: `title = "Caps Lock"`, `value_label = "ON"` / `"OFF"`, `muted_or_alert = active`.
         - `PowerProfile`: `title = "Power Profile"`, formats `"performance"` -> `"Performance"`, `"balanced"` -> `"Balanced"`, `"power-saver"` -> `"Power Saver"` (fallback truncated string).
       - `default_osd_socket_path() -> PathBuf` (`$XDG_RUNTIME_DIR/tycho-osd.sock`), `format_osd_dry_run_summary(config: &OsdConfig, osd_socket: &Path, compositor_socket: Option<&Path>, sample: Option<&OsdPresentation>) -> String`.
     - Public `run_osd_daemon(config: OsdConfig, osd_socket: PathBuf, compositor_socket: Option<PathBuf>, read_stdin: bool) -> Result<(), OsdError>`:
       - Under `#[cfg(feature = "gtk4-ui")]`: initializes GTK 4, disables animations (`settings.set_gtk_enable_animations(false)`), loads `OSD_CSS`, configures `gtk4::Window` with `init_layer_shell()`, `Layer::Overlay`, `namespace = OSD_NAMESPACE`, `Edge::Bottom` (horizontally centered), `margin_bottom = config.margin_bottom_px`, `KeyboardMode::None`, `width_request = config.width_px.max(MIN_OSD_WIDTH_PX)`; binds `OsdSocketServer`; spawns optional `TYCHO_COMPOSITOR_SOCK` `SubscribeEvents` thread (filtering via `CapsLockTracker` with bounded reconnect backoff) and optional stdin line reader thread; instantly updates widgets & shows window on event and hides window cleanly on `tick_expire`.
       - Under `#[cfg(not(feature = "gtk4-ui"))]`: returns `Err(OsdError::Validation("gtk4-ui feature is disabled".to_owned()))`.
  4. `components/osd/src/main.rs` & `components/osd/README.md`:
     - CLI: `tycho-osd [--config <PATH>] [--socket <PATH>] [--compositor-socket <PATH>] [--send <JSON>] [--once <JSON>] [--stdin] [--dry-run] [-h|--help]`.
     - `--once <JSON>` with `--dry-run` validates `OsdEnvelope` JSON and prints `format_osd_dry_run_summary` including the rendered `OsdPresentation` and exits `0`.
     - `--send <JSON>` validates `OsdEnvelope` JSON and transmits it via `send_osd_envelope` to the running `tycho-osd` socket.
     - Update `components/osd/README.md` with implemented binary name (`tycho-osd`), `OsdEnvelope` v1 JSON contract, `tycho-osd.sock` & `TYCHO_COMPOSITOR_SOCK` `ModifiersChanged` integration, CLI usage, and zero-animation `Layer::Overlay` contract.

Must still work:
  - `rktb --path . audit --strict` remains green with zero `[ERROR]` and zero `[WARN] HierarchyDrift`.
  - No root `Cargo.toml` exists and `components/osd` compiles cleanly under both default (`gtk4-ui`) and `--no-default-features`.

Drops: none

Tests:
  - `osd_envelope_wire_compat_caps_lock_dedup_and_expiry`: decodes exact `power-session` JSON wire strings (including `{"version":1,"event":{"kind":"power_profile","profile":"power-saver"}}` and `volume_pct: 125`), rejects `version: 2` and oversized lines (`> MAX_OSD_LINE_BYTES`), verifies `CapsLockTracker` ignores `num_lock`-only changes while emitting on `caps_lock` transitions, and verifies `OsdDisplayState` instant replacement + deadline reset + auto-hide expiry -> assertions pass.
  - `osd_presentation_narrow_width_long_text_and_socket_round_trip`: verifies `present_osd_event` for all 6 `OsdEvent` variants including 120-char `Media` action truncation at `MIN_OSD_WIDTH_PX` (`240px`), asserts `OSD_CSS` has `transition: none` + `animation: none` and zero `sway`/`cosmic`, and verifies real `0o600` `OsdSocketServer` + `send_osd_envelope` round-trip plus `NotASocket` refusal of regular files and symlinks -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/osd && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet -- --dry-run --once '{"version":1,"event":{"kind":"volume","volume_pct":75,"muted":false}}' >/dev/null) && grep -qE 'fn osd_envelope_wire_compat_caps_lock_dedup_and_expiry' components/osd/src/lib.rs && grep -qE 'fn osd_presentation_narrow_width_long_text_and_socket_round_trip' components/osd/src/ui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 4Z: Harden `components/bar` SNI Host/Metadata/Activation, Dynamic Width, and Safe Clock Validation

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 4Z: Harden `components/bar` so `tycho-bar` registers itself as a `StatusNotifierHost`, fetches SNI item D-Bus metadata and wires tray `Activate` clicks + unregister signals without silently dropping the watcher, adapts live UI formatting to actual bar width without duplicating `" BT"`, and rejects invalid strftime `clock_format` strings without panicking (`BUG-0117`, `BUG-0118`, `BUG-0120`, `BUG-0121`; closes `FEAT-0002`, `TASK-0001`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/bar/src/lib.rs
  - components/bar/src/sni.rs
  - components/bar/src/ui.rs
READ_ONLY_REFS:
  - components/bar/Cargo.toml:1-27 (existing chrono, zbus, gtk4, gtk4-layer-shell deps and features)
  - components/bar/src/main.rs:146-217 (CLI callers of BarConfig, collect_bar_snapshot, format_bar_dry_run_summary, run_bar_ui)
  - components/notifications/src/lib.rs:633-655 (zbus blocking Connection::emit_signal pattern)
  - .rocket/components/bar.toml:1-61 (component boundary and FEAT-0002 / BUG-0117 / BUG-0118 / BUG-0120 / BUG-0121)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/bar/Cargo.toml`, `components/bar/Cargo.lock`, `components/bar/src/main.rs`, any other component crate, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Make `tycho-bar`'s built-in SNI tray functional end-to-end with standard D-Bus tray clients, make live GTK 4 panel formatting honor narrow (`<= 800px`) monitor/window widths without duplicate Bluetooth text, and prevent malformed `clock_format` configs from panicking `tycho-bar`.

Contract & Behavior:
  1. `components/bar/src/sni.rs` (`BUG-0117`, `BUG-0118`):
     - Add public pure-Rust helpers (available under both default and `--no-default-features`):
       - `pub fn local_host_service_name(pid: u32) -> String` returning `format!("org.kde.StatusNotifierHost-{pid}")`.
       - `pub fn parse_sni_status(raw: &str) -> SniStatus` mapping ASCII case-insensitively `"passive"` -> `SniStatus::Passive`, `"needsattention"` | `"needs_attention"` | `"needs-attention"` -> `SniStatus::NeedsAttention`, and any other value -> `SniStatus::Active`.
       - `SniState::register_local_host(&mut self, pid: u32) -> String`: registers `local_host_service_name(pid)` in `self.hosts` and returns the service name so `is_host_registered()` immediately becomes `true`.
       - `SniState::apply_fetched_metadata(&mut self, service: &str, object_path: &str, id: Option<&str>, title: Option<&str>, icon_name: Option<&str>, status: Option<&str>) -> bool`: updates an existing item by normalizing trimmed non-empty `id` (preserving existing if empty/None), `title` (falling back to non-empty `id` or existing), `icon_name` (trimmed; empty allowed), and `status` via `parse_sni_status` (preserving existing if `None`).
       - `SniState::remove_by_owner_keys(&mut self, bus_name: &str) -> Vec<String>`: removes all items owned by `bus_name` (and any matching host entry) and returns the removed `"<service><object_path>"` keys in deterministic sorted order. Preserve existing `SniState::remove_by_owner(&mut self, bus_name: &str) -> usize` semantics.
       - `pub fn activate_sni_item(service: &str, object_path: &str, x: i32, y: i32) -> Result<(), BarError>`: validates non-empty/non-control `service` and `/`-prefixed `object_path` (returning `BarError::Validation` on invalid tokens) and invokes `org.kde.StatusNotifierItem.Activate(x, y)` on the session D-Bus (returning `BarError::Dbus` on bus/call failure).
     - Live `org.kde.StatusNotifierWatcher` D-Bus behavior in `StatusNotifierWatcherDbus` and `spawn_sni_watcher`:
       - Before serving on the session bus in `spawn_sni_watcher`, register the local bar host in `state` via `register_local_host(std::process::id())` (and request `local_host_service_name(std::process::id())` on the connection when permitted, degrading cleanly without failing watcher startup if well-known host name acquisition is unavailable), so `IsStatusNotifierHostRegistered` is `true` from startup.
       - When `register_status_notifier_item` succeeds, schedule an off-handler/non-blocking D-Bus metadata fetch for `(item.service, item.object_path)` (never holding the `SniState` mutex across D-Bus I/O and never blocking the `RegisterStatusNotifierItem` reply, avoiding single-threaded client deadlocks) that queries `org.kde.StatusNotifierItem` properties (`Id`, `Title`, `IconName`, `Status`) and applies them via `SniState::apply_fetched_metadata`.
       - In `spawn_sni_watcher`'s `NameOwnerChanged` loop: when an owner vanishes (`args.new_owner().is_none()`), call `remove_by_owner_keys(vanished)` and for every removed key emit the `org.kde.StatusNotifierWatcher.StatusNotifierItemUnregistered` D-Bus signal at `/StatusNotifierWatcher` with that key.
       - If `BlockingDBusProxy::new(&connection)` or `receive_name_owner_changed()` fails in the watcher thread, log a warning to `stderr` and keep `connection` alive on the thread instead of returning early and dropping the owned `org.kde.StatusNotifierWatcher` bus name.
  2. `components/bar/src/lib.rs` (`BUG-0120`, `BUG-0121`):
     - In `BarConfig::validate(&self)`: inspect `chrono::format::StrftimeItems::new(&self.clock_format)` and return `Err(BarError::Validation(...))` if any item is `chrono::format::Item::Error` (rejecting malformed specifiers such as `"%Q"` or trailing `"%"`).
     - Add panic-free clock formatting helpers (available unconditionally):
       - `pub fn format_clock_at<Tz: chrono::TimeZone>(dt: chrono::DateTime<Tz>, format_str: &str) -> String` where `Tz::Offset: std::fmt::Display`: formats `dt.format(format_str)` via `std::fmt::Write`, falling back to `dt.format("%H:%M")` (never panicking even if called directly with an unvalidated/malformed format string).
       - `pub fn format_clock_safe(format_str: &str) -> String`: calls `format_clock_at(Local::now(), format_str)`.
     - Use `format_clock_safe(&config.clock_format)` inside `collect_bar_snapshot` instead of `Local::now().format(...).to_string()`.
     - Add `pub fn format_bluetooth_label(network: Option<&NetworkIndicator>) -> &'static str` returning `"BT On"` when powered, `"BT Off"` when `Some` and unpowered, and `"BT"` when `None`.
     - In `format_bar_summary`: omit the duplicate `" BT"` suffix from `BarRenderedLabels.network` (`"Net: --"`, `"Net: Off"`, or `"Net: <truncated_ssid_or_link>"`) because Bluetooth state is displayed by the dedicated `bluetooth_btn` / `format_bluetooth_label`.
  3. `components/bar/src/ui.rs` (`BUG-0117`, `BUG-0118`, `BUG-0120`, `BUG-0121`):
     - Add unconditional helper `pub fn resolve_effective_bar_width(allocated_width: i32, monitor_width: Option<i32>) -> u32`: returns `allocated_width as u32` when `allocated_width > 0`, else `monitor_width as u32` when `Some(w)` with `w > 0`, else `WIDE_BAR_WIDTH_PX` (`1920`).
     - In `run_bar_ui` (`#[cfg(feature = "gtk4-ui")]`):
       - Replace all direct `Local::now().format(...).to_string()` calls with `format_clock_safe(...)`.
       - In `apply_snapshot`: compute live bar width via `resolve_effective_bar_width(window.width(), monitor_width)` (reading monitor geometry width from `window.surface()` + `gdk::Display::default().and_then(|d| d.monitor_at_surface(&surface))` when available) instead of hardcoded `WIDE_BAR_WIDTH_PX`, pass that width to `format_bar_summary`, and adjust `focused_label.set_max_width_chars(...)` for narrow (`<= MIN_BAR_WIDTH_PX`) vs wide widths.
       - Use `format_bluetooth_label(snapshot.network.as_ref())` for `widgets.bluetooth_btn`.
       - For each SNI tray button: load absolute existing file paths in `item.icon_name` with `gtk4::Image::from_file` (falling back to `gtk4::Image::from_icon_name` for theme names, or truncated title text when empty), and connect `btn.connect_clicked` to call `crate::sni::activate_sni_item(&service, &object_path, 0, 0)` off the GTK main thread via `spawn_worker`, logging warnings on failure.

Must still work:
  - Existing `tycho-bar` tests (`bar_snapshot_graceful_degradation_and_ipc_round_trip`, `bar_narrow_width_and_long_text_formatting`, `bar_config_validation_rejects_out_of_bounds_values`, `sni_registry_register_dedup_metadata_and_owner_cleanup`, `bar_ui_layout_css_and_dry_run_summary`, `bar_cli_parses_flags_and_rejects_invalid_options`) continue to pass.
  - `components/bar` compiles cleanly under both default (`gtk4-ui`) and `--no-default-features` with zero warnings and zero animations (`BAR_CSS` retains `transition: none` and `animation: none`).
  - `tycho-bar --dry-run` exits `0` headlessly.

Drops: none

Tests:
  - `sni_host_registration_metadata_and_owner_unregistration` (`components/bar/src/sni.rs`): calls `register_local_host(4242)` and verifies `is_host_registered()` is `true` with `"org.kde.StatusNotifierHost-4242"`; registers items, verifies `parse_sni_status` across Passive/Active/NeedsAttention/unknown, applies metadata via `apply_fetched_metadata` (including empty fallback preservation), verifies `remove_by_owner_keys` returns deterministic removed `"<service><object_path>"` keys while preserving unrelated items and local host, and verifies `activate_sni_item` rejects empty/invalid service or non-`/` object paths with `BarError::Validation` -> assertions pass.
  - `bar_clock_format_validation_and_safe_formatting` (`components/bar/src/lib.rs`): verifies `BarConfig::from_toml_str` rejects invalid strftime strings (`clock_format = "%Q"`, `clock_format = "bad %"`), accepts valid formats (`"%Y-%m-%d %H:%M"`), and verifies `format_clock_at` never panics on `"%Q"` or trailing `"%"` and produces a valid `"HH:MM"` fallback -> assertions pass.
  - `bar_dynamic_width_and_non_duplicate_network_label` (`components/bar/src/ui.rs`): verifies `resolve_effective_bar_width` precedence (`allocated > 0` -> `monitor > 0` -> `1920`, including `800` narrow width), verifies `format_bar_summary` at `800px` and `1920px` with `bluetooth_powered = true` omits `" BT"` from `labels.network` while `format_bluetooth_label` returns `"BT On"` / `"BT Off"` / `"BT"` -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/bar && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet -- --dry-run >/dev/null) && grep -qE 'fn sni_host_registration_metadata_and_owner_unregistration' components/bar/src/sni.rs && grep -qE 'fn bar_clock_format_validation_and_safe_formatting' components/bar/src/lib.rs && grep -qE 'fn bar_dynamic_width_and_non_duplicate_network_label' components/bar/src/ui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4AA: Harden `components/launcher` Selection Sync, Auto-Scroll, Focused Button Return, and File Icons

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 4AA: Harden `components/launcher/src/ui.rs` so mouse row selection stays synchronized with `Return` activation, `Up`/`Down` scrolls the selected row into view, focused sidebar/footer buttons receive `Return` in App Menu, and absolute file-path `.desktop` `Icon=` entries load via `gtk4::Image::from_file` (`BUG-0122`, `BUG-0123`, `BUG-0124`; closes `FEAT-0011`, `TASK-0004`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/launcher/src/ui.rs
READ_ONLY_REFS:
  - components/launcher/Cargo.toml:1-25 (crate dependencies and gtk4-ui feature)
  - components/launcher/src/desktop.rs:1-80 (DesktopEntry, Category)
  - components/launcher/src/spotlight.rs:1-80 (SpotlightItem::icon)
  - .rocket/components/launcher.toml:1-54 (component boundary and FEAT-0011 / BUG-0122 / BUG-0123 / BUG-0124)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/launcher/Cargo.toml`, `components/launcher/Cargo.lock`, `components/launcher/src/{lib,desktop,spotlight,main}.rs`, any other component crate, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Fix interactive keyboard/mouse navigation, focus handling, and filesystem icon rendering in both `tycho-launcher` App Menu and `--spotlight` modes.

Contract & Behavior:
  1. Toolkit-independent helpers in `components/launcher/src/ui.rs` (unconditional, available under both default and `--no-default-features`):
     - Add `AppMenuState::set_selected_index(&mut self, index: usize, pinned_ids: &[String])`: sets `self.selected_index` to `0` when `filtered_entries(pinned_ids)` is empty, otherwise clamps `index` to `len - 1`.
     - Add `pub fn handle_app_menu_key(key: LauncherKey, search_focused: bool, button_focused: bool) -> LauncherDisposition`: when `button_focused && key == LauncherKey::Return`, returns `LauncherDisposition::PassThrough` so the focused category or footer `gtk4::Button` handles activation; for all other combinations delegates to `handle_launcher_key(key, search_focused)`. Preserve `handle_launcher_key(key, search_focused)` unchanged.
     - Add `pub fn compute_scroll_value_for_row(current_value: f64, page_size: f64, upper: f64, row_top: f64, row_height: f64) -> f64`:
       - Computes `max_scroll = (upper - page_size).max(0.0)`.
       - If `page_size <= 0.0` or `upper <= page_size`, returns `0.0`.
       - If the row `[row_top, row_top + row_height]` is already fully inside `[current_value, current_value + page_size]`, returns `current_value.clamp(0.0, max_scroll)`.
       - If `row_top < current_value`, returns `row_top.clamp(0.0, max_scroll)`.
       - If `row_top + row_height > current_value + page_size`, returns `(row_top + row_height - page_size).clamp(0.0, max_scroll)`.
     - Add `#[derive(Debug, Clone, PartialEq, Eq)] pub enum IconSource { FilePath(PathBuf), ThemeName(String) }` and `pub fn resolve_icon_source(icon: &str, fallback: &str) -> IconSource`: trims `icon`; returns `IconSource::ThemeName(fallback.to_owned())` if empty; returns `IconSource::FilePath(PathBuf::from(trimmed))` when `Path::new(trimmed).is_absolute() && Path::new(trimmed).is_file()`; otherwise returns `IconSource::ThemeName(trimmed.to_owned())`.
  2. GTK 4 wiring in `components/launcher/src/ui.rs` (`#[cfg(feature = "gtk4-ui")]`):
     - Add private GTK helper `create_icon_widget(icon: &str, fallback: &str, pixel_size: i32) -> gtk4::Image` that builds `gtk4::Image::from_file(&path)` for `IconSource::FilePath(path)` and `gtk4::Image::from_icon_name(&name)` for `IconSource::ThemeName(name)` with `set_pixel_size(pixel_size)`. Use it in both `run_app_menu` (row icons) and `run_spotlight` (result icons).
     - Add private GTK helper `scroll_row_into_view(scrolled: &gtk4::ScrolledWindow, list_box: &gtk4::ListBox, row: &gtk4::ListBoxRow, index: usize, total_rows: usize)` that updates `scrolled.vadjustment()` via `compute_scroll_value_for_row` using `row.compute_bounds(list_box)` (with proportional `(index / total_rows) * upper` fallback if bounds are not yet realized). Call it whenever `MoveNext` / `MovePrev` changes selection in both `run_app_menu` and `run_spotlight`.
     - Connect `list_box.connect_row_selected` in `run_app_menu` to call `state_ref.borrow_mut().set_selected_index(idx as usize, &pinned_ref)` when a valid row (`idx >= 0`) is selected, and in `run_spotlight` to update `selected_idx.set(idx as usize)` (clamped to `len - 1` when non-empty) so single-clicking a row and pressing `Return` activates that clicked row.
     - In `run_app_menu`'s capture-phase `key_controller.connect_key_pressed`: detect whether the window's focused widget is a `gtk4::Button` (or descendant of one, via `GtkWindowExt::focus(&win)`) and dispatch via `handle_app_menu_key(mapped, focused, button_focused)` so `Return` activates focused category sidebar or footer buttons (`Settings`, `Terminal`, `Power`) instead of hijacking `Return` to launch row 0.

Must still work:
  - Existing `launcher_ui_key_dispatch_long_text_and_dry_run_summary` test and all tests in `components/launcher/src/{lib,desktop,spotlight,main}.rs` continue to pass unchanged.
  - Zero-animation CSS (`transition: none;` / `animation: none;`), `KeyboardMode::Exclusive`, deferred post-close launch, and `--dry-run` / `--spotlight --dry-run` remain intact.

Drops: none

Tests:
  - `launcher_selection_sync_scroll_button_return_and_file_icons` (`components/launcher/src/ui.rs`):
    - Verifies `AppMenuState::set_selected_index` updates `selected_entry` to the clicked index, clamps out-of-range indices to `len - 1`, and resets to `0` on empty filtered lists.
    - Verifies `handle_app_menu_key(LauncherKey::Return, false, true)` returns `LauncherDisposition::PassThrough`, while `handle_app_menu_key(LauncherKey::Return, false, false)` and `(LauncherKey::Return, true, false)` return `LauncherDisposition::ActivateSelected`, and `Escape`/`CtrlF` still close/focus search even when a button is focused.
    - Verifies `compute_scroll_value_for_row` leaves already-visible rows unchanged, scrolls down when a row falls below `current_value + page_size`, scrolls up when a row is above `current_value`, and clamps within `[0.0, upper - page_size]`.
    - Creates a temporary icon file and verifies `resolve_icon_source` returns `IconSource::FilePath` for an existing absolute path, `IconSource::ThemeName` for a theme icon name or nonexistent path, and `IconSource::ThemeName(fallback)` for empty/whitespace input -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/launcher && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet -- --dry-run >/dev/null && cargo run --quiet -- --spotlight --dry-run >/dev/null) && grep -qE 'fn launcher_selection_sync_scroll_button_return_and_file_icons' components/launcher/src/ui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4AB: Harden `components/notifications` History Framing, Wrapping Actions, `app_icon`, and CLI Parser

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 4AB: Harden `components/notifications` with a 512 KiB control response cap for 50-entry `History` queries, wrapping `gtk4::FlowBox` action rows fitting `320px`, `app_icon` rendering matching `"icon-static"`, and non-greedy `--notify-test` CLI parsing with binary unit tests (`BUG-0125`, `BUG-0126`, `BUG-0127`, `BUG-0128`; closes `FEAT-0013`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/notifications/src/lib.rs
  - components/notifications/src/ui.rs
  - components/notifications/src/main.rs
READ_ONLY_REFS:
  - components/notifications/Cargo.toml:1-26 (crate dependencies and gtk4-ui feature)
  - components/notifications/README.md:1-100 (documented CLI options and D-Bus capabilities)
  - .rocket/components/notifications.toml:1-55 (component boundary and FEAT-0013 / BUG-0125..BUG-0128)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/notifications/Cargo.toml`, `components/notifications/Cargo.lock`, `components/notifications/README.md`, any other component crate, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Ensure `ControlRequest::History` succeeds at default `max_history = 50`, multi-action notification cards never overflow `MIN_CARD_WIDTH_PX` (`320px`), `app_icon` renders in the card UI matching the advertised `"icon-static"` capability, and `tycho-notifications` CLI flag parsing handles `--notify-test` followed by flags with full unit test coverage.

Contract & Behavior:
  1. `components/notifications/src/lib.rs` (`BUG-0125`):
     - Keep `pub const MAX_CONTROL_LINE_BYTES: usize = 16_384;` as the incoming request frame cap (both client request send check and server `handle_control_client` read bound).
     - Add `pub const MAX_CONTROL_RESPONSE_BYTES: usize = 524_288;` (512 KiB) as the control socket response frame cap.
     - Update `send_control_request` to read the daemon response with `read_bounded_line(&stream, MAX_CONTROL_RESPONSE_BYTES)` so full 50-entry `ControlRequest::History` JSON responses succeed instead of returning `NotificationError::FrameTooLarge`.
     - Reject responses exceeding `MAX_CONTROL_RESPONSE_BYTES` with `NotificationError::FrameTooLarge`, and ensure the error message does not falsely claim `16_384` when a response exceeds `MAX_CONTROL_RESPONSE_BYTES`.
  2. `components/notifications/src/ui.rs` (`BUG-0126`, `BUG-0127`):
     - Extend `FormattedCard` with `pub app_icon: Option<String>` populated by `format_notification_card` from `record.app_icon` (control-char sanitized & trimmed; `None` if empty).
     - Add unconditional helpers (available under both default and `--no-default-features`):
       - `#[derive(Debug, Clone, PartialEq, Eq)] pub enum NotificationIconSource { FilePath(PathBuf), ThemeName(String) }`.
       - `pub fn resolve_notification_icon(app_icon: &str) -> Option<NotificationIconSource>`: trims `app_icon`; returns `None` if empty; returns `Some(NotificationIconSource::FilePath(PathBuf::from(trimmed)))` when `Path::new(trimmed).is_absolute() && Path::new(trimmed).is_file()`; otherwise returns `Some(NotificationIconSource::ThemeName(trimmed.to_owned()))`.
       - `pub fn max_actions_per_row(width_px: i32) -> u32`: returns `2` when `width_px.max(MIN_CARD_WIDTH_PX) <= 360`, and `3` otherwise.
     - Update `NOTIFICATIONS_CSS` so zero-animation rules (`transition: none;` and `animation: none;`) also cover `.notification-actions`, `flowbox`, and `flowboxchild`.
     - In `run_notifications_daemon` (`#[cfg(feature = "gtk4-ui")]`):
       - When `card.app_icon.as_deref().and_then(resolve_notification_icon)` is `Some(source)`, prepend a `20px` `gtk4::Image` (`from_file` for `FilePath`, `from_icon_name` for `ThemeName`) to the card `header` before `app_label`.
       - Replace the single-row `gtk4::Box` for notification action buttons with a wrapping `gtk4::FlowBox` (CSS class `.notification-actions`, `SelectionMode::None`, `homogeneous(false)`, `row_spacing(4)`, `column_spacing(6)`, `min_children_per_line(1)`, `max_children_per_line(max_actions_per_row(card_width_px))`), where each action button uses an explicit `gtk4::Label` child configured with `pango::EllipsizeMode::End` and `max_width_chars` bounded so 3–4 long action buttons wrap cleanly inside `card_width_px` (`320px`) without horizontal overflow.
  3. `components/notifications/src/main.rs` (`BUG-0128`):
     - Derive `Debug, PartialEq, Eq` on `CliAction` and `CliOptions`.
     - Update `parse_args` to use a `Peekable` iterator:
       - For `--notify-test`: require `<SUMMARY>` as a non-flag argument (missing or starting with `'-'` returns `Err(NotificationError::Validation(...))`); only consume the optional `[BODY]` when `args.peek()` is `Some(next)` and `!next.starts_with('-')`, leaving any subsequent `--config`, `--control-socket`, `--help`, etc. to be parsed as flags.
       - Reject conflicting mutually exclusive action flags (e.g., `--status --dry-run` or `--dismiss-all --dnd on`) with `Err(NotificationError::Validation(...))`, while still allowing `-h`/`--help` to print help cleanly.
     - Add `#[cfg(test)] mod tests` in `components/notifications/src/main.rs` covering all CLI actions, flag orderings, and error paths.

Must still work:
  - Existing tests (`notification_store_lifecycle_replaces_urgency_expiration_and_dnd`, `notification_card_narrow_width_long_text_and_control_socket`) continue to pass.
  - `components/notifications` compiles cleanly under both default (`gtk4-ui`) and `--no-default-features` with zero warnings, zero animations, and `tycho-notifications --dry-run` exits `0`.

Drops: none

Tests:
  - `notification_control_history_large_payload_round_trip` (`components/notifications/src/lib.rs`): populates `NotificationStore` (default `max_history = 50`) with 50 notifications containing ~400-byte summary/body payloads (serialized `History` response > `16_384` bytes and < `MAX_CONTROL_RESPONSE_BYTES`), binds `ControlSocketServer` on a temp socket, sends `ControlRequest::History` via `send_control_request`, and asserts `resp.ok`, `resp.history_count == 50`, and `resp.history.len() == 50` -> assertions pass.
  - `notification_card_icon_and_action_wrapping_limits` (`components/notifications/src/ui.rs`): verifies `format_notification_card` sets `app_icon: Some(...)` when provided (stripping control chars) and `None` when empty/whitespace, verifies `resolve_notification_icon` distinguishes existing absolute files (`FilePath`) from theme icon names (`ThemeName`) and empty strings (`None`), and verifies `max_actions_per_row(320) == 2` and `max_actions_per_row(420) == 3` -> assertions pass.
  - `notifications_cli_parses_flags_and_notify_test_boundaries` (`components/notifications/src/main.rs`): verifies defaults (`RunDaemon`), `-h`/`--help`, `--dry-run`, `--status`, `--dnd on|off|toggle`, `--dismiss-all`, `--notify-test "Summary"` alone, `--notify-test "Summary" "Body"`, `--notify-test "Summary" --config /tmp/example.toml` (leaving `body` empty and setting `config_path`), `--notify-test "Summary" --help`, and rejection of `--notify-test --config /tmp/example.toml`, invalid `--dnd`, conflicting actions (`--status --dry-run`), missing option values, and unknown flags -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/notifications && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet -- --dry-run >/dev/null) && grep -qE 'fn notification_control_history_large_payload_round_trip' components/notifications/src/lib.rs && grep -qE 'fn notification_card_icon_and_action_wrapping_limits' components/notifications/src/ui.rs && grep -qE 'fn notifications_cli_parses_flags_and_notify_test_boundaries' components/notifications/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 4AC: Harden `components/osd` Compositor IPC Reconnect Backoff and Binary CLI Parser Tests

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 4AC: Harden `components/osd` to eliminate the tight 100% CPU reconnect spin loop when `TYCHO_COMPOSITOR_SOCK` connects then closes/errors and add binary CLI parser unit tests (`BUG-0119`, `BUG-0128`; closes `FEAT-0014`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/osd/src/ui.rs
  - components/osd/src/main.rs
READ_ONLY_REFS:
  - components/osd/Cargo.toml:1-25 (crate dependencies and gtk4-ui feature)
  - components/osd/src/lib.rs:1-120 (OsdConfig, OsdError, CapsLockTracker, read_bounded_line, MAX_OSD_LINE_BYTES, IPC_PROTOCOL_VERSION)
  - components/bar/src/ui.rs:268-365 (reference interruptible backoff pattern for compositor SubscribeEvents loop)
  - .rocket/components/osd.toml:1-39 (component boundary and FEAT-0014 / BUG-0119)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/osd/Cargo.toml`, `components/osd/Cargo.lock`, `components/osd/src/lib.rs`, `components/osd/README.md`, any other component crate, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Guarantee bounded exponential reconnect backoff on every `TYCHO_COMPOSITOR_SOCK` disconnect/EOF/error path in `tycho-osd` (zero 100% CPU spin loops) and add automated unit tests for `tycho-osd` binary CLI parsing.

Contract & Behavior:
  1. `components/osd/src/ui.rs` (`BUG-0119`):
     - Define unconditional public backoff constants and helpers (available under both default and `--no-default-features`):
       - `pub const IPC_RECONNECT_INITIAL_MS: u64 = 250;`
       - `pub const IPC_RECONNECT_MAX_MS: u64 = 2_000;`
       - `pub fn next_reconnect_backoff_ms(current_ms: u64, received_valid_frame: bool) -> u64`: returns `IPC_RECONNECT_INITIAL_MS` if `received_valid_frame` is `true`, otherwise returns `current_ms.max(IPC_RECONNECT_INITIAL_MS).saturating_mul(2).min(IPC_RECONNECT_MAX_MS)`.
       - `pub fn run_compositor_ipc_session_loop_with_backoff<F>(comp_sock: &Path, stop: &AtomicBool, initial_backoff: Duration, max_backoff: Duration, mut on_event: F)` where `F: FnMut(OsdEvent) -> bool` (returning `false` stops the loop cleanly, e.g. when channel receiver drops).
     - Session loop contract:
       - Exits promptly when `stop.load(Ordering::Acquire)` is `true` (interruptible sleep chunks, plus bounded read timeout e.g. `250ms`–`500ms` so `WouldBlock`/`TimedOut` loops re-check `stop` without disconnecting).
       - On `UnixStream::connect(comp_sock)` success: writes `SubscribeEvents\n` with a bounded write timeout and reads lines via `read_bounded_line(&mut reader, MAX_OSD_LINE_BYTES)`.
       - Tracks `received_valid_frame`: sets it to `true` only after reading a valid non-empty JSON frame (forwarding `CapsLockTracker::handle_compositor_event_line` events to `on_event`, stopping if `on_event` returns `false`).
       - Whenever the `Ok(stream)` branch ends for **any** reason (write error, immediate EOF `Ok(None)`, oversized frame `Err(OsdError::FrameTooLarge)`, or read I/O error), sleeps for the current backoff duration (interruptibly checking `stop`) before attempting the next `UnixStream::connect`, and updates backoff: resets to `initial_backoff` only if `received_valid_frame` was `true`, otherwise doubles up to `max_backoff`.
       - On `UnixStream::connect` `Err(_)`: sleeps interruptibly for the current backoff and doubles up to `max_backoff`.
     - In `run_osd_daemon` (`#[cfg(feature = "gtk4-ui")]`): replace the inline reconnect loop with `run_compositor_ipc_session_loop_with_backoff` driven by a shared `stop_ipc: Arc<AtomicBool>` using `IPC_RECONNECT_INITIAL_MS` / `IPC_RECONNECT_MAX_MS`, setting `stop_ipc.store(true, Ordering::Release)` on `window.connect_close_request` / `window.connect_destroy` and after `main_loop.run()`.
  2. `components/osd/src/main.rs` (`BUG-0128`):
     - Derive `Debug, PartialEq, Eq` on `CliArgs`.
     - Reject mutually exclusive `--send` and `--once` when specified together with `Err(OsdError::Validation(...))`, while preserving `--dry-run --once <JSON>` as valid.
     - Add `#[cfg(test)] mod tests` in `components/osd/src/main.rs` covering CLI parsing and error paths.

Must still work:
  - Existing tests (`osd_envelope_wire_compat_caps_lock_dedup_and_expiry`, `osd_presentation_narrow_width_long_text_and_socket_round_trip`) continue to pass.
  - `components/osd` compiles cleanly under both default (`gtk4-ui`) and `--no-default-features` with zero warnings, zero animations, and `tycho-osd --dry-run` exits `0`.

Drops: none

Tests:
  - `osd_compositor_ipc_eof_backoff_avoids_spin_loop` (`components/osd/src/ui.rs`): verifies `next_reconnect_backoff_ms` progression (`250 -> 500 -> 1000 -> 2000 -> 2000` and reset to `250` when `received_valid_frame = true`), then binds a local `UnixListener` that immediately accepts and closes connections (EOF), runs `run_compositor_ipc_session_loop_with_backoff` for ~140ms with `initial_backoff = 30ms` and `max_backoff = 120ms`, sets `stop = true`, joins the thread cleanly, and asserts total accepted connections is `>= 1` and `<= 4` (proving bounded backoff instead of a tight spin loop) -> assertions pass.
  - `osd_cli_parses_flags_and_rejects_conflicts` (`components/osd/src/main.rs`): verifies default args, `-h`/`--help`, `--config`, `--socket`, `--compositor-socket`, `--send <JSON>`, `--once <JSON>`, `--dry-run --once <JSON>`, `--stdin`, rejection of `--send` + `--once` together, missing flag values, and unknown arguments -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/osd && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo run --quiet -- --dry-run >/dev/null) && grep -qE 'fn osd_compositor_ipc_eof_backoff_avoids_spin_loop' components/osd/src/ui.rs && grep -qE 'fn osd_cli_parses_flags_and_rejects_conflicts' components/osd/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 5A: Implement Standalone `components/tycho-files` Async Filesystem Core

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5A: Create the standalone `components/tycho-files` Rust library crate (`tycho-files` / `tycho_files`) with async `tokio::fs` directory & Miller-column indexing, copy/move/delete/FreeDesktop Trash, cycle-safe bulk rename, `.tar`/`.tar.gz`/`.zip` archive inspection, and `/proc/mounts` `udisks2` mount discovery + `tycho-removable-media-ctl` runner (`D10`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-files/Cargo.toml (NEW)
  - components/tycho-files/Cargo.lock (NEW)
  - components/tycho-files/src/lib.rs (NEW)
  - components/tycho-files/src/fs_core.rs (NEW)
  - components/tycho-files/src/ops.rs (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:27-35,82,130 (D10 tycho-files scope, zero Lua/DDS bloat, udisks2 & Kitty Graphics contract)
  - components/tycho-files/README.md:1-19 (component boundaries and out-of-scope rules)
  - components/removable-media/README.md:9-33 (mount root /run/media/<user>/<label> and tycho-removable-media-ctl CLI contract)
  - .rocket/components/tycho-files.toml:1-32 (component manifest, parent_id = "desktop", relative_path)
  - components/tycho-control/Cargo.toml:1-26 (offline-cached crate version conventions)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Never create a root `Cargo.toml` workspace. Do not add Wayland, Smithay, GTK, Lua, or DDS dependencies to `components/tycho-files/Cargo.toml`. Do not modify `components/tycho-files/README.md`, `components/tycho-files/nebulous.component.toml`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide a fast, pure-Rust, zero-Lua/zero-DDS async filesystem core crate under `components/tycho-files/` that powers concurrent Miller-column browsing, safe file operations (copy, move, permanent delete, FreeDesktop.org Trash + restore, cycle-safe bulk rename), archive inspection, and `udisks2`/`removable-media` mount management.

Contract & Behavior:
  1. `components/tycho-files/Cargo.toml` & `Cargo.lock`:
     - Standalone package `name = "tycho-files"`, `version = "0.1.0"`, `edition = "2021"`, `[lib] name = "tycho_files" path = "src/lib.rs"` (binary `src/main.rs` is added in `STEP 5B`).
     - Offline-cached dependencies only: `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `toml = "0.8"`, `thiserror = "2"`, `chrono = "0.4"`, `percent-encoding = "2"`, `tokio = { version = "1", features = ["rt-multi-thread", "fs", "sync", "time", "macros", "io-util"] }`, `tar = { version = "0.4", default-features = false }`, `flate2 = { version = "1", default-features = false, features = ["rust_backend"] }`, and `[dev-dependencies] tempfile = "3"`.
     - Zero Lua, zero `ya`/DDS, zero Wayland/Smithay/GTK/C-zlib dependencies.
  2. `components/tycho-files/src/lib.rs`:
     - Export `pub mod fs_core;`, `pub mod ops;`, and re-export core public types.
     - Define `pub const FILES_CONTRACT_VERSION: u32 = 1;`.
     - Define `#[derive(Debug, Error)] pub enum FilesError` with variants: `Io(#[from] std::io::Error)`, `Toml(#[from] toml::de::Error)`, `Json(#[from] serde_json::Error)`, `InvalidPath(String)`, `DestinationExists(PathBuf)`, `Conflict(String)`, `BulkRenameMismatch { expected: usize, actual: usize }`, `Archive(String)`, `Mount(String)`, `Validation(String)`.
     - Define `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum SortKey { Name, Size, Modified, Extension }`.
     - Define `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct FilesConfig` with `#[serde(default)]` fields: `show_hidden: bool` (`false`), `sort_by: SortKey` (`SortKey::Name`), `sort_descending: bool` (`false`), `dirs_first: bool` (`true`), `preview_max_bytes: usize` (`65_536`), `preview_max_lines: usize` (`200`), `mount_root: PathBuf` (`PathBuf::from("/run/media")`), `trash_dir: Option<PathBuf>` (`None`), `kitty_graphics: bool` (`true`). Provide `FilesConfig::load_from_str(&str)`, `FilesConfig::load_from_path(&Path)`, and `FilesConfig::validate(&self)` (rejecting `preview_max_bytes == 0`, `preview_max_lines == 0`, or empty `mount_root`).
  3. `components/tycho-files/src/fs_core.rs`:
     - Define `FileEntry` (`name: String`, `path: PathBuf`, `is_dir: bool`, `is_symlink: bool`, `symlink_target: Option<PathBuf>`, `size: u64`, `modified_epoch_secs: i64`, `is_hidden: bool`, `extension: Option<String>`, `permissions_mode: u32`), `DirListing` (`dir: PathBuf`, `entries: Vec<FileEntry>`, `total_count: usize`, `filtered_count: usize`), `FilterQuery` (`text: String`, `show_hidden: bool`, `sort_by: SortKey`, `sort_descending: bool`, `dirs_first: bool`), and `MillerSnapshot` (`parent: Option<DirListing>`, `current: DirListing`, `preview_dir: Option<DirListing>`).
     - `pub async fn index_directory(dir: &Path, query: &FilterQuery) -> Result<DirListing, FilesError>`: reads entries asynchronously via `tokio::fs::read_dir`, uses `tokio::fs::symlink_metadata` (and `tokio::fs::metadata` only to check symlink-to-directory target without failing on broken symlinks), filters dotfiles when `!query.show_hidden`, applies case-insensitive substring filter on `name` when `!query.text.is_empty()`, and sorts deterministically (`dirs_first` applied before `sort_by`/`sort_descending`, with case-insensitive then exact `name` tie-breaking).
     - `pub async fn index_miller_columns(current_dir: &Path, selected_path: Option<&Path>, query: &FilterQuery) -> Result<MillerSnapshot, FilesError>`: concurrently indexes `parent` (if `current_dir.parent()` exists; parent listing ignores `query.text` filter so ancestor context stays intact while respecting `show_hidden`/sort), `current_dir`, and `preview_dir` (when `selected_path` is a directory, ignoring `query.text` filter).
     - `pub struct IndexWorker` with `pub fn spawn() -> Self`, `pub fn request(&self, current_dir: PathBuf, selected_path: Option<PathBuf>, query: FilterQuery) -> u64` (returns monotonically increasing generation ID and supersedes/cancels older pending work), and `pub fn try_recv(&mut self) -> Option<(u64, Result<MillerSnapshot, FilesError>)>` plus `pub async fn recv(&mut self) -> Option<(u64, Result<MillerSnapshot, FilesError>)>` so the TUI never blocks on slow directories.
  4. `components/tycho-files/src/ops.rs`:
     - `CopyConflictPolicy { Error, Overwrite, AutoRename }`:
       - `pub async fn copy_entries(sources: &[PathBuf], dest_dir: &Path, policy: CopyConflictPolicy) -> Result<Vec<PathBuf>, FilesError>`: validates `dest_dir` is a directory, recursively copies files, directories, and symlinks (recreating symlinks without traversing cycles), rejects copying a directory into itself or any of its descendants (`FilesError::InvalidPath`), and resolves collisions per `policy` (`AutoRename` produces `stem (1).ext`, `stem (2).ext` or `name (1)` for extensionless/dir entries).
       - `pub async fn move_entries(sources: &[PathBuf], dest_dir: &Path, policy: CopyConflictPolicy) -> Result<Vec<PathBuf>, FilesError>`: enforces the same self/descendant guard and conflict policy, attempts fast `tokio::fs::rename` first, and falls back to recursive copy + remove on cross-device (`EXDEV`) errors without deleting source if copy fails.
       - `pub async fn delete_entries_permanent(paths: &[PathBuf]) -> Result<usize, FilesError>`: rejects empty paths or `/` (`FilesError::InvalidPath`), removes files/symlinks via `remove_file` and directories via `remove_dir_all`.
     - FreeDesktop.org Trash:
       - `pub struct TrashedItem { pub original_path: PathBuf, pub trash_file_path: PathBuf, pub trash_info_path: PathBuf }`
       - `pub async fn trash_entries(paths: &[PathBuf], trash_root: &Path) -> Result<Vec<TrashedItem>, FilesError>`: creates `<trash_root>/files` and `<trash_root>/info`, rejects `/` or paths inside `trash_root`, picks a collision-free name, writes `<trash_root>/info/<name>.trashinfo` atomically (`[Trash Info]\nPath=<percent-encoded original path>\nDeletionDate=YYYY-MM-DDTHH:MM:SS\n`), moves the entry into `<trash_root>/files/<name>` (with cross-device fallback), and rolls back (removes `.trashinfo`) if moving fails so no half-trashed state remains.
       - `pub async fn restore_trashed_item(item: &TrashedItem) -> Result<PathBuf, FilesError>`: rejects if `item.original_path` already exists (`FilesError::DestinationExists`), ensures parent dir exists, moves file back, and removes `item.trash_info_path`.
     - Bulk Rename:
       - `pub struct RenamePlanEntry { pub from: PathBuf, pub to: PathBuf }`
       - `pub fn plan_bulk_rename(sources: &[PathBuf], new_names: &[String]) -> Result<Vec<RenamePlanEntry>, FilesError>`: validates `sources.len() == new_names.len()` (`BulkRenameMismatch`), rejects empty names, `.`/`..`, names containing `/` or `\` or NUL (`InvalidPath`), and duplicate target paths (`Conflict`); skips unchanged entries (`from == to`).
       - `pub async fn execute_bulk_rename(plan: &[RenamePlanEntry]) -> Result<Vec<PathBuf>, FilesError>`: validates no destination outside the plan's own source set already exists (`DestinationExists`), executes two-phase temp-name staging (`from -> temp` then `temp -> to`) so cyclic swaps (`a -> b`, `b -> a`) and chains (`a -> b`, `b -> c`) succeed atomically with best-effort rollback on staging failure.
     - Pure-Rust Archive Inspection:
       - `pub struct ArchiveEntry { pub path: String, pub size: u64, pub is_dir: bool }`
       - `pub struct ArchiveSummary { pub format: String, pub entries: Vec<ArchiveEntry>, pub total_entries: usize, pub truncated: bool }`
       - `pub fn inspect_archive(path: &Path, max_entries: usize) -> Result<ArchiveSummary, FilesError>`: inspects `.tar`, `.tar.gz`/`.tgz` (via `tar` + `flate2::read::GzDecoder`), and `.zip` (pure-Rust End-Of-Central-Directory `0x06054b50` + Central Directory `0x02014b50` reader with strict bounds checks, supporting stored and deflate metadata without external `zip` crate). Enforces `max_entries` cap and sets `truncated = true` when exceeded; rejects malformed/unsupported archives with `FilesError::Archive`.
     - `udisks2` / `removable-media` Mount Discovery & Actions:
       - `pub struct MountEntry { pub device: String, pub mount_point: PathBuf, pub fs_type: String, pub label: String, pub removable: bool }`
       - `pub fn parse_proc_mounts(content: &str, mount_root: &Path) -> Vec<MountEntry>`: parses Linux `/proc/mounts` lines, unescapes octal escapes (`\040`, `\011`, `\012`, `\134`), marks entries under `mount_root` (e.g. `/run/media/testuser/USB_DRIVE`) as `removable = true` with `label` derived from the mount-point basename, and sorts deterministically by `mount_point`.
       - `pub fn discover_mounts(proc_mounts_path: &Path, mount_root: &Path) -> Result<Vec<MountEntry>, FilesError>`.
       - `pub trait MountActionRunner`: `mount_device(&self, device: &str) -> Result<String, FilesError>`, `unmount_device(&self, device: &str) -> Result<String, FilesError>`, `eject_device(&self, device: &str) -> Result<String, FilesError>`.
       - `pub struct SystemMountRunner { ctl_bin: PathBuf }` (default `"tycho-removable-media-ctl"`): validates block device path (`^/dev/[A-Za-z0-9._:+/-]+$` without `..` matching `removable-media` contract) before invoking `<ctl_bin> <mount|unmount|eject> <device>`.

Must still work:
  - Zero root `Cargo.toml` workspace exists; `rktb --path . audit --strict` remains green with zero `[ERROR]` and zero `[WARN] HierarchyDrift`.
  - No other component crate is modified.

Drops: none

Tests:
  - `tycho_files_async_indexing_miller_and_worker_supersede` (`components/tycho-files/src/fs_core.rs`): creates a temp directory tree with hidden files, regular files, subdirectories, and a broken symlink; verifies `index_directory` hides dotfiles by default, exposes them when `show_hidden = true`, filters case-insensitively, sorts `dirs_first` across `SortKey::{Name, Size, Modified, Extension}`, never errors on broken symlinks; verifies `index_miller_columns` returns parent/current/preview listings; and verifies `IndexWorker` delivers the latest generation snapshot cleanly -> assertions pass.
  - `tycho_files_copy_move_trash_bulk_rename_and_archives` (`components/tycho-files/src/ops.rs`): tests recursive `copy_entries` with `AutoRename` & self-copy rejection, `move_entries`, `delete_entries_permanent` root-path rejection, `trash_entries` `.trashinfo` format + `restore_trashed_item` round-trip, `plan_bulk_rename` + `execute_bulk_rename` cyclic swap (`alpha.txt <-> beta.txt`) and invalid-name rejection, `inspect_archive` on synthetic `.tar`, `.tar.gz`, and `.zip` archives (including `truncated = true` cap), and `parse_proc_mounts` (with `\040` escaped mount point `/run/media/testuser/Backup\040Drive`) + device-path validation in `SystemMountRunner` -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-files && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'fn tycho_files_async_indexing_miller_and_worker_supersede' components/tycho-files/src/fs_core.rs && grep -qE 'fn tycho_files_copy_move_trash_bulk_rename_and_archives' components/tycho-files/src/ops.rs && grep -qE 'pub struct IndexWorker' components/tycho-files/src/fs_core.rs && grep -qE 'pub fn inspect_archive' components/tycho-files/src/ops.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5B: Implement `components/tycho-files` Kitty Graphics Previewer, `ratatui` Miller-Column TUI & CLI

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5B: Add the Kitty Graphics Protocol preview engine, `ratatui` 3-column Miller-column TUI with full keyboard & mouse parity, `tycho-files` CLI binary, and updated README to `components/tycho-files/` (`D10`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-files/Cargo.toml
  - components/tycho-files/Cargo.lock
  - components/tycho-files/src/lib.rs
  - components/tycho-files/src/preview.rs (NEW)
  - components/tycho-files/src/tui.rs (NEW)
  - components/tycho-files/src/main.rs (NEW)
  - components/tycho-files/README.md
READ_ONLY_REFS:
  - components/tycho-files/src/fs_core.rs:1-220 (FileEntry, DirListing, FilterQuery, MillerSnapshot, IndexWorker)
  - components/tycho-files/src/ops.rs:1-220 (copy_entries, move_entries, delete_entries_permanent, trash_entries, plan_bulk_rename, execute_bulk_rename, inspect_archive, discover_mounts, MountEntry, MountActionRunner)
  - components/tycho-control/Cargo.toml:19-26 (ratatui 0.29 and crossterm 0.28 offline-cached versions)
  - components/tycho-control/src/tui.rs:1-140 (reference headless TestBackend narrow 60x18 layout and keyboard test style)
  - docs/DE_ARCHITECTURE.md:32,82,130 (D10 Kitty Graphics Protocol previews in rio, zero Lua/DDS bloat)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-files/src/fs_core.rs` or `components/tycho-files/src/ops.rs`, any other component crate, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Never add Wayland, Smithay, GTK, Lua, or DDS dependencies.

[PRE_GATE]
test -f components/tycho-files/Cargo.toml && test -f components/tycho-files/src/fs_core.rs && test -f components/tycho-files/src/ops.rs && grep -qE 'pub struct IndexWorker' components/tycho-files/src/fs_core.rs

[MUTATION_SPEC]
Goal: Deliver the complete runnable `tycho-files` binary featuring a responsive 3-column `ratatui` Miller-column TUI with keyboard+mouse parity, Kitty Graphics Protocol inline image previews for `rio`, live filtering, file operations, `udisks2` mount drawer, and `--chooser-file`/`--list-json`/`--inspect`/`--dry-run` CLI modes.

Contract & Behavior:
  1. `components/tycho-files/Cargo.toml` & `Cargo.lock`:
     - Add `[[bin]] name = "tycho-files" path = "src/main.rs"`.
     - Add offline-cached dependencies: `ratatui = "0.29"`, `crossterm = "0.28"`, `base64 = "0.22"`, `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "gif", "webp"] }`.
     - Update `components/tycho-files/src/lib.rs` to export `pub mod preview;` and `pub mod tui;`.
  2. `components/tycho-files/src/preview.rs`:
     - `pub const KITTY_CHUNK_SIZE: usize = 4096;`
     - `pub fn detect_kitty_graphics_support<F>(get_env: F) -> bool where F: Fn(&str) -> Option<String>`: returns `true` when `KITTY_WINDOW_ID` is non-empty, `TERM` contains `kitty` or `rio` or `ghostty`, or `TERM_PROGRAM` (case-insensitive) matches `rio`, `kitty`, `wezterm`, or `ghostty`; returns `false` inside plain `dumb`/`linux` consoles unless overridden.
     - `pub fn encode_kitty_graphics_png(png_bytes: &[u8], cols: u16, rows: u16) -> Result<String, FilesError>`: base64-encodes `png_bytes` and emits valid Kitty Graphics Protocol APC escape sequences (`\x1b_G...` terminated by `\x1b\\`) split into `<= KITTY_CHUNK_SIZE` base64 chunks, with first chunk header `a=T,f=100,t=d,c=<cols>,r=<rows>,q=2,m=<0|1>` and continuation chunks `m=<0|1>;<payload>`; rejects empty input or `cols == 0 || rows == 0` with `FilesError::Validation`.
     - `pub fn clear_kitty_graphics_sequence() -> &'static str`: returns `"\x1b_Ga=d,d=A,q=2\x1b\\"`.
     - `pub enum PreviewContent`: `Directory(Vec<FileEntry>)`, `Text { lines: Vec<String>, truncated: bool, total_bytes: u64 }`, `Archive(ArchiveSummary)`, `Image { width: u32, height: u32, format: String, kitty_sequence: Option<String>, fallback_lines: Vec<String> }`, `Binary { size: u64, summary: String }`, `Empty`, `Error(String)`.
     - `pub fn build_preview(path: &Path, config: &FilesConfig, preview_cols: u16, preview_rows: u16, kitty_enabled: bool) -> PreviewContent`: classifies directories, archive extensions (`.tar`, `.tar.gz`, `.tgz`, `.zip` via `inspect_archive`), images (`.png`, `.jpg`, `.jpeg`, `.gif`, `.webp` decoded via `image::ImageReader` with aspect-preserving thumbnail scaling to fit `preview_cols`/`preview_rows` and emitting `kitty_sequence` when `kitty_enabled && config.kitty_graphics`, plus readable metadata `fallback_lines` when Kitty Graphics is disabled), UTF-8 text files bounded by `config.preview_max_bytes` & `config.preview_max_lines` (stripping control/escape chars so terminal injection is impossible), and binary files (showing byte size and magic summary).
  3. `components/tycho-files/src/tui.rs`:
     - Container layout tree (built top-down):
       - Root vertical split: `Header` (`1` row: current path, sort mode, filter badge, mount indicator) -> `Body` (`Min(5)`) -> `Status/Footer` (`1` row: selection count, yank/cut clipboard count, key hints, or active prompt/status message).
       - `Body` horizontal split:
         - Wide terminals (`width >= 90`): 3 Miller columns — `Parent` (`20%`) | `Current` (`40%`) | `Preview` (`40%`).
         - Medium terminals (`64 <= width < 90`): 2 columns — `Current` (`50%`) | `Preview` (`50%`).
         - Narrow terminals (`width < 64`, tested at `60x18`): compact 2-pane or single-column `Current` (`60%`) | `Preview` (`40%`) (or `Current` 100% if `width < 48`) with safe middle/end ellipsis truncation for long filenames so zero panics or clipped panics occur.
       - Optional `Mounts` overlay/drawer (`m` toggle) displaying discovered `MountEntry` items (`removable` badge, label, mount point, device) with `Enter` to jump to mount point and `e` to eject via `MountActionRunner`.
     - `pub struct LayoutRegions { pub parent: Option<Rect>, pub current: Rect, pub preview: Option<Rect>, pub mounts: Option<Rect> }` recorded on every render pass for accurate mouse hit-testing.
     - `pub enum InputMode { Normal, Filter, ConfirmDelete, Rename { targets: Vec<PathBuf>, input: String }, Mounts }`
     - `pub struct FilesApp`: holds current directory, `MillerSnapshot`, `selected_index`, `marked: BTreeSet<PathBuf>`, clipboard (`Copy` / `Cut` paths), `FilterQuery`, `PreviewContent`, `mounts: Vec<MountEntry>`, `mounts_selected: usize`, `mode: InputMode`, `status_message: String`, `chosen_paths: Vec<PathBuf>`, `should_quit: bool`, and `last_regions: LayoutRegions`.
     - Keyboard & mouse parity (`handle_key_event(&mut self, key: KeyEvent)` and `handle_mouse_event(&mut self, mouse: MouseEvent)`):
       - Keys: `j`/`Down`, `k`/`Up`, `g`/`G` (top/bottom), `h`/`Left` (parent), `l`/`Right`/`Enter` (enter directory or choose/open file), `.` (toggle hidden), `/` (enter `Filter` mode, live substring filter, `Enter` keeps filter, `Esc` clears), `Space` (toggle mark on selected entry), `y` (yank marked or selected for copy), `x` (cut marked or selected for move), `p` (paste via async op), `d` (send marked/selected to FreeDesktop Trash), `D` (enter `ConfirmDelete` requiring explicit `y` confirmation), `r` (rename single entry or comma/newline-delimited bulk rename), `m` (toggle `Mounts` drawer), `s` (cycle `SortKey`), `q`/`Ctrl+C` (quit).
       - Mouse: left-click inside `current` selects clicked row (clicking already-selected directory enters it); left-click inside `parent` navigates to clicked parent sibling; left-click inside `mounts` selects/jumps; scroll wheel `ScrollUp`/`ScrollDown` moves selection inside hovered pane; right-click inside `current` toggles mark on clicked row.
     - `pub fn draw_files_app(frame: &mut Frame<'_>, app: &mut FilesApp)` updates `app.last_regions` and renders zero-animation crisp blocks/lists/preview.
     - `pub fn run_tui(...) -> Result<Vec<PathBuf>, FilesError>` drives `crossterm` alternate screen + mouse capture + `IndexWorker` async updates + Kitty Graphics APC write/clear outside `ratatui` cell buffer when `kitty_enabled` is true, restoring terminal state unconditionally on exit/error.
  4. `components/tycho-files/src/main.rs`:
     - CLI parser (`CliArgs` with `#[derive(Debug, PartialEq, Eq)]`, `-h`/`--help` short-circuiting immediately):
       - `[PATH]` (optional starting directory, default `.`)
       - `--config <PATH>`
       - `--mount-root <PATH>`
       - `--chooser-file <PATH>` (writes newline-separated selected paths on exit)
       - `--list-json` (indexes starting directory and prints `DirListing` JSON, exits `0`)
       - `--inspect <ARCHIVE>` (prints `ArchiveSummary` JSON, exits `0`)
       - `--dry-run` (prints effective config, Kitty Graphics detection result, discovered mounts count, and initial `DirListing` summary, exits `0`)
       - Reject mutually exclusive action modes (`--list-json` + `--inspect`, `--list-json` + `--dry-run`, `--inspect` + `--dry-run`), missing flag values, extra positional args, and unknown flags with `FilesError::Validation`.
  5. `components/tycho-files/README.md`:
     - Update with full architecture, CLI flags, keyboard & mouse controls, Kitty Graphics / `rio` integration, `udisks2` / `removable-media` mount workflow, and build/test commands.

Must still work:
  - All `STEP 5A` unit tests in `fs_core.rs` and `ops.rs` continue to pass unchanged.
  - `components/tycho-files` stays completely independent (no root Cargo workspace, zero Lua/DDS/Wayland/Smithay/GTK dependencies).

Drops: none

Tests:
  - `tycho_files_kitty_graphics_and_preview_classification` (`components/tycho-files/src/preview.rs`): verifies `detect_kitty_graphics_support` returns `true` for `TERM_PROGRAM=rio` and `KITTY_WINDOW_ID=1` and `false` for `TERM=dumb`; verifies `encode_kitty_graphics_png` produces valid chunked `\x1b_Ga=T,f=100,t=d,...\x1b\\` frames with `m=1` continuations and final `m=0` for payloads exceeding `KITTY_CHUNK_SIZE`; generates a real synthetic PNG in a temp dir and verifies `build_preview` emits `PreviewContent::Image` with `kitty_sequence.is_some()` when enabled and `None` + metadata fallback when disabled, classifies UTF-8 text (stripping ANSI/control chars), classifies `.tar` archives, and classifies binary files -> assertions pass.
  - `tycho_files_tui_miller_narrow_keyboard_and_mouse_parity` (`components/tycho-files/src/tui.rs`): renders `FilesApp` via `ratatui::backend::TestBackend` at both wide `120x36` (3 Miller columns populated) and narrow `60x18` with a 90-character filename (asserting zero panic, current path + truncated filename visible inside `last_regions.current`); exercises real `handle_key_event` (`j`/`k`/`Space`/`/` filter/`m` mounts/`s` sort/`q` quit) and real `handle_mouse_event` (left-click row select, right-click mark toggle, scroll wheel up/down inside `last_regions.current`) -> assertions pass.
  - `tycho_files_cli_parses_flags_and_rejects_conflicts` (`components/tycho-files/src/main.rs`): verifies defaults, `[PATH]`, `--config`, `--mount-root`, `--chooser-file`, `--list-json`, `--inspect`, `--dry-run`, `-h`/`--help` short-circuiting even alongside conflicting flags, and rejection of conflicting action flags, missing values, extra positionals, and unknown flags -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-files && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo run --quiet -- --dry-run . >/dev/null) && grep -qE 'fn tycho_files_kitty_graphics_and_preview_classification' components/tycho-files/src/preview.rs && grep -qE 'fn tycho_files_tui_miller_narrow_keyboard_and_mouse_parity' components/tycho-files/src/tui.rs && grep -qE 'fn tycho_files_cli_parses_flags_and_rejects_conflicts' components/tycho-files/src/main.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5C: Switch Default `file_manager` Slot to `tycho-files` Across `tycho-control`, `tui-suite`, and `launcher`

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5C: Replace the temporary Phase 4 `yazi` default for the `file_manager` slot with `tycho-files` across `components/tycho-control`, `components/tui-suite`, and `components/launcher` while preserving declarative user overrides (`D10`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-control/src/slots.rs
  - components/tycho-control/README.md
  - components/tui-suite/config/slots.toml
  - components/tui-suite/bin/tycho-tui-suite-verify.sh
  - components/tui-suite/README.md
  - components/launcher/src/lib.rs
  - components/launcher/src/spotlight.rs
READ_ONLY_REFS:
  - components/tycho-control/src/slots.rs:103-135,355-395 (SlotRegistry::default file_manager entry and default slot unit test)
  - components/tui-suite/config/slots.toml:25-31 ([slots.file_manager] definition)
  - components/tui-suite/bin/tycho-tui-suite-verify.sh:20-30,115-135 (assert_slot_entry file_manager check)
  - components/launcher/src/lib.rs:125-155 (LoadedSlots::default file_manager entry)
  - components/launcher/src/spotlight.rs:140-200 (builtin_actions File Manager action)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/desktop-compat/config/tycho-mimeapps.list`, `components/tycho-files/*`, any `Cargo.toml`/`Cargo.lock`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/tycho-files/src/main.rs && grep -qE 'name = "tycho-files"' components/tycho-files/Cargo.toml

[MUTATION_SPEC]
Goal: Cut over the default `file_manager` slot across all Project-Tycho slot producers and consumers from temporary `yazi` to `tycho-files` while ensuring user overrides in `slots.toml` / `user.d/*.toml` continue to swap the file manager cleanly.

Contract & Behavior:
  1. `components/tycho-control/src/slots.rs` & `components/tycho-control/README.md`:
     - Update `SlotRegistry::default()` entry `"file_manager"` from `"yazi"` to `"tycho-files"` with description `"Custom pure-Rust TUI file manager with Kitty Graphics previews (D10)"` (preserving `category = SlotCategory::App` and `args = []`).
     - Update the unit test in `components/tycho-control/src/slots.rs` to assert `defaults.get("file_manager").map(|s| s.command.as_str()) == Some("tycho-files")`.
     - Update the slot table in `components/tycho-control/README.md` to document `tycho-files` as the default `file_manager` slot.
  2. `components/tui-suite/config/slots.toml`, `components/tui-suite/bin/tycho-tui-suite-verify.sh`, & `components/tui-suite/README.md`:
     - Update `[slots.file_manager]` in `components/tui-suite/config/slots.toml` to `command = "tycho-files"` and description `"Custom pure-Rust TUI file manager with Miller columns and Kitty Graphics previews (D10)"`.
     - Update `components/tui-suite/bin/tycho-tui-suite-verify.sh` (`assert_slot_entry "file_manager" "tycho-files" "app"` and header comment) and `components/tui-suite/README.md` slot table.
  3. `components/launcher/src/lib.rs` & `components/launcher/src/spotlight.rs`:
     - Update `LoadedSlots::default()` `"file_manager"` command and `builtin_actions` fallback from `"yazi"` to `"tycho-files"`.
     - Add a unit test in `components/launcher/src/spotlight.rs` proving `builtin_actions(&LoadedSlots::default())` wraps `"tycho-files"` inside `"rio"` for `"File Manager"`, and that overriding `file_manager` (e.g. to `"lf"` via `LoadedSlots`) replaces `"tycho-files"` cleanly.

Must still work:
  - All other default slots (`rio`, `chromium`, `btop`, `bluetui`, `wiremix`, `lazygit`, `nvim`, shell/session slots) and all `user.d/*.toml` override precedence tests in `tycho-control`, `tui-suite`, and `launcher` remain untouched and pass.
  - `components/tycho-control` and `components/launcher` compile cleanly with both default (`gtk4-ui`) and `--no-default-features`.

Drops:
  - Temporary Phase 4 default `"yazi"` for the `file_manager` slot is replaced by `"tycho-files"` per `D10` (users may still override `file_manager` back to `yazi` or any other command via `tycho-control slots set file_manager <cmd>` or `user.d/*.toml`).

Tests:
  - `spotlight_file_manager_defaults_to_tycho_files_and_honors_override` (`components/launcher/src/spotlight.rs`): invokes `builtin_actions(&LoadedSlots::default())`, locates the `"File Manager"` item, asserts its command is wrapped in `"rio"` invoking `"tycho-files"`, then loads a temp `slots.toml` overriding `file_manager` to `"lf"` and asserts `"File Manager"` resolves to `"lf"` -> assertions pass.
  - Existing `tycho-control` slot default test (`components/tycho-control/src/slots.rs`) and `components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test` verify `"tycho-files"` as the canonical `file_manager` default -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-control && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features) && (cd components/launcher && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features) && components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test && grep -qE 'fn spotlight_file_manager_defaults_to_tycho_files_and_honors_override' components/launcher/src/spotlight.rs && grep -qE 'command = "tycho-files"' components/tui-suite/config/slots.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5D: Add Opt-In Pure-Rust Wayland Layer-Shell Prototype (`--features rust-ui`) to `components/osd`

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5D: Implement an opt-in, offline-buildable pure-Rust Wayland `zwlr_layer_shell_v1` + `tiny-skia` SHM renderer prototype (`--features rust-ui`, `--backend <gtk4|rust>`, `--benchmark-frames <N>`) inside `components/osd` without regressing the default `gtk4-ui` backend (`D2`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/osd/Cargo.toml
  - components/osd/Cargo.lock
  - components/osd/src/lib.rs
  - components/osd/src/rust_ui.rs (NEW)
  - components/osd/src/main.rs
READ_ONLY_REFS:
  - components/osd/src/ui.rs:15-260 (OSD_NAMESPACE, OSD_CSS color palette, OsdPresentation, present_osd_event, OsdStateMachine, run_compositor_ipc_session_loop_with_backoff)
  - components/osd/src/lib.rs:1-120 (OsdConfig, OsdError, OsdEvent, OsdEnvelope, MIN_OSD_WIDTH_PX)
  - docs/DE_ARCHITECTURE.md:16,24,125,172 (D2 GTK 4 first shell chrome + Phase 5 pure-Rust UI evaluation guardrail)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/osd/src/ui.rs` or `components/osd/README.md`, any other component crate, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`. Do not change `default = ["gtk4-ui"]` in `components/osd/Cargo.toml`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Provide a working, zero-GTK, zero-animation pure-Rust Wayland layer-shell OSD backend (`smithay-client-toolkit` + `tiny-skia` + `wayland-client`) behind an opt-in `rust-ui` Cargo feature in `components/osd`, together with a deterministic offline rasterization microbenchmark (`--benchmark-frames <N>`), enabling side-by-side empirical comparison against the default `gtk4-ui` backend.

Contract & Behavior:
  1. `components/osd/Cargo.toml` & `Cargo.lock`:
     - Preserve `default = ["gtk4-ui"]` and `gtk4-ui = ["dep:gtk4", "dep:gtk4-layer-shell"]` untouched.
     - Add optional feature `rust-ui = ["dep:smithay-client-toolkit", "dep:tiny-skia", "dep:wayland-client"]`.
     - Add offline-cached optional dependencies:
       - `smithay-client-toolkit = { version = "0.19", default-features = false, optional = true }` (MUST use `default-features = false` because `xkbcommon-0.7` is not in the offline cache and OSD uses `KeyboardInteractivity::None` with zero keyboard input).
       - `wayland-client = { version = "0.31", optional = true }`
       - `tiny-skia = { version = "0.12", default-features = false, features = ["std", "simd"], optional = true }`
     - Update `components/osd/src/lib.rs` to export `pub mod rust_ui;`.
  2. `components/osd/src/rust_ui.rs`:
     - Unconditional public constants & benchmark types (available even without `rust-ui` enabled so CLI/tests stay clean):
       - `pub const OSD_PILL_HEIGHT_PX: u32 = 64;`
       - `pub const MIN_OSD_PILL_HEIGHT_PX: u32 = 40;`
       - `#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] pub struct RustUiBenchmarkReport { pub backend: String, pub frames: u32, pub width_px: u32, pub height_px: u32, pub pixel_bytes: usize, pub total_us: u128, pub avg_us_per_frame: f64 }`
     - Under `#[cfg(feature = "rust-ui")]`:
       - `pub fn render_osd_pill_argb8888(presentation: &OsdPresentation, width_px: u32, height_px: u32) -> Result<Vec<u8>, OsdError>`: validates `width_px >= MIN_OSD_WIDTH_PX as u32` and `height_px >= MIN_OSD_PILL_HEIGHT_PX` (else `OsdError::Validation`), allocates a `tiny_skia::Pixmap`, draws the rounded dark OSD pill matching `OSD_CSS` (`#181a1f` fill, `#353b45` or `#f38ba8` alert border), renders crisp zero-dependency built-in 5x7 ASCII pixel glyphs for `presentation.title` and `presentation.value_label` (safely clipped within pill horizontal padding for narrow `240px` width and long strings), draws the progress trough (`#282d36`) + accent/muted/alert fill (`#7aa2f7` / `#6c7086` / `#f38ba8`) when `progress_fraction` is `Some(frac)`, and converts premultiplied RGBA to Wayland `wl_shm::Format::Argb8888` (little-endian BGRA) bytes of exact length `(width_px * height_px * 4) as usize`.
       - `pub fn benchmark_osd_rasterization(presentation: &OsdPresentation, width_px: u32, height_px: u32, frames: u32) -> Result<RustUiBenchmarkReport, OsdError>`: rejects `frames == 0` (`OsdError::Validation`), renders `frames` consecutive buffers via `render_osd_pill_argb8888`, and returns timing metrics with `backend = "rust-sctk-tiny-skia"`.
       - `pub fn run_rust_ui_osd_daemon(config: OsdConfig, osd_socket: PathBuf, compositor_socket: Option<PathBuf>, read_stdin: bool) -> Result<(), OsdError>`: binds the existing `OsdSocketServer`, optional stdin reader, and `run_compositor_ipc_session_loop_with_backoff` (reusing `OsdStateMachine` auto-hide with zero animations), connects to Wayland via `wayland_client::Connection::connect_to_env()`, binds `zwlr_layer_shell_v1` `Layer::Overlay` (`Anchor::BOTTOM`, `KeyboardInteractivity::None`, `namespace = OSD_NAMESPACE`, bottom margin `config.bottom_margin_px`), renders each active `OsdPresentation` into a `SlotPool` `Argb8888` SHM buffer via `render_osd_pill_argb8888`, attaches/commits instantly on updates, and detaches/unmaps the buffer when `OsdStateMachine` expires.
     - Under `#[cfg(not(feature = "rust-ui"))]`:
       - Provide stub `benchmark_osd_rasterization` and `run_rust_ui_osd_daemon` returning `Err(OsdError::Validation("tycho-osd was built without the `rust-ui` feature".to_owned()))` so `--no-default-features` and default `gtk4-ui`-only builds compile with zero warnings.
  3. `components/osd/src/main.rs`:
     - Add `#[derive(Debug, Clone, Copy, PartialEq, Eq)] enum OsdBackend { Gtk4, Rust }` and fields `backend: Option<OsdBackend>` and `benchmark_frames: Option<u32>` to `CliArgs`.
     - Parse `--backend <gtk4|rust>` (invalid value -> `OsdError::Validation`) and `--benchmark-frames <N>` (non-u32 or `0` -> `OsdError::Validation`; conflicts with `--send`).
     - Update `USAGE` to document `--backend` and `--benchmark-frames`.
     - Dispatch `--benchmark-frames <N>`: builds sample `OsdPresentation` from `--once` (or default 75% volume sample), runs `benchmark_osd_rasterization`, prints JSON report to stdout, and exits `0`.
     - Dispatch daemon mode: selects `OsdBackend::Gtk4` by default when `gtk4-ui` is enabled (falling back to `OsdBackend::Rust` when built with `--no-default-features --features rust-ui`), invoking `run_osd_daemon` for `Gtk4` and `run_rust_ui_osd_daemon` for `Rust`.
     - Update and extend `osd_cli_parses_flags_and_rejects_conflicts` in `components/osd/src/main.rs` to cover `--backend`, `--benchmark-frames`, invalid values, and `--send`/`--benchmark-frames` conflict.

Must still work:
  - Default `gtk4-ui` behavior (`cargo test --workspace`, `cargo run -- --dry-run`), `--no-default-features`, `--no-default-features --features rust-ui`, and `--all-features` all compile and pass with `-D warnings`.
  - Existing `components/osd/src/ui.rs` and `components/osd/src/lib.rs` tests pass unchanged.

Drops: none

Tests:
  - `osd_rust_ui_renders_narrow_long_text_alert_and_benchmark` (`components/osd/src/rust_ui.rs`, `#[cfg(feature = "rust-ui")]`): renders `present_osd_event` for volume (with progress bar), muted volume, and Caps Lock alert with long text at narrow `240x64` via `render_osd_pill_argb8888`, asserts exact `240 * 64 * 4` byte length, non-zero rendered pill/text/progress pixels, distinct pixel output between normal and alert states, rejection of width `< 240` or height `< 40`, and `benchmark_osd_rasterization(..., 10)` returning `frames == 10` and `pixel_bytes == 240 * 64 * 4` -> assertions pass.
  - `osd_cli_parses_flags_and_rejects_conflicts` (`components/osd/src/main.rs`): verifies all existing flags plus `--backend gtk4`, `--backend rust`, invalid `--backend`, `--benchmark-frames 50`, `--benchmark-frames 0` error, and `--send` + `--benchmark-frames` conflict rejection -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/osd && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo clippy --no-default-features --features rust-ui --all-targets -- -D warnings && cargo clippy --all-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo test --no-default-features --features rust-ui && cargo test --all-features && cargo run --quiet --no-default-features --features rust-ui -- --benchmark-frames 10 >/dev/null && cargo run --quiet -- --dry-run >/dev/null) && grep -qE 'fn osd_rust_ui_renders_narrow_long_text_alert_and_benchmark' components/osd/src/rust_ui.rs && grep -qE 'pub fn render_osd_pill_argb8888' components/osd/src/rust_ui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5E: Benchmark Pure-Rust UI Prototype & Author Phase 5A Toolkit Evaluation Report

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5E: Measure `tycho-osd` (`gtk4-ui` vs. `rust-ui` release binary size, `ldd` shared-library footprint, cold `--dry-run` `VmHWM`, and `--benchmark-frames` rasterization latency), write the Phase 5A pure-Rust UI evaluation report (`docs/baselines/phase5a-rust-ui-eval.md`), and update `components/osd/README.md` (`D2`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - docs/baselines/phase5a-rust-ui-eval.md (NEW)
  - components/osd/README.md
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:16,24,125,172 (D2 GTK 4 first + Phase 5 pure-Rust UI evaluation criteria)
  - docs/baselines/phase0-ram-vram.md:1-80 (baseline report style and formatting conventions)
  - components/osd/Cargo.toml:1-35 (gtk4-ui and rust-ui feature definitions)
  - components/osd/src/rust_ui.rs:1-120 (RustUiBenchmarkReport and sctk + tiny-skia implementation)
  - components/osd/README.md:1-61 (existing CLI and verification docs)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify any Rust source files, `Cargo.toml`/`Cargo.lock`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/osd/src/rust_ui.rs && grep -qE 'rust-ui\s*=' components/osd/Cargo.toml

[MUTATION_SPEC]
Goal: Produce a concrete, evidence-backed Phase 5A pure-Rust UI evaluation report comparing the measured `gtk4-ui` and `rust-ui` (`sctk` + `tiny-skia`) `tycho-osd` builds alongside an architectural assessment of `iced`, `egui`, and `xilem` across Project-Tycho's shell slots so Phase 5B/6 UI decisions rest on real measurements.

Contract & Behavior:
  1. Offline empirical measurements (executed during this step against `components/osd`; record actual observed output with zero fabricated metrics):
     - Build `tycho-osd` in `--release` twice:
       - Default `gtk4-ui`: `cargo build --release` (target binary size, `ldd` dynamic library count & key GTK/GLib/Cairo/Pango libs, `--dry-run` `VmHWM` peak RSS).
       - Opt-in `rust-ui`: `cargo build --release --no-default-features --features rust-ui` (target binary size, `ldd` dynamic library count, `--dry-run` `VmHWM` peak RSS, and `--benchmark-frames 200` JSON rasterization timing at `240x64` and `320x64`).
     - Clearly note in the report that live Wayland surface/GPU VRAM comparison under a running `tycho-compositor` session requires interactive hardware/VM verification in Phase 5B (`TASK-0022`).
  2. `docs/baselines/phase5a-rust-ui-eval.md` (NEW):
     - Include structured sections:
       - `## Scope & Methodology`: host architecture (`uname -m`), Rust toolchain version, exact commands run, and offline vs. live Wayland boundary.
       - `## Empirical Measurements (tycho-osd: gtk4-ui vs. rust-ui)`: Markdown comparison table of measured binary size (bytes / MiB), `ldd` linked shared-library count, cold `--dry-run` peak RSS (`VmHWM`), and `rust-ui` per-frame software rasterization latency (`avg_us_per_frame` from `--benchmark-frames 200`).
       - `## Toolkit Evaluation Matrix (GTK 4 vs. sctk+tiny-skia vs. iced vs. egui vs. xilem)`: concrete engineering comparison covering Wayland `zwlr_layer_shell_v1` maturity, idle RAM/VRAM & GPU context cost (`wgpu`/EGL vs. SHM), font/HiDPI/IME/accessibility ergonomics, dependency/offline-cache footprint (explicitly noting `iced`/`egui`/`xilem` were not pre-cached offline while `sctk` + `tiny-skia` built offline with zero C UI deps), and borrow-checker / maintenance risk per `docs/DE_ARCHITECTURE.md` §8.2.
       - `## Per-Slot Recommendation (Phase 5B / Phase 6)`: explicit go/no-go recommendation for `osd`, `bar`, `launcher`, `notifications`, and `tycho-control` (retaining GTK 4 as the default interactive shell toolkit while keeping `rust-ui` as an opt-in low-footprint backend for non-interactive `osd` pending live hardware verification, and documenting concrete triggers that would justify revisiting `iced`/`xilem` post-v1.0).
  3. `components/osd/README.md`:
     - Document `--features rust-ui`, `--backend <gtk4|rust>`, `--benchmark-frames <N>`, the expanded build/verification gate commands (`--no-default-features --features rust-ui` and `--all-features`), and a link to `docs/baselines/phase5a-rust-ui-eval.md`.

Must still work:
  - `components/osd` builds and passes all tests unchanged across default, `--no-default-features`, `--no-default-features --features rust-ui`, and `--all-features`.
  - Zero fabricated metrics and zero sensitive host identifiers (do not include real hostnames, usernames, IPs, or home paths in the report).

Drops: none

Tests:
  - `eval_report_sections_and_osd_readme_check`: verify `docs/baselines/phase5a-rust-ui-eval.md` exists and contains all 4 required section headings (`## Scope & Methodology`, `## Empirical Measurements`, `## Toolkit Evaluation Matrix`, `## Per-Slot Recommendation`), mentions `gtk4-ui`, `rust-ui`, `iced`, `egui`, and `xilem`, and verify `components/osd/README.md` documents `--features rust-ui`, `--backend`, `--benchmark-frames`, and `phase5a-rust-ui-eval.md` -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && test -f docs/baselines/phase5a-rust-ui-eval.md && grep -qE '^## Scope & Methodology' docs/baselines/phase5a-rust-ui-eval.md && grep -qE '^## Empirical Measurements' docs/baselines/phase5a-rust-ui-eval.md && grep -qE '^## Toolkit Evaluation Matrix' docs/baselines/phase5a-rust-ui-eval.md && grep -qE '^## Per-Slot Recommendation' docs/baselines/phase5a-rust-ui-eval.md && grep -qE 'iced' docs/baselines/phase5a-rust-ui-eval.md && grep -qE 'egui' docs/baselines/phase5a-rust-ui-eval.md && grep -qE 'xilem' docs/baselines/phase5a-rust-ui-eval.md && grep -qE 'rust-ui' components/osd/README.md && grep -qE '--benchmark-frames' components/osd/README.md && grep -qE 'phase5a-rust-ui-eval\.md' components/osd/README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 5F: Harden `tycho-files` Path Resolution, Bounded Tar Inspection, Special-File Guard & Mount Filtering

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5F: Add `resolve_start_dir` + relative-path normalization in `index_miller_columns` (`BUG-0142`), stop `inspect_tar_reader` after `max_entries + 1` & guard `build_preview` against non-regular special files/FIFOs (`BUG-0145`), and add `is_virtual_filesystem` + `prioritize_mounts_for_ui` (`BUG-0147`, `TASK-0150`) in `components/tycho-files`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-files/src/fs_core.rs
  - components/tycho-files/src/ops.rs
  - components/tycho-files/src/preview.rs
READ_ONLY_REFS:
  - components/tycho-files/src/lib.rs:1-85 (FilesConfig, FilesError, SortKey, module re-exports)
  - components/tycho-files/Cargo.toml:1-31 (crate dependencies — do not add new deps)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/tui.rs`, `src/main.rs`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/tycho-files/src/fs_core.rs && test -f components/tycho-files/src/ops.rs && test -f components/tycho-files/src/preview.rs

[MUTATION_SPEC]
Goal: Guarantee `tycho-files` library primitives resolve relative paths to clean absolute paths with valid parents, never hang on huge `.tar`/`.tar.gz` archives or Unix FIFOs/sockets/devices during preview, and provide clean UI-ready mount filtering/prioritization without breaking existing `/proc/mounts` parser callers.

Contract & Behavior:
  1. `components/tycho-files/src/fs_core.rs` (`BUG-0142`):
     - Add `pub fn resolve_start_dir(path: &Path) -> Result<PathBuf, FilesError>`:
       - If `path` is relative, joins it onto `std::env::current_dir()?`; otherwise starts from `path`.
       - Lexically normalizes `.` (`Component::CurDir`) and `..` (`Component::ParentDir`) components without dereferencing symlinks or failing on root (`/`), always returning a clean absolute `PathBuf` (e.g., `"."` -> `current_dir()`, `"subdir"` -> `current_dir().join("subdir")`, `"/tmp/a/../b"` -> `"/tmp/b"`).
     - Update `index_miller_columns(current_dir, selected_path, query)` to normalize `current_dir` via `resolve_start_dir(current_dir)?` before computing `parent_dir` and indexing `current`, so callers passing `Path::new(".")` or a single-component relative path receive an absolute `current.dir` and populated `parent: Some(DirListing)` whenever `current_dir != "/"`.
  2. `components/tycho-files/src/ops.rs` (`BUG-0145`, `BUG-0147`):
     - Update `inspect_tar_reader`: when `entries.len() == max_entries` and another entry is read from the tar stream, increment `total_entries` once, set `truncated = true`, and `break` immediately instead of reading/decompressing remaining archive entries to EOF. (Non-truncated archives still report exact `total_entries`; truncated tar archives report `total_entries == max_entries + 1` and `truncated == true`.)
     - Add `pub fn is_virtual_filesystem(fs_type: &str) -> bool`: returns `true` for Linux pseudo/virtual filesystem types (`proc`, `sysfs`, `tmpfs`, `devtmpfs`, `devpts`, `cgroup`, `cgroup2`, `pstore`, `securityfs`, `debugfs`, `tracefs`, `configfs`, `fusectl`, `mqueue`, `hugetlbfs`, `autofs`, `efivarfs`, `bpf`, `ramfs`, `rpc_pipefs`, `nsfs`, `overlay`, `squashfs`, `binfmt_misc`, `selinuxfs`), case-insensitively; returns `false` for real/network/FUSE storage filesystems (`ext4`, `btrfs`, `xfs`, `vfat`, `exfat`, `ntfs`, `ntfs3`, `iso9660`, `udf`, `nfs`, `nfs4`, `cifs`, `smb3`, `fuseblk`, `fuse.sshfs`).
     - Add `pub fn prioritize_mounts_for_ui(mounts: Vec<MountEntry>) -> Vec<MountEntry>`:
       - Retains every mount where `mount.removable` is `true`, plus non-virtual mounts whose `device.starts_with("/dev/")` or `mount_point == Path::new("/")`.
       - Sorts retained mounts with `removable` first (`true` before `false`), then `mount_point` ascending, then `device` ascending.
       - Leaves `parse_proc_mounts` behavior unchanged so raw `/proc/mounts` callers continue receiving all parsed lines.
  3. `components/tycho-files/src/preview.rs` (`BUG-0145`):
     - In `build_preview`, immediately after `if meta.is_dir()` and strictly *before* `is_archive_path`, `is_image_path`, and `File::open`, guard `if !meta.is_file()`:
       - Return `PreviewContent::Binary { size: meta.len(), summary }` describing the special non-regular file (e.g., `"Special file (FIFO)"`, `"Special file (socket)"`, `"Special file (device)"`, or `"Special file (non-regular)"` using `std::os::unix::fs::FileTypeExt` under `#[cfg(unix)]`) without ever opening or reading the path.

Must still work:
  - All existing `fs_core`, `ops`, and `preview` tests pass unchanged (`tycho_files_async_indexing_miller_and_worker_supersede`, `tycho_files_copy_move_trash_bulk_rename_and_archives`, `tycho_files_kitty_graphics_and_preview_classification`), including exact 3-entry tar/tar.gz/zip checks and `parse_proc_mounts` octal-escape decoding.
  - `components/tycho-files` keeps zero Wayland, Smithay, GTK, Lua, or DDS dependencies.

Drops: Exact full-archive `total_entries` count on truncated `.tar`/`.tar.gz` streams beyond `max_entries + 1` (`inspect_tar_reader` now stops immediately on the first entry past `max_entries` so large compressed archives cannot freeze the TUI; non-truncated tar archives and `.zip` archives still report exact `total_entries`).

Tests:
  - `tycho_files_resolve_start_dir_and_miller_relative_path` (`components/tycho-files/src/fs_core.rs`): resolves `"."` and lexical `"a/../b"` paths to absolute `PathBuf`s via `resolve_start_dir`, and calls `index_miller_columns(Path::new("."), None, &FilterQuery::default())` verifying `snapshot.current.dir.is_absolute()` and `snapshot.parent.is_some()` (when cwd is not `"/"`) -> assertions pass.
  - `tycho_files_tar_early_stop_and_mount_prioritization` (`components/tycho-files/src/ops.rs`): writes a 12-entry synthetic `.tar.gz` archive, calls `inspect_archive(&tgz, 2)` and asserts `entries.len() == 2`, `truncated == true`, and `total_entries == 3` (proving early stop before scanning entries 4..12); passes mixed `/proc/mounts` entries (`proc`, `sysfs`, `tmpfs`, `cgroup2`, fixed `/dev/nvme0n1p2 -> /`, and removable `/dev/sdb1 -> /run/media/testuser/USB`) through `parse_proc_mounts` + `prioritize_mounts_for_ui` and asserts virtual filesystems are excluded and the removable mount is ordered at index `0` ahead of `/` -> assertions pass.
  - `tycho_files_preview_rejects_fifo_special_file_without_blocking` (`components/tycho-files/src/preview.rs`, `#[cfg(unix)]`): creates real named pipes `pipe.png`, `pipe.tar`, and `pipe.txt` via `/usr/bin/mkfifo` in a `tempdir`, invokes `build_preview` on all three with `kitty_enabled = true`, and asserts each returns `PreviewContent::Binary` containing `"Special file"` immediately without blocking -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-files && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn resolve_start_dir' components/tycho-files/src/fs_core.rs && grep -qE 'pub fn prioritize_mounts_for_ui' components/tycho-files/src/ops.rs && grep -qE 'fn tycho_files_resolve_start_dir_and_miller_relative_path' components/tycho-files/src/fs_core.rs && grep -qE 'fn tycho_files_tar_early_stop_and_mount_prioritization' components/tycho-files/src/ops.rs && grep -qE 'fn tycho_files_preview_rejects_fifo_special_file_without_blocking' components/tycho-files/src/preview.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5G: Harden `tycho-files` TUI & CLI (Relative Launch, Modal Safety, Async Gen Filter, Kitty Resize & Mounts Guard)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5G: Wire `resolve_start_dir` across `tycho-files` CLI/TUI (`BUG-0142`), snapshot `ConfirmDelete { targets }` & block modal mouse events (`BUG-0143`), filter stale `IndexWorker` generations (`BUG-0144`), eliminate sync directory preview fallback (`BUG-0145`), sync Kitty Graphics preview dims after layout/resize (`BUG-0146`), filter mounts & block fixed-mount eject (`BUG-0147`), and add regression tests (`TASK-0150`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-files/src/tui.rs
  - components/tycho-files/src/main.rs
READ_ONLY_REFS:
  - components/tycho-files/src/fs_core.rs:1-290 (resolve_start_dir, index_directory, index_miller_columns, IndexWorker)
  - components/tycho-files/src/ops.rs:900-975 (parse_proc_mounts, discover_mounts, is_virtual_filesystem, prioritize_mounts_for_ui)
  - components/tycho-files/src/preview.rs:1-120,390-480 (PreviewContent, build_preview, clear_kitty_graphics_sequence)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/fs_core.rs`, `src/ops.rs`, `src/preview.rs`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn resolve_start_dir' components/tycho-files/src/fs_core.rs && grep -qE 'pub fn prioritize_mounts_for_ui' components/tycho-files/src/ops.rs

[MUTATION_SPEC]
Goal: Eliminate all high- and medium-severity `tycho-files` TUI/CLI runtime defects so default launch (`tycho-files`), destructive delete confirmation, async directory navigation, directory/image previews in `rio`, and the `udisks2` Mounts drawer behave safely and deterministically.

Contract & Behavior:
  1. `components/tycho-files/src/main.rs` (`BUG-0142`, `BUG-0147`):
     - Keep `CliArgs::default().path == PathBuf::from(".")` (pure CLI parser).
     - In `run_cli`, resolve `let start_dir = resolve_start_dir(&args.path)?;` before `--list-json`, `--dry-run`, and `run_tui`, so `--list-json` and `--dry-run` always report an absolute `listing_dir` (never `"."`) and `run_tui` receives an absolute starting directory.
     - In `--dry-run`, pass discovered mounts through `prioritize_mounts_for_ui` so `mounts_discovered` reflects the filtered UI mount count instead of 70+ kernel pseudo-filesystems.
  2. `components/tycho-files/src/tui.rs`:
     - Relative path safety (`BUG-0142`):
       - Resolve `start_dir = resolve_start_dir(&start_dir)?` at the start of `run_tui`, and normalize `current_dir` via `resolve_start_dir(&current_dir).unwrap_or(current_dir)` in `FilesApp::new` whenever `!current_dir.is_absolute()`, ensuring `Parent` column rendering and `h`/`Left` parent navigation work on default launch.
     - Modal delete snapshot & mouse isolation (`BUG-0143`):
       - Change `InputMode::ConfirmDelete` to `InputMode::ConfirmDelete { targets: Vec<PathBuf> }`.
       - On `KeyCode::Char('D')` in `handle_normal_key`: snapshot `let targets = self.active_targets();`, store them in `InputMode::ConfirmDelete { targets }`, and show count (plus target basename when `len == 1`) in `status_message`.
       - On `KeyCode::Char('y') | KeyCode::Char('Y')` in `handle_confirm_delete_key`: extract `targets` from `std::mem::replace(&mut self.mode, InputMode::Normal)` and enqueue `PendingAction::DeletePermanent { paths: targets }` — never re-compute `self.active_targets()`.
       - In `handle_mouse_event`:
         - If `matches!(self.mode, InputMode::ConfirmDelete { .. } | InputMode::Rename { .. } | InputMode::Filter)`, return immediately without mutating state.
         - If `self.mode == InputMode::Mounts`, process mouse events strictly inside `self.last_regions.mounts` and unconditionally `return` afterward so clicks/scrolls outside the overlay never fall through to `current`/`parent` panes.
     - `IndexWorker` generation filtering (`BUG-0144`):
       - Track `latest_index_gen: u64` on `FilesApp` (initialized to `0`).
       - Add `pub fn record_index_request(&mut self, generation: u64)` (updates `self.latest_index_gen = generation`) and `pub fn accept_index_result(&mut self, generation: u64, result: Result<MillerSnapshot, FilesError>) -> bool` (if `generation < self.latest_index_gen`, drops the stale result and returns `false` without mutating `current_dir`, `snapshot`, or `status_message`; otherwise applies `Ok(snapshot)` via `self.apply_snapshot(snapshot)` or sets `Index error: {err}` and returns `true`).
       - In `run_tui`, store `let gen = worker.request(...); app.record_index_request(gen);` on every reindex request and route every `worker.try_recv()` tuple `(gen, result)` through `app.accept_index_result(gen, result)`.
     - Non-blocking directory previews & truncated archive display (`BUG-0145`):
       - In `refresh_preview()`, when `entry.is_dir` is `true`: if `self.snapshot.preview_dir` matches `entry.path`, populate `PreviewContent::Directory(preview_dir.entries.clone())`; otherwise do NOT call synchronous `build_preview` — set `self.preview = PreviewContent::Empty` and `self.needs_reindex = true` so `IndexWorker` delivers the sorted directory preview asynchronously. Also set `self.needs_reindex = true` on right-click selection in `handle_mouse_event` when `entry.is_dir` or index changed.
       - In `render_preview_pane` for `PreviewContent::Archive(summary)`: when `summary.truncated` is `true`, display `"{}+ entries"` (`summary.entries.len()`) so truncated tar counts are clearly marked as lower bounds.
     - Post-layout Kitty Graphics dimension sync (`BUG-0146`):
       - Track `last_preview_dims: Option<(u16, u16)>` on `FilesApp` (updated whenever `refresh_preview` builds a preview from `self.last_regions.preview`).
       - Add `pub fn sync_preview_to_layout(&mut self) -> bool`: compares current inner preview dims `self.last_regions.preview.map(|r| (r.width.saturating_sub(2), r.height.saturating_sub(2)))` against `self.last_preview_dims`; when they differ and `self.kitty_enabled` with `matches!(self.preview, PreviewContent::Image { .. })` (and `cols > 0 && rows > 0`), re-invokes `self.refresh_preview()` so `kitty_sequence` encodes the exact post-layout `c=<cols>,r=<rows>`, returning `true`.
       - In `run_tui`: call `app.sync_preview_to_layout()` immediately *after* `terminal.draw(|frame| draw_files_app(frame, &mut app))?` and *before* `sync_kitty_preview(&app, &mut last_kitty_drawn)?`; on `Event::Resize(_, _)`, clear `last_kitty_drawn = None` and do not call `app.refresh_preview()` before the next `terminal.draw`.
     - Mounts prioritization & fixed-mount eject guard (`BUG-0147`):
       - Pass `mounts` through `prioritize_mounts_for_ui` inside `FilesApp::new` and after post-eject `discover_mounts` refresh in `execute_pending_action`.
       - In `handle_mounts_key` on `KeyCode::Char('e')`: if `!mount.removable`, do NOT queue `PendingAction::EjectMount`; instead set `self.status_message = format!("Cannot eject fixed mount: {}", mount.mount_point.display())`. Queue `PendingAction::EjectMount` only when `mount.removable` is `true`.

Must still work:
  - Existing `tycho_files_tui_miller_narrow_keyboard_and_mouse_parity` (`120x36` wide 3-column layout, `60x18` narrow layout with 90-char filename, keyboard + mouse parity) and `tycho_files_cli_parses_flags_and_rejects_conflicts` pass unchanged.
  - `tycho-files --dry-run` exits `0` and prints valid JSON with an absolute `listing_dir` starting with `"/"`.

Drops: none

Tests:
  - `tycho_files_tui_modal_safety_stale_gen_kitty_resize_and_mounts_guard` (`components/tycho-files/src/tui.rs`): exercises all 6 fixes through real `FilesApp` + `draw_files_app` (`TestBackend`) entry points:
    1. Relative `"."` init resolves `app.current_dir.is_absolute()` and pressing `h` navigates to `parent`.
    2. Pressing `D` on entry 0 creates `InputMode::ConfirmDelete { targets }` holding entry 0; sending mouse clicks/scrolls inside `current` during `ConfirmDelete`, `Rename`, `Filter`, and outside `mounts` during `Mounts` leaves `selected_index` unchanged; mutating `app.selected_index` (or applying a reordered snapshot) before pressing `y` still queues `PendingAction::DeletePermanent` with entry 0's path.
    3. Calling `app.record_index_request(2)` then `app.accept_index_result(1, Ok(stale_snapshot))` returns `false` and leaves `app.current_dir` untouched, whereas `accept_index_result(2, Ok(fresh_snapshot))` returns `true` and updates `app.current_dir`.
    4. Moving selection onto a directory absent from `snapshot.preview_dir` sets `app.preview == PreviewContent::Empty` and `app.take_needs_reindex() == true` without reading the directory synchronously.
    5. Selecting a real synthetic PNG with `kitty_enabled = true`, rendering at `120x36` then calling `sync_preview_to_layout()`, and resizing to `160x48` then calling `sync_preview_to_layout()` updates `kitty_sequence` `c=<inner_w>,r=<inner_h>` to match `app.last_regions.preview` at both sizes.
    6. Constructing `FilesApp` with mixed `proc`/`tmpfs`/fixed `/`/removable `/run/media/testuser/USB` mounts retains only removable + fixed (removable at index 0), pressing `e` on the fixed mount refuses with `"Cannot eject fixed mount"` and queues `None`, and pressing `e` on the removable mount queues `PendingAction::EjectMount`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-files && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo run --quiet -- --dry-run | grep -qE '"listing_dir": "/') && grep -qE 'ConfirmDelete\s*\{' components/tycho-files/src/tui.rs && grep -qE 'pub fn accept_index_result' components/tycho-files/src/tui.rs && grep -qE 'pub fn sync_preview_to_layout' components/tycho-files/src/tui.rs && grep -qE 'fn tycho_files_tui_modal_safety_stale_gen_kitty_resize_and_mounts_guard' components/tycho-files/src/tui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5H: Fix Pure-Rust OSD `value_label` Horizontal Budget & Pixel-Bounds Regression Tests

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5H: Fix `render_osd_pill_argb8888` in `components/osd/src/rust_ui.rs` so short titles yield unused horizontal width to `value_label` (`BUG-0148`) and add pixel-column non-clipping regression tests for narrow `240px`/`260px` pills (`TASK-0150`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/osd/src/rust_ui.rs
READ_ONLY_REFS:
  - components/osd/src/ui.rs:1-130 (OsdPresentation, present_osd_event, OSD_CSS)
  - components/osd/src/lib.rs:1-140 (OsdConfig, OsdEvent, MIN_OSD_WIDTH_PX)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/ui.rs`, `src/main.rs`, `README.md`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/osd/src/rust_ui.rs && grep -qE 'pub fn render_osd_pill_argb8888' components/osd/src/rust_ui.rs

[MUTATION_SPEC]
Goal: Prevent premature horizontal clipping of `value_label` (such as `OsdEvent::Media { action: "play-pause" }` or 20-char labels at `240px`/`260px`) in the pure-Rust `tiny-skia` OSD pill renderer while guaranteeing title and value never overlap or exceed pill padding.

Contract & Behavior:
  1. `components/osd/src/rust_ui.rs` (`BUG-0148`):
     - In `render_osd_pill_argb8888`, replace the fixed `max_value_w = usable_w / 2` cap with dynamic remaining-width budgeting:
       - Compute `title_w = text_width_px(&presentation.title, scale)`.
       - Compute `reserved_title_w = title_w.min(usable_w / 2)`.
       - Compute `max_value_w = usable_w.saturating_sub(reserved_title_w.saturating_add(min_gap))`.
       - Keep `value_start_x = inner_right.saturating_sub(value_w.min(max_value_w))` and `title_max_x = value_start_x.saturating_sub(min_gap).max(inner_left)`.
     - Behavior invariants:
       - When `title` is short (e.g., `"Media"`, `58px` at `scale = 2`), `"PLAY-PAUSE"` (`118px` at `scale = 2`) renders completely unclipped at both `240x64` and `260x64` with `>= 12px` separation from `"MEDIA"`.
       - When `scale = 1` with a 20-char `Media` value (`119px`) at `240x64`, all 20 characters including trailing `"..."` fit inside `max_value_w` (`177px`) without clipping.
       - When both `title` and `value_label` are very long, `title` is capped at `title_max_x` (`<= inner_left + usable_w / 2`), `value_label` stays strictly inside `[value_start_x, inner_right]`, and a gap of at least `min_gap` (`6 * scale`) separates them with zero overlap.
     - Keep `#[cfg(not(feature = "rust-ui"))]` stubs untouched so all 4 feature combinations compile cleanly with `-D warnings`.

Must still work:
  - Existing `osd_rust_ui_renders_narrow_long_text_alert_and_benchmark` and all default `gtk4-ui`, `--no-default-features`, `--no-default-features --features rust-ui`, and `--all-features` builds and tests pass unchanged.

Drops: none

Tests:
  - `osd_rust_ui_media_play_pause_and_long_value_bounds` (`components/osd/src/rust_ui.rs`, `#[cfg(all(test, feature = "rust-ui"))]`):
    - Renders `present_osd_event(&OsdEvent::Media { action: "play-pause".into() }, 240)` at `240x64` and `present_osd_event(..., 260)` at `260x64` via `render_osd_pill_argb8888`, scans pixel columns in the `BGRA` buffer for `title_rgb` and `value_rgb`, and asserts:
      - `value_label` (`"PLAY-PAUSE"`, `118px` wide at `scale = 2`, right-aligned to `width - PAD_X`) has foreground pixels spanning from its first glyph column (`'P'`) through its last glyph column (`'E'`), proving zero right-side clipping.
      - The horizontal gap between the rightmost `title` foreground pixel and the leftmost `value_label` foreground pixel is `>= 12px`, and all text pixels lie strictly inside `[PAD_X, width - PAD_X)`.
    - Renders a long `Media` action (`"track-with-very-long-title-name"`, producing a 20-char `"..."`-truncated label) at `240x64`, asserting foreground pixels cover the full `text_width_px(&pres.value_label, 1)` span including the trailing `"..."` dots without clipping.
    - Renders a presentation where both `title` and `value_label` exceed 25 chars at `240x64`, asserting `>= 6px` separation and zero out-of-padding text pixels -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && (cd components/osd && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --no-default-features --all-targets -- -D warnings && cargo clippy --no-default-features --features rust-ui --all-targets -- -D warnings && cargo clippy --all-features --all-targets -- -D warnings && cargo test --workspace && cargo test --no-default-features && cargo test --no-default-features --features rust-ui && cargo test --all-features) && grep -qE 'fn osd_rust_ui_media_play_pause_and_long_value_bounds' components/osd/src/rust_ui.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5I: Benchmark Pure-Rust UI Prototype & Author Phase 5A Toolkit Evaluation Report (Restaged STEP 5E)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5I: Measure `tycho-osd` (`gtk4-ui` vs. `rust-ui` release binary size, `ldd` shared-library footprint, cold `--dry-run` `VmHWM`, and `--benchmark-frames` rasterization latency), write the Phase 5A pure-Rust UI evaluation report (`docs/baselines/phase5a-rust-ui-eval.md`), and update `components/osd/README.md` (restaged `STEP 5E`, `TASK-0148`, `TASK-0149`, `D2`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - docs/baselines/phase5a-rust-ui-eval.md (NEW)
  - components/osd/README.md
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:16,24,125,172 (D2 GTK 4 first + Phase 5 pure-Rust UI evaluation criteria)
  - docs/baselines/phase0-ram-vram.md:1-80 (baseline report style and formatting conventions)
  - components/osd/Cargo.toml:1-35 (gtk4-ui and rust-ui feature definitions)
  - components/osd/src/rust_ui.rs:1-120 (RustUiBenchmarkReport and sctk + tiny-skia implementation)
  - components/osd/README.md:1-61 (existing CLI and verification docs)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify any Rust source files, `Cargo.toml`/`Cargo.lock`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
test -f components/osd/src/rust_ui.rs && grep -qE 'rust-ui\s*=' components/osd/Cargo.toml && grep -qE 'fn osd_rust_ui_media_play_pause_and_long_value_bounds' components/osd/src/rust_ui.rs

[MUTATION_SPEC]
Goal: Produce a concrete, evidence-backed Phase 5A pure-Rust UI evaluation report comparing the measured `gtk4-ui` and `rust-ui` (`sctk` + `tiny-skia`) `tycho-osd` builds alongside an architectural assessment of `iced`, `egui`, and `xilem` across Project-Tycho's shell slots so Phase 5B/6 UI decisions rest on real measurements.

Contract & Behavior:
  1. Offline empirical measurements (executed during this step against `components/osd`; record actual observed output with zero fabricated metrics):
     - Build `tycho-osd` in `--release` twice:
       - Default `gtk4-ui`: `cargo build --release` (target binary size, `ldd` dynamic library count & key GTK/GLib/Cairo/Pango libs, `--dry-run` `VmHWM` peak RSS).
       - Opt-in `rust-ui`: `cargo build --release --no-default-features --features rust-ui` (target binary size, `ldd` dynamic library count, `--dry-run` `VmHWM` peak RSS, and `--benchmark-frames 200` JSON rasterization timing at `240x64` and `320x64`).
     - Clearly note in the report that live Wayland surface/GPU VRAM comparison under a running `tycho-compositor` session requires interactive hardware/VM verification in Phase 5B (`TASK-0022`).
  2. `docs/baselines/phase5a-rust-ui-eval.md` (NEW):
     - Include structured sections:
       - `## Scope & Methodology`: host architecture (`uname -m`), Rust toolchain version, exact commands run, and offline vs. live Wayland boundary.
       - `## Empirical Measurements (tycho-osd: gtk4-ui vs. rust-ui)`: Markdown comparison table of measured binary size (bytes / MiB), `ldd` linked shared-library count, cold `--dry-run` peak RSS (`VmHWM`), and `rust-ui` per-frame software rasterization latency (`avg_us_per_frame` from `--benchmark-frames 200`).
       - `## Toolkit Evaluation Matrix (GTK 4 vs. sctk+tiny-skia vs. iced vs. egui vs. xilem)`: concrete engineering comparison covering Wayland `zwlr_layer_shell_v1` maturity, idle RAM/VRAM & GPU context cost (`wgpu`/EGL vs. SHM), font/HiDPI/IME/accessibility ergonomics, dependency/offline-cache footprint (explicitly noting `iced`/`egui`/`xilem` were not pre-cached offline while `sctk` + `tiny-skia` built offline with zero C UI deps), and borrow-checker / maintenance risk per `docs/DE_ARCHITECTURE.md` §8.2.
       - `## Per-Slot Recommendation (Phase 5B / Phase 6)`: explicit go/no-go recommendation for `osd`, `bar`, `launcher`, `notifications`, and `tycho-control` (retaining GTK 4 as the default interactive shell toolkit while keeping `rust-ui` as an opt-in low-footprint backend for non-interactive `osd` pending live hardware verification, and documenting concrete triggers that would justify revisiting `iced`/`xilem` post-v1.0).
  3. `components/osd/README.md`:
     - Document `--features rust-ui`, `--backend <gtk4|rust>`, `--benchmark-frames <N>`, the expanded build/verification gate commands (`--no-default-features --features rust-ui` and `--all-features`), and a link to `docs/baselines/phase5a-rust-ui-eval.md`.

Must still work:
  - `components/osd` builds and passes all tests unchanged across default, `--no-default-features`, `--no-default-features --features rust-ui`, and `--all-features`.
  - Zero fabricated metrics and zero sensitive host identifiers (do not include real hostnames, usernames, IPs, or home paths in the report).

Drops: none

Tests:
  - `eval_report_sections_and_osd_readme_check`: verify `docs/baselines/phase5a-rust-ui-eval.md` exists and contains all 4 required section headings (`## Scope & Methodology`, `## Empirical Measurements`, `## Toolkit Evaluation Matrix`, `## Per-Slot Recommendation`), mentions `gtk4-ui`, `rust-ui`, `iced`, `egui`, and `xilem`, and verify `components/osd/README.md` documents `--features rust-ui`, `--backend`, `--benchmark-frames`, and `phase5a-rust-ui-eval.md` -> assertions pass.

[POST_GATE]
rktb --path . audit --strict && test -f docs/baselines/phase5a-rust-ui-eval.md && grep -qE '^## Scope & Methodology' docs/baselines/phase5a-rust-ui-eval.md && grep -qE '^## Empirical Measurements' docs/baselines/phase5a-rust-ui-eval.md && grep -qE '^## Toolkit Evaluation Matrix' docs/baselines/phase5a-rust-ui-eval.md && grep -qE '^## Per-Slot Recommendation' docs/baselines/phase5a-rust-ui-eval.md && grep -qE 'iced' docs/baselines/phase5a-rust-ui-eval.md && grep -qE 'egui' docs/baselines/phase5a-rust-ui-eval.md && grep -qE 'xilem' docs/baselines/phase5a-rust-ui-eval.md && grep -qE 'rust-ui' components/osd/README.md && grep -qE -- '--benchmark-frames' components/osd/README.md && grep -qE 'phase5a-rust-ui-eval\.md' components/osd/README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

### STEP 5J: Fix `tycho-files` Unreadable-Directory Reindex Loop and Network/Root Mount Filtering

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5J: Propagate directory preview errors through `MillerSnapshot` to stop the infinite `IndexWorker` reindex loop and restore `PreviewContent::Error` (`BUG-0154`), and retain network (`cifs`/`nfs`/`fuse.sshfs`), non-`/dev/` (`zfs`/`virtiofs`), and `overlay`-backed `/` mounts in `prioritize_mounts_for_ui` (`BUG-0155`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-files/src/fs_core.rs
  - components/tycho-files/src/tui.rs
  - components/tycho-files/src/ops.rs
READ_ONLY_REFS:
  - components/tycho-files/src/preview.rs:155-170 (PreviewContent::Error directory error wording)
  - components/tycho-files/src/lib.rs:1-40 (public re-exports of MillerSnapshot and prioritize_mounts_for_ui)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `Cargo.toml`, `Cargo.lock`, `main.rs`, `preview.rs`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn prioritize_mounts_for_ui' components/tycho-files/src/ops.rs && grep -qE 'pub fn accept_index_result' components/tycho-files/src/tui.rs

[MUTATION_SPEC]
Goal: Selecting an unreadable or vanished directory in `tycho-files` renders `PreviewContent::Error` once without re-arming `needs_reindex` in an endless loop (`BUG-0154`), and the Mounts overlay / `--dry-run` mount summary retains real network (`cifs`/`nfs`/`fuse.sshfs`), `zfs`/`virtiofs`, and `overlay`-backed `/` mounts while continuing to exclude non-root virtual pseudo-filesystems (`BUG-0155`).

Contract & Behavior:
  1. `components/tycho-files/src/fs_core.rs`:
     - Extend `pub struct MillerSnapshot` with `#[serde(default)] pub preview_error: Option<(PathBuf, String)>` (preserving backwards-compatible deserialization when omitted).
     - In `index_miller_columns(current_dir, selected_path, query)`:
       - When `selected_path` is `None`, return `preview_dir: None, preview_error: None`.
       - When `selected_path` is `Some(sel)`:
         - Call `tokio::fs::metadata(sel).await`. If `Err(err)`, return `preview_dir: None, preview_error: Some((sel.to_path_buf(), format!("cannot read directory: {err}")))`.
         - If `Ok(meta)` and `!meta.is_dir()`, return `preview_dir: None, preview_error: None`.
         - If `Ok(meta)` and `meta.is_dir()`, call `index_directory(sel, &context_query).await`: on `Ok(listing)` return `preview_dir: Some(listing), preview_error: None`; on `Err(err)` return `preview_dir: None, preview_error: Some((sel.to_path_buf(), format!("cannot read directory: {err}")))`.
     - Preserve `resolve_start_dir`, `index_directory`, and `IndexWorker` generation semantics unchanged.
  2. `components/tycho-files/src/tui.rs`:
     - In `FilesApp::refresh_preview()` for `entry.is_dir == true`:
       - If `self.snapshot.preview_dir` matches `preview_dir.dir == entry.path`, set `self.preview = PreviewContent::Directory(preview_dir.entries.clone())` and return without setting `self.needs_reindex`.
       - Else if `self.snapshot.preview_error` matches `(err_path, msg)` where `err_path == &entry.path`, set `self.preview = PreviewContent::Error(msg.clone())` and return without setting `self.needs_reindex = true`.
       - Else (neither `preview_dir` nor `preview_error` matches `entry.path`), set `self.preview = PreviewContent::Empty` and `self.needs_reindex = true`.
     - Update all `MillerSnapshot` struct literals in `tui.rs` (`run_tui` fallback and tests) to initialize `preview_error: None`.
  3. `components/tycho-files/src/ops.rs`:
     - Update `prioritize_mounts_for_ui(mounts: Vec<MountEntry>) -> Vec<MountEntry>` to retain every mount satisfying `mount.removable || mount.mount_point == Path::new("/") || !is_virtual_filesystem(&mount.fs_type)` (removing the `/dev/` device-prefix restriction for non-virtual filesystems and permitting `overlay` or other virtual fs types when mounted at `/`).
     - Keep deterministic ordering: `removable` descending (`true` before `false`), then `mount_point` ascending, then `device` ascending.

Must still work:
  - Selecting a readable directory still populates `PreviewContent::Directory` asynchronously via `IndexWorker` without synchronous `std::fs::read_dir` fallback.
  - Selecting a regular file still calls `build_preview` and leaves `MillerSnapshot.preview_error == None`.
  - `ConfirmDelete { targets }` modal safety, `IndexWorker` generation filtering, and Kitty Graphics resize sync remain green.
  - Non-root virtual filesystems (`proc`, `sysfs`, `tmpfs`, `cgroup2`, non-root `overlay`, `squashfs`) remain excluded from `prioritize_mounts_for_ui`, and removable mounts still sort first.

Drops: none

Tests:
  - `tycho_files_unreadable_dir_preview_error_no_reindex_loop` (`components/tycho-files/src/tui.rs`): build a `FilesApp` selecting a directory entry (`locked_dir`), deliver a `MillerSnapshot` with `preview_dir: None` and `preview_error: Some((locked_dir, "cannot read directory: permission denied"))` via `accept_index_result`, and assert `matches!(app.preview, PreviewContent::Error(ref m) if m.contains("cannot read directory"))`, `!app.take_needs_reindex()`, and `TestBackend` render contains `"cannot read directory"`. Also invoke real `index_miller_columns` with a vanished `selected_path` (and on Unix non-root where `chmod 0o000` denies `read_dir`, a real `chmod 0o000` subdirectory restored to `0o755` afterward) -> verify `snapshot.preview_dir.is_none()`, `snapshot.preview_error` matches `(target, msg)` containing `"cannot read directory"`, and applying that snapshot to `FilesApp` produces `PreviewContent::Error` with `!app.take_needs_reindex()`.
  - `tycho_files_prioritize_mounts_retains_network_zfs_and_overlay_root` (`components/tycho-files/src/ops.rs`): parse synthetic `/proc/mounts` lines containing `proc` (`/proc`), `tmpfs` (`/run`), non-root `overlay` (`/var/lib/containers/overlay`), root `overlay` (`/`), removable `/dev/sdb1` `exfat` (`/run/media/testuser/USB`), `//192.0.2.10/share` `cifs` (`/mnt/nas`), `192.0.2.10:/export/media` `nfs4` (`/mnt/nfs`), `testuser@example.com:/data` `fuse.sshfs` (`/mnt/sshfs`), `tank/home` `zfs` (`/home`), and `hostshare` `virtiofs` (`/mnt/host`) via `parse_proc_mounts` + `prioritize_mounts_for_ui` -> assert `proc`, `tmpfs`, and non-root `overlay` are excluded, removable USB sorts first, and all 6 remaining mounts (`/`, `/home`, `/mnt/host`, `/mnt/nas`, `/mnt/nfs`, `/mnt/sshfs`) are retained in deterministic order.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-files && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub preview_error:' components/tycho-files/src/fs_core.rs && grep -qE 'fn tycho_files_unreadable_dir_preview_error_no_reindex_loop' components/tycho-files/src/tui.rs && grep -qE 'fn tycho_files_prioritize_mounts_retains_network_zfs_and_overlay_root' components/tycho-files/src/ops.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5K: Reconcile `.rocket/components/*.md` Cards to Active D1–D12 Architecture (`TASK-0034`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5K: Remove the 5 orphaned retired `.rocket/components/*.md` cards, populate the 8 empty active `.md` cards, and reconcile all 17 existing active `.md` cards to match `.rocket/components/*.toml`, `.rocket/project.toml`, and `docs/DE_ARCHITECTURE.md` (`TASK-0034`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - .rocket/components/*.md
READ_ONLY_REFS:
  - .rocket/project.toml:1-427 (active connections and `desktop` `contains` hierarchy)
  - .rocket/components/*.toml (authoritative metadata for all 25 active nodes)
  - docs/DE_ARCHITECTURE.md:21-92 (Decisions D1–D12 and Modular Component Catalog)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `.rocket/project.toml`, `.rocket/components/*.toml`, `.tracker/*`, `docs/DE_ARCHITECTURE.md`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
rktb --path . audit --strict

[MUTATION_SPEC]
Goal: Every one of the 25 active `.rocket/components/<id>.toml` blueprints has a matching non-empty `.rocket/components/<id>.md` specification card describing the implemented D1–D12 architecture, with all 5 orphaned retired `.md` files removed (`TASK-0034`).

Contract & Behavior:
  1. Delete the 5 orphaned retired Markdown files that have no `.toml` counterpart:
     - `.rocket/components/cosmic-adapter.md`
     - `.rocket/components/osd-notifications.md`
     - `.rocket/components/panel-host.md`
     - `.rocket/components/river-adapter.md`
     - `.rocket/components/system-tray.md`
  2. Populate the 8 currently empty (0-byte) active Markdown cards:
     - `audio-media.md`, `greeter.md`, `network.md`, `notifications.md`, `osd.md`, `sharing.md`, `tycho-compositor.md`, `tycho-files.md`
  3. Update all 17 existing active Markdown cards to match the implemented D1–D12 architecture and `.rocket/project.toml` edges:
     - `desktop.md`, `tycho-tiler.md`, `tycho-control.md`, `bar.md`, `launcher.md`, `power-session.md`, `session-entry.md`, `portals-polkit.md`, `lock-idle.md`, `keyring-secrets.md`, `clipboard.md`, `display-wallpaper.md`, `input-config.md`, `desktop-compat.md`, `screenshot-capture.md`, `removable-media.md`, `tui-suite.md`
  4. Card format & hygiene across all 25 active `.rocket/components/*.md` files:
     - Begin with `# <Name> (\`<id>\`)` (or `# Desktop` for `desktop.md`), followed by concise `## Scope` and `## Connections` sections aligned with `.rocket/components/<id>.toml` and `.rocket/project.toml` (including noting `desktop` parent containment for the 24 children, key binaries/configs/protocols, and D1–D12 decisions).
     - Describe only the active architecture: zero `Placeholder` stubs and zero occurrences of retired identifiers (`river-adapter`, `cosmic-adapter`, `panel-host`, `osd-notifications`, `system-tray`, `Spike S1`, `Spike S4`).
     - Zero sensitive host paths, usernames, IPs, or emails.

Must still work:
  - `rktb --path . audit --strict` exits `0` with zero `[ERROR]` findings and zero `[WARN] HierarchyDrift` warnings.
  - All 25 `.rocket/components/*.toml` files and `.rocket/project.toml` remain byte-for-byte unchanged.

Drops: none

Tests:
  - `rocket_md_bijection_and_hygiene_check` (verified in `POST_GATE`): assert the 5 retired `.md` files do not exist, every `.rocket/components/*.toml` has a non-empty matching `.md`, total `.toml` and `.md` counts both equal `25`, zero retired/placeholder tokens appear across `.rocket/components/*.md`, and `rktb --path . audit --strict` exits `0` with zero `HierarchyDrift` warnings -> exits `0`.

[POST_GATE]
rktb --path . audit --strict && ! rktb --path . audit --strict 2>&1 | grep -q 'HierarchyDrift' && bash -c 'set -euo pipefail; for f in cosmic-adapter osd-notifications panel-host river-adapter system-tray; do test ! -e ".rocket/components/${f}.md"; done; count=0; for t in .rocket/components/*.toml; do md="${t%.toml}.md"; test -s "$md"; count=$((count+1)); done; md_count=$(ls -1 .rocket/components/*.md | wc -l); test "$count" -eq 25 && test "$md_count" -eq 25' && ! grep -qiE 'river-adapter|cosmic-adapter|panel-host|osd-notifications|system-tray|Spike S1|Spike S4|\bPlaceholder\b' .rocket/components/*.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5L: Harden `measure-baseline.sh` Validation & Self-Tests and Update `README.md` (`TASK-0035`, `TASK-0045`, `TASK-0023`, `TASK-0024`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5L: Validate malformed/missing `--meminfo` and expand `--self-test` in `scripts/measure-baseline.sh` (`TASK-0035`), remove the hardcoded `/srv/devshare/Project-Tycho` path in `README.md` (`TASK-0045`), and document the complete v1.0 component set plus resolved `TASK-0023`/`TASK-0024` decisions.

[SCOPE_LOCK]
ALLOWED_FILES:
  - scripts/measure-baseline.sh
  - README.md
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:21-85 (D1–D12 decisions and active 24 functional components)
  - docs/baselines/phase5a-rust-ui-eval.md:1-60 (Phase 5A pure-Rust UI evaluation summary)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `docs/baselines/phase0-ram-vram.md`, `docs/DE_ARCHITECTURE.md`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
bash -n scripts/measure-baseline.sh && scripts/measure-baseline.sh --self-test

[MUTATION_SPEC]
Goal: `scripts/measure-baseline.sh` rejects missing or malformed `--meminfo` files cleanly without touching `--out` and verifies `N/A` bullet output in `--self-test` (`TASK-0035`), while `README.md` uses relative repository paths (`TASK-0045`) and accurately reflects the v1.0 component catalog and resolved `TASK-0023`/`TASK-0024` research questions.

Contract & Behavior:
  1. `scripts/measure-baseline.sh`:
     - In `capture_report()`: check that `$meminfo_path` actually contains valid numeric `MemTotal:` (`> 0`) and `MemAvailable:` (`>= 0`) entries rather than silently defaulting missing keys to `0`. If either field is missing or non-numeric (or `MemTotal <= 0`), print a diagnostic to `stderr` (`Error: malformed meminfo file (missing MemTotal or MemAvailable): <path>`) and return `1` before producing output or creating/appending `--out`.
     - Preserve all existing CLI flags, output Markdown layout, zero-Python invariant, and existing Tests 1–9.
     - Extend `run_self_test()` with:
       - In Test 2 (missing VRAM fallback): additionally assert the bullet line `- **VRAM Used:** N/A MiB` appears in stdout.
       - Test 10: missing/unreadable `--meminfo` exits non-zero and does not create `--out`.
       - Test 11: malformed `--meminfo` (file lacking `MemTotal:`/`MemAvailable:`) exits non-zero and does not create `--out`.
       - Update the final summary line to `PASS: measure-baseline.sh --self-test (11/11 checks passed)`.
  2. `README.md`:
     - Replace `rktb --path /srv/devshare/Project-Tycho audit --strict` with `rktb --path . audit --strict` (`TASK-0045`; zero `/srv/devshare` paths remaining in `README.md`).
     - Update `## Core Architecture` to cover all 24 active functional components including Phase 3E VRR/`wp-tearing-control-v1`, Phase 4A replaceable `network` and `sharing`, Phase 4B dual `tycho-control` UIs (`ratatui` Control Deck + GTK 4 settings app), pinned `tui-suite` slots (`rio`, Debian `chromium`, `btop`, `bluetui`), Phase 5A custom `tycho-files` (`file_manager` slot) and pure-Rust UI evaluation (`docs/baselines/phase5a-rust-ui-eval.md`), and declarative `NovOS` consumption (`packaging/novos-manifest.toml`).
     - Add a concise `## Resolved Architecture Research` subsection summarizing:
       - `TASK-0023` (Network & Audio backend compatibility): `components/network` isolates Debian `systemd-networkd` + `iwd` behind a swappable `NetworkBackend` trait (avoiding `NetworkManager`/`iwd` conflicts), and `components/audio-media` standardizes on `PipeWire` + `WirePlumber` 0.5 with `tycho-audio-ctl`.
       - `TASK-0024` (Per-tile scaling & terminal font sizing): `tycho-compositor` provides per-output HiDPI and `wp_fractional_scale_v1` scaling with `rio` pinned as the v1.0 `terminal` slot (dropping `foot` IPC resize workarounds); a custom `alacritty_terminal`-based terminal is queued for Phase 6.

Must still work:
  - `scripts/measure-baseline.sh` with valid `--meminfo` / `--vram-file` / `--ps-file` / `--out` produces identical Markdown capture tables and preserves multi-section append order.
  - Zero `python` / `python3` invocations in `scripts/measure-baseline.sh`.

Drops: none

Tests:
  - `measure_baseline_self_test` (`scripts/measure-baseline.sh --self-test`): runs all 11 deterministic checks including missing VRAM `- **VRAM Used:** N/A MiB` bullet, multi-section append, compositor/shell RSS extraction, missing `--meminfo` non-zero exit + untouched `--out`, and malformed `--meminfo` non-zero exit + untouched `--out` -> exits `0`.

[POST_GATE]
rktb --path . audit --strict && bash -n scripts/measure-baseline.sh && scripts/measure-baseline.sh --self-test && ! grep -q '/srv/devshare' README.md && grep -qE 'rktb --path \. audit --strict' README.md && grep -qE 'TASK-0023' README.md && grep -qE 'TASK-0024' README.md && ! grep -qE '^[[:space:]]*[^#]*\bpython3?\b' scripts/measure-baseline.sh

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5M: Add Declarative `NovOS` Release Manifest (`amd64` + `arm64`) & Zero-Python Release Verification Harness (`FEAT-0006`, `TASK-0003`, `D5`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5M: Create the declarative `NovOS` `amd64`+`arm64` release manifest (`packaging/novos-manifest.toml`) enumerating all 13 Rust crates, 14 binaries, install assets, and 12 verification scripts, plus the zero-Python `scripts/verify-release.sh` release verification harness (`FEAT-0006`, `TASK-0003`, `D5`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - packaging/novos-manifest.toml (NEW)
  - scripts/verify-release.sh (NEW)
READ_ONLY_REFS:
  - docs/DE_ARCHITECTURE.md:54-135 (24 functional components and system/crate dependency matrix)
  - components/*/Cargo.toml (13 independent Rust packages and 14 binary targets)
  - components/*/bin/*-verify.sh (12 component self-test verification scripts)
  - scripts/measure-baseline.sh:1-25 (zero-Python POSIX/Bash script conventions)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Never create a root `Cargo.toml`. Do not modify any `components/*`, `.rocket/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
scripts/measure-baseline.sh --self-test

[MUTATION_SPEC]
Goal: Provide a single declarative, machine-verifiable `NovOS` consumption manifest (`packaging/novos-manifest.toml`) targeting `amd64` and `arm64` alongside an offline zero-Python verification harness (`scripts/verify-release.sh`) that proves manifest integrity, architecture audit cleanliness, and component self-test coverage ahead of cutting v1.0 (`FEAT-0006`, `TASK-0003`, `D5`).

Contract & Behavior:
  1. `packaging/novos-manifest.toml` (NEW):
     - Top-level keys: `schema_version = 1`, `project = "Project-Tycho"`, `target_release = "v1.0.0-rc1"`, `architectures = ["amd64", "arm64"]`, `excluded_subsystems = ["cups", "sane"]`.
     - `[[rust_crates]]` entries for all **13** independent Rust packages under `components/<id>/Cargo.toml`:
       - `tycho-tiler` (`kind = "lib"`, `binaries = []`, linked directly by `tycho-compositor`)
       - `tycho-compositor` (`tycho-compositor` -> `/usr/bin/tycho-compositor`, `release_features = ["drm-kms", "xwayland"]`)
       - `session-entry` (`tycho-session` -> `/usr/bin/tycho-session`)
       - `audio-media` (`tycho-audio-ctl` -> `/usr/bin/tycho-audio-ctl`)
       - `power-session` (`tycho-power-session` -> `/usr/bin/tycho-power-session`, `release_features = ["gtk4-ui"]`)
       - `network` (`tycho-network-ctl` -> `/usr/bin/tycho-network-ctl`, `tycho-network-helper` -> `/usr/libexec/tycho-network-helper`)
       - `sharing` (`tycho-sharing-ctl` -> `/usr/bin/tycho-sharing-ctl`, `tycho-sharing-helper` -> `/usr/libexec/tycho-sharing-helper`)
       - `tycho-control` (`tycho-control` -> `/usr/bin/tycho-control`, `release_features = ["gtk4-ui"]`)
       - `bar` (`tycho-bar` -> `/usr/bin/tycho-bar`, `release_features = ["gtk4-ui"]`)
       - `launcher` (`tycho-launcher` -> `/usr/bin/tycho-launcher`, `release_features = ["gtk4-ui"]`)
       - `notifications` (`tycho-notifications` -> `/usr/bin/tycho-notifications`, `release_features = ["gtk4-ui"]`)
       - `osd` (`tycho-osd` -> `/usr/bin/tycho-osd`, `release_features = ["gtk4-ui"]`, `optional_features = ["rust-ui"]`)
       - `tycho-files` (`tycho-files` -> `/usr/bin/tycho-files`)
       Each entry includes `id`, `manifest_path = "components/<id>/Cargo.toml"`, `package`, `kind`, `binaries` (array of `{ name, install_path }`), `release_features`, `debian_build_deps`, and `debian_runtime_deps`.
     - `[[install_files]]` entries declaring every runtime script (`components/*/bin/*` excluding `*-verify.sh`), systemd unit (`components/*/systemd/*`), Wayland session desktop file (`components/session-entry/wayland-sessions/tycho.desktop`), Polkit policy XML (`components/*/polkit/*.policy`), PAM config (`components/*/pam/*`), and config template (`components/*/config/*`) with exact repo-relative `source`, system `target`, and octal `mode` (`"0755"` or `"0644"`).
     - `[[verify_scripts]]` entries declaring all **12** component `components/*/bin/*-verify.sh` scripts plus `scripts/measure-baseline.sh` with repo-relative `source` and `args = ["--self-test"]`.
     - `[slots]` documenting pinned default slots (`terminal = "rio"`, `browser = "chromium"`, `browser_novos_override = "ungoogled-chromium"`, `system_monitor = "btop"`, `bluetooth = "bluetui"`, `file_manager = "tycho-files"`).
     - Strictly repo-relative paths and zero sensitive host identifiers.
  2. `scripts/verify-release.sh` (NEW, executable `0755`, `#!/usr/bin/env bash`, `set -euo pipefail`, zero `eval`, zero Python invocations):
     - Supported CLI options:
       - `--manifest <path>`: manifest path to validate (defaults to `packaging/novos-manifest.toml`).
       - `--check-manifest`: validates `schema_version = 1`, `architectures` includes both `"amd64"` and `"arm64"`, every `manifest_path = "..."` and `source = "..."` path is strictly relative (no leading `/` and no `..` path segment) and exists in the repo, every `components/*/Cargo.toml` in the repo is declared in `[[rust_crates]]`, and every `components/*/bin/*-verify.sh` in the repo is declared in `[[verify_scripts]]`.
       - `--check-scripts`: runs `rktb --path . audit --strict` (failing if exit != 0 or output contains `HierarchyDrift`), `scripts/measure-baseline.sh --self-test`, and every `components/*/bin/*-verify.sh --self-test` declared in the manifest.
       - `--check-rust`: iterates every `manifest_path` in `[[rust_crates]]` and runs `(cd <crate_dir> && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace)` (used by operator full release gate `[USER] 5N`, not invoked by `--self-test`).
       - `--self-test`: runs deterministic synthetic tests in a temporary directory proving:
         1. A manifest with a missing `source` file fails `--check-manifest` (non-zero).
         2. A manifest omitting `"arm64"` fails `--check-manifest` (non-zero).
         3. A manifest containing an absolute `/etc/...` or `..` traversal `source` path fails `--check-manifest` (non-zero).
         4. Live repository `--check-manifest` and `--check-scripts` both pass (`0`).
       - `-h` / `--help` prints usage and exits `0`; unknown flags exit `2`.
     - Default invocation with no flags prints usage to stderr and exits `2`.

Must still work:
  - Zero root `Cargo.toml` workspace exists.
  - All 12 component `*-verify.sh` scripts and `scripts/measure-baseline.sh --self-test` pass cleanly when invoked from `scripts/verify-release.sh --check-scripts`.

Drops: none

Tests:
  - `verify_release_self_test` (`scripts/verify-release.sh --self-test`): exercises synthetic manifest rejection cases (missing source, missing `arm64`, absolute/traversal path) plus live repo `--check-manifest` (all 13 crates, all install files, all 12 component verify scripts) and `--check-scripts` (`rktb audit --strict` + zero `HierarchyDrift` + `measure-baseline.sh --self-test` + all 12 component `*-verify.sh --self-test`) -> exits `0`.

[POST_GATE]
rktb --path . audit --strict && test ! -e Cargo.toml && bash -n scripts/verify-release.sh && test -x scripts/verify-release.sh && scripts/verify-release.sh --self-test && grep -qE 'architectures = \["amd64", "arm64"\]' packaging/novos-manifest.toml && ! grep -qE '^[[:space:]]*[^#]*\bpython3?\b' scripts/verify-release.sh

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 5N: Operator Hardware Baseline, `rktb push`, Full Rust Release Gate & v1.0 Tag (`TASK-0022`, `FEAT-0006`, `TASK-0003`)

- **Owner:** Operator (requires hardware session for RAM/VRAM + DRM/KMS VRR verification, `rktb push` tracker sync, full cross-crate Rust release build, and git release tagging).
- **Waits on:** `STEP 5J`, `STEP 5K`, `STEP 5M`.
- **Actions:**
  1. Run `rktb --path . push` to sync the 3 unpushed local features (`network`, `sharing`, `tycho-files`) into `.tracker/` and confirm `rktb --path . audit --strict` emits zero errors and zero warnings.
  2. Run `scripts/verify-release.sh --check-manifest --check-scripts --check-rust` (and verify `(cd components/tycho-compositor && cargo test --all-features)` and `(cd components/osd && cargo test --all-features)`).
  3. Capture hardware RAM/VRAM + DRM/KMS VRR/tearing baseline measurements (`scripts/measure-baseline.sh --label <profile> --out docs/baselines/phase0-ram-vram.md`) and validate `packaging/novos-manifest.toml` against `NovOS` `amd64` + `arm64` build consumption (`TASK-0022`).
  4. After Phase 5B `phase-review` passes and closes `FEAT-0006`, `TASK-0003`, `TASK-0022`, `TASK-0023`, `TASK-0024`, cut the annotated release tag (`git tag -a v1.0.0-rc1 -m "Project-Tycho v1.0.0-rc1"`).

---

### STEP 5O: Ship POSIX `sh` Debian Chromium Drop-In & Remap `chromium-flags.conf` (`BUG-0159`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5O: Add POSIX sh Debian /etc/chromium.d/tycho-wayland drop-in (chromium-wayland.sh), remap chromium-flags.conf to /etc/tycho/chromium-flags.conf in packaging/novos-manifest.toml, and extend tycho-tui-suite-verify.sh + README.md (BUG-0159)

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tui-suite/config/chromium-wayland.sh (NEW)
  - components/tui-suite/bin/tycho-tui-suite-verify.sh
  - packaging/novos-manifest.toml
  - components/tui-suite/README.md
READ_ONLY_REFS:
  - components/tui-suite/config/chromium-flags.conf:1-11 (exact Wayland/PipeWire/keyring flags)
  - components/tui-suite/config/chromium-policy.json:1-9 (managed policy target)
  - scripts/verify-release.sh:99-197 (check_manifest path and schema assertions)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not alter components/tui-suite/config/chromium-flags.conf, components/tui-suite/config/slots.toml, or scripts/verify-release.sh. Do not introduce bashisms, eval, or python in chromium-wayland.sh.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Ensure Debian's `/usr/bin/chromium` wrapper cleanly sources `/etc/chromium.d/tycho-wayland` via POSIX `.` to append Project-Tycho's Wayland, PipeWire, and keyring flags to `CHROMIUM_FLAGS` without executing bare flags as commands, while continuing to ship `chromium-flags.conf` for per-user `~/.config/chromium-flags.conf` reference (`BUG-0159`).

Contract & Behavior:
  1. `components/tui-suite/config/chromium-wayland.sh` (new non-executable `0644` POSIX `sh` drop-in):
     - Valid POSIX `sh` (`sh -n` exits `0`), safe under `set -eu` (`nounset`), zero bashisms, zero `eval` or `python`, and zero `/home/`, `sway`, or `COSMIC` references.
     - Appends the exact 3 Tycho Chromium flags (`--ozone-platform-hint=auto`, `--enable-features=UseOzonePlatform,WebRTCPipeWireCapturer`, `--password-store=gnome-libsecret`) to `CHROMIUM_FLAGS` without clobbering any pre-existing `CHROMIUM_FLAGS` value and exports `CHROMIUM_FLAGS` (e.g., `export CHROMIUM_FLAGS="${CHROMIUM_FLAGS:+${CHROMIUM_FLAGS} }--ozone-platform-hint=auto --enable-features=UseOzonePlatform,WebRTCPipeWireCapturer --password-store=gnome-libsecret"`).
  2. `packaging/novos-manifest.toml`:
     - Replace the single `components/tui-suite/config/chromium-flags.conf -> /etc/chromium.d/tycho-wayland` entry with two `[[install_files]]` entries:
       - `source = "components/tui-suite/config/chromium-flags.conf"`, `target = "/etc/tycho/chromium-flags.conf"`, `mode = "0644"`.
       - `source = "components/tui-suite/config/chromium-wayland.sh"`, `target = "/etc/chromium.d/tycho-wayland"`, `mode = "0644"`.
     - Preserve all other `[[rust_crates]]`, `[[install_files]]`, and `[[verify_scripts]]` entries and maintain zero duplicate targets.
  3. `components/tui-suite/bin/tycho-tui-suite-verify.sh`:
     - Add `CHROMIUM_DROPIN_FILE="$COMP_DIR/config/chromium-wayland.sh"` to required-file existence, zero-`eval`/zero-`python`, and hygiene (`/home/`, `sway`, `COSMIC`) checks.
     - Verify `sh -n "$CHROMIUM_DROPIN_FILE"` exits `0`.
     - Verify sourcing `$CHROMIUM_DROPIN_FILE` in clean `sh -eu` subshells:
       - With `CHROMIUM_FLAGS` unset: exits `0`, exports `CHROMIUM_FLAGS` to child processes, and contains `--ozone-platform-hint=auto`, `--enable-features=UseOzonePlatform,WebRTCPipeWireCapturer`, and `--password-store=gnome-libsecret` with no leading whitespace.
       - With `CHROMIUM_FLAGS="--existing-flag"`: exits `0`, preserves `--existing-flag`, and appends all 3 Tycho flags separated by spaces.
  4. `components/tui-suite/README.md`:
     - Update the Chromium flags & Install Paths section so `config/chromium-flags.conf` maps to `${XDG_CONFIG_HOME:-~/.config}/chromium-flags.conf` (system reference `/etc/tycho/chromium-flags.conf`), add `config/chromium-wayland.sh` mapped to `/etc/chromium.d/tycho-wayland`, and align `config/chromium-policy.json` target to `/etc/chromium/policies/managed/tycho-policy.json` (matching `packaging/novos-manifest.toml`). Keep zero `/home/`, `sway`, or `COSMIC` references so `tycho-tui-suite-verify.sh` hygiene checks pass.

Must still work:
  - `components/tui-suite/config/chromium-flags.conf` remains intact with bare flag lines for per-user `${XDG_CONFIG_HOME:-~/.config}/chromium-flags.conf`.
  - All existing `tycho-tui-suite-verify.sh --self-test` checks (`slots.toml`, `chromium-flags.conf`, `chromium-policy.json`, `tycho-slot-launch` dry-run/override/args/env/user.d/stub/exit-2) and `scripts/verify-release.sh --self-test` continue to pass.

Drops: none

Tests:
  - `chromium_dropin_posix_sourcing` (inside `components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test`): runs `sh -n` on `components/tui-suite/config/chromium-wayland.sh`, sources it under `env -i PATH="$PATH" sh -eu` with unset `CHROMIUM_FLAGS` (asserting exported value equals the 3 expected flags with no leading space) and with `CHROMIUM_FLAGS="--existing-flag"` (asserting `--existing-flag` is preserved alongside all 3 flags) -> exits `0`.
  - `verify_release_manifest_dropin` (`scripts/verify-release.sh --self-test`): validates updated `packaging/novos-manifest.toml` and runs all 12 component verify scripts including `tycho-tui-suite-verify.sh --self-test` -> exits `0`.

[POST_GATE]
rktb --path . audit --strict && test -f components/tui-suite/config/chromium-wayland.sh && sh -n components/tui-suite/config/chromium-wayland.sh && bash -n components/tui-suite/bin/tycho-tui-suite-verify.sh && components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test && scripts/verify-release.sh --self-test && grep -qE '^export CHROMIUM_FLAGS=' components/tui-suite/config/chromium-wayland.sh && grep -qE 'source = "components/tui-suite/config/chromium-wayland\.sh"' packaging/novos-manifest.toml && grep -qE 'target = "/etc/tycho/chromium-flags\.conf"' packaging/novos-manifest.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5P: Exclude `fuse.portal`, `fuse.gvfsd-fuse`, and `nfsd` in `tycho-files` `is_virtual_filesystem` (`BUG-0160`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5P: Add fuse.portal, fuse.gvfsd-fuse, and nfsd to is_virtual_filesystem in components/tycho-files/src/ops.rs so live portal/GVFS/nfsd pseudo-mounts are excluded from prioritize_mounts_for_ui (BUG-0160)

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-files/src/ops.rs
READ_ONLY_REFS:
  - components/tycho-files/src/tui.rs:125-135 (prioritize_mounts_for_ui startup caller)
  - components/tycho-files/src/tui.rs:1488-1495 (prioritize_mounts_for_ui refresh caller)
  - components/tycho-files/src/main.rs:200-210 (prioritize_mounts_for_ui inspect caller)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not create a root Cargo.toml or weaken existing mount retention for removable, cifs, nfs, nfs4, fuse.sshfs, zfs, virtiofs, or overlay root (/) mounts.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Stop live Wayland session pseudo-mounts (`fuse.portal` at `/run/user/<uid>/doc`, `fuse.gvfsd-fuse` at `/run/user/<uid>/gvfs`, and `nfsd` at `/proc/fs/nfsd`) from leaking into `tycho-files`'s Mounts UI while retaining all real storage, removable, network, ZFS/virtiofs, and `/` overlay mounts (`BUG-0160`).

Contract & Behavior:
  1. `components/tycho-files/src/ops.rs`:
     - Extend `pub fn is_virtual_filesystem(fs_type: &str) -> bool` (preserving its case-insensitive ASCII matching) to return `true` for `"fuse.portal"`, `"fuse.gvfsd-fuse"`, and `"nfsd"` in addition to all currently matched virtual filesystems.
     - Keep `is_virtual_filesystem` returning `false` for real/storage/network FUSE and filesystem types including `"fuse.sshfs"`, `"fuseblk"`, `"cifs"`, `"nfs"`, `"nfs4"`, `"zfs"`, `"virtiofs"`, `"ext4"`, `"exfat"`, `"btrfs"`, and `"xfs"`.
     - Preserve `prioritize_mounts_for_ui` filtering and sort ordering (`removable` first, then `mount_point`, then `device`, always retaining `mount.mount_point == Path::new("/")` even when `fs_type == "overlay"`).

Must still work:
  - `tycho_files_tar_early_stop_and_mount_prioritization` and `tycho_files_prioritize_mounts_retains_network_zfs_and_overlay_root` continue to pass unchanged.
  - All other `components/tycho-files` unit and integration tests pass with zero clippy warnings.

Drops: none

Tests:
  - `tycho_files_virtual_fs_excludes_portal_gvfs_and_nfsd` (in `components/tycho-files/src/ops.rs`): asserts `is_virtual_filesystem` returns `true` for `"fuse.portal"`, `"FUSE.PORTAL"`, `"fuse.gvfsd-fuse"`, and `"nfsd"`, returns `false` for `"fuse.sshfs"`, `"nfs"`, `"nfs4"`, `"cifs"`, `"zfs"`, and `"virtiofs"`, and feeds synthetic `/proc/mounts` lines containing `portal /run/user/1000/doc fuse.portal`, `gvfsd-fuse /run/user/1000/gvfs fuse.gvfsd-fuse`, and `nfsd /proc/fs/nfsd nfsd` alongside removable `/dev/sdb1`, `overlay /`, `//192.0.2.10/share /mnt/nas cifs`, `192.0.2.10:/export/media /mnt/nfs nfs4`, `testuser@example.com:/data /mnt/sshfs fuse.sshfs`, `tank/home /home zfs`, and `hostshare /mnt/host virtiofs` through `parse_proc_mounts` + `prioritize_mounts_for_ui` -> confirms `/run/user/1000/doc`, `/run/user/1000/gvfs`, and `/proc/fs/nfsd` are absent while all 7 real mounts remain in removable-first sorted order.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-files && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE '"fuse\.portal"' components/tycho-files/src/ops.rs && grep -qE '"fuse\.gvfsd-fuse"' components/tycho-files/src/ops.rs && grep -qE '"nfsd"' components/tycho-files/src/ops.rs && grep -qE 'fn tycho_files_virtual_fs_excludes_portal_gvfs_and_nfsd' components/tycho-files/src/ops.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5Q: Reconcile `docs/baselines/phase0-ram-vram.md` Matrix & Takeaways from Committed COSMIC Captures

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5Q: Populate docs/baselines/phase0-ram-vram.md Test Matrix and Takeaways from the committed 2026-12-09 COSMIC raw captures while preserving Raw Captures verbatim

[SCOPE_LOCK]
ALLOWED_FILES:
  - docs/baselines/phase0-ram-vram.md
READ_ONLY_REFS:
  - docs/baselines/phase0-ram-vram.md:181-229 (committed 2026-12-09 COSMIC raw captures)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify or delete any lines in `## 4. Raw Captures` or `## 2. Capture Protocol`. Do not introduce real hostnames, usernames, IPs, or personal identifiers.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Replace the stale `TBD` / `Deferred (COSMIC laptop unavailable)` placeholders in `docs/baselines/phase0-ram-vram.md` `## 1. Test Matrix` and `## 3. Takeaways & Budget Thresholds` with the exact measured values and analysis from the committed `2026-12-09` stock COSMIC raw captures ahead of `v1.0.0-rc1`.

Contract & Behavior:
  1. `docs/baselines/phase0-ram-vram.md` (`## 1. Test Matrix`):
     - Populate the `cosmic-steam-closed` row from `2026-12-09T11:54:30Z`: Arch `x86_64`, Session `COSMIC (wayland-1)`, RAM Used `9483`, Swap Used `0`, VRAM Used `856`, Top Compositor/Shell RSS `` `cosmic-comp: 356 MiB` ``, noting `kernel 7.2.15-76070215-generic` and active non-idle dev session (`antigravity`, 5× `chrome`, `language_server`, `lamco-rdp-serve`).
     - Populate the `cosmic-steam-open` row from `2026-12-09T11:55:15Z`: Arch `x86_64`, Session `COSMIC (wayland-1)`, RAM Used `9655`, Swap Used `4`, VRAM Used `1192`, Top Compositor/Shell RSS `` `cosmic-comp: 356 MiB` ``, noting `kernel 7.2.15-76070215-generic` and active dev session with `steam` (`488 MiB`) + top `steamwebhelper` (`472`, `373 MiB`) active.
     - Keep the `lean-steam-closed` and `lean-steam-open` rows intact.
  2. `docs/baselines/phase0-ram-vram.md` (`## 3. Takeaways & Budget Thresholds`):
     - Replace the stale `Pending — stock COSMIC captures ... deferred` bullet with the concrete measured comparison:
       - Compositor RSS delta: `cosmic-comp: 356 MiB` vs. `sway: 148 MiB` (**+208 MiB** / ~2.4× higher compositor RSS under active dev workloads).
       - COSMIC Steam-open overhead (`11:55:15Z` vs. `11:54:30Z`): **+172 MiB RAM** (`9483 -> 9655 MiB`), **+4 MiB swap** (`0 -> 4 MiB`), **+336 MiB VRAM** (`856 -> 1192 MiB`), **+0 MiB compositor RSS** (`cosmic-comp: 356 MiB`).
       - Explicitly note that both sets of captures ran on non-idle active dev sessions (COSMIC session also had 5× `chrome` and `lamco-rdp-serve` open), so compositor RSS (`356 MiB` vs. `148 MiB`) is the primary apples-to-apples metric while total session RAM/VRAM reflects active workstation load.
     - Preserve the `sway` Steam-open overhead bullet and the `<= 150 MiB` `tycho-compositor` RSS regression target (updating the phrasing to remove "once the COSMIC laptop is available").
  3. Preserve `## 2. Capture Protocol` and `## 4. Raw Captures` verbatim (all 7 raw capture blocks intact).

Must still work:
  - `scripts/measure-baseline.sh --out` append contract (`## 4. Raw Captures` remains the final section in `docs/baselines/phase0-ram-vram.md`).
  - `scripts/measure-baseline.sh --self-test` and `rktb --path . audit --strict` pass cleanly.

Drops: none

Tests:
  - `baseline_matrix_reconciled` (verified via `[POST_GATE]`): confirms both `cosmic-steam-closed` and `cosmic-steam-open` matrix rows match `## 4. Raw Captures` exact metrics (`9483`/`0`/`856` and `9655`/`4`/`1192`, `cosmic-comp: 356 MiB`), `+208 MiB` compositor delta is documented, all `TBD` / `Deferred (COSMIC laptop unavailable)` placeholders are gone, and `## 4. Raw Captures` final capture header remains intact -> exits `0`.

[POST_GATE]
rktb --path . audit --strict && scripts/measure-baseline.sh --self-test && grep -qE '^\| `cosmic-steam-closed` \| `x86_64` \| `COSMIC \(wayland-1\)` \| 9483 \| 0 \| 856 \| `cosmic-comp: 356 MiB`' docs/baselines/phase0-ram-vram.md && grep -qE '^\| `cosmic-steam-open` \| `x86_64` \| `COSMIC \(wayland-1\)` \| 9655 \| 4 \| 1192 \| `cosmic-comp: 356 MiB`' docs/baselines/phase0-ram-vram.md && grep -qE '\+208 MiB' docs/baselines/phase0-ram-vram.md && grep -qE '^### Capture: cosmic-steam-open \(2026-12-09T11:55:15Z\)' docs/baselines/phase0-ram-vram.md && ! grep -qE '\bTBD\b|Deferred \(COSMIC laptop unavailable\)' docs/baselines/phase0-ram-vram.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 5R: Operator Final DE v1.0 Release Gate & `v1.0.0-rc1` Tag (`FEAT-0006`, `TASK-0003`)

- **Owner:** Operator (requires full cross-crate Rust release verification, `NovOS` `amd64`/`arm64` build consumption check, and annotated git release tagging).
- **Waits on:** `STEP 5O`, `STEP 5P`, `STEP 5Q`.
- **Actions:**
  1. Run `scripts/verify-release.sh --check-manifest --check-scripts --check-rust` across all 13 Rust crates, 53 install assets, and 12 component verify scripts, plus `(cd components/tycho-compositor && cargo test --all-features)` and `(cd components/osd && cargo test --all-features)`.
  2. Validate `packaging/novos-manifest.toml` consumption in `NovOS` (`amd64` + `arm64`), confirming `/etc/chromium.d/tycho-wayland` sources cleanly under Debian's `/usr/bin/chromium` wrapper.
  3. After Phase 5B.1 `phase-review` passes and closes `BUG-0159`, `BUG-0160`, `FEAT-0006`, and `TASK-0003`, cut the annotated release tag (`git tag -a v1.0.0-rc1 -m "Project-Tycho v1.0.0-rc1"`).

---

### STEP 5S: Eliminate `tycho-greeter-verify.sh` `mock_cli_comp` Startup/`SIGTERM` PID Race (`BUG-0163`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 5S: Synchronize mock_session_cli with atomic mock_cli_comp PID recording in components/greeter/bin/tycho-greeter-verify.sh test 5a so --self-test and verify-release.sh --check-scripts pass deterministically

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/greeter/bin/tycho-greeter-verify.sh
READ_ONLY_REFS:
  - components/greeter/bin/tycho-greeter-session:65-85,154-177 (cleanup SIGTERM trap, COMPOSITOR_PID spawn, wait-ready --pid invocation)
  - components/greeter/bin/tycho-greeter-verify.sh:220-302 (test 5a mock_cli_comp, mock_session_cli, and post-run assertions)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify components/greeter/bin/tycho-greeter-session or weaken any assertions across stages [1/7]–[7/7]. Do not introduce python/python3, eval, or real hostnames/usernames/IPs.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Eliminate the flaky startup/SIGTERM PID-recording race in `components/greeter/bin/tycho-greeter-verify.sh` test 5a (`BUG-0163`) so `components/greeter/bin/tycho-greeter-verify.sh --self-test` and `scripts/verify-release.sh --check-scripts` pass deterministically even when `mock_cli_comp` starts slightly after `mock_session_cli`.

Contract & Behavior:
  1. `components/greeter/bin/tycho-greeter-verify.sh` (test 5a, `mock_cli_comp` and `mock_session_cli`):
     - In `mock_cli_comp`, pause briefly (`sleep 0.05`) before writing its PID to deterministically exercise the `BUG-0163` startup-order race, then write `$$` atomically into `$mock_cli_comp_pid_file` via `${mock_cli_comp_pid_file}.tmp` followed by `mv -f "${mock_cli_comp_pid_file}.tmp" "$mock_cli_comp_pid_file"` so observers never read a 0-byte or partially written PID file, before sleeping (`sleep 0.5`) and exiting `1`.
     - In `mock_session_cli`, write `"$*"` to `$mock_cli_args_file` first, parse the `--pid <comp_pid>` argument from `"$@"`, and then wait in a bounded poll loop (up to 200 iterations of `sleep 0.01`, ~2s max) until `[[ -s "$mock_cli_comp_pid_file" ]]` succeeds or (when a numeric `comp_pid` was parsed) `! kill -0 "$comp_pid" 2>/dev/null`, before returning `exit 1`.
     - Tighten the post-run PID-file check from `[[ -f "$mock_cli_comp_pid_file" ]]` to `[[ -s "$mock_cli_comp_pid_file" ]]` while preserving the exact `expected_mock_cli_args`, `mock_cli_regreet_marker`, `mock_cli_sock`, and `live_listener_pid` assertions unchanged.
     - Preserve executable mode (`0755`) and zero-Python/zero-`eval` bash hygiene.

Must still work:
  - All 7 stages of `components/greeter/bin/tycho-greeter-verify.sh --self-test` (including test 4a–4d socket safety, test 5b real `tycho-session` `SO_PEERCRED` subtests when built, and stages 6–7 mock lifecycle & teardown).
  - `components/greeter/bin/tycho-greeter-verify.sh --help` exits `0`; unknown flags exit `2`.
  - No leaked temporary directories under `/tmp` or leftover `perl`/mock compositor background processes after `--self-test`.
  - `scripts/verify-release.sh --check-manifest --check-scripts` exits `0`.

Drops: none

Tests:
  - `greeter_verify_mock_cli_pid_sync_under_startup_delay`: run `components/greeter/bin/tycho-greeter-verify.sh --self-test` 5 consecutive times (with `mock_cli_comp` delaying `0.05s` before atomic PID file creation and `mock_session_cli` polling until `$mock_cli_comp_pid_file` is non-empty or `--pid` exits) plus `scripts/verify-release.sh --check-manifest --check-scripts` -> all 5 runs and the release script gate exit `0` with zero `FAIL: mock-cli compositor did not record its PID` errors.

[POST_GATE]
rktb --path . audit --strict && bash -n components/greeter/bin/tycho-greeter-verify.sh && grep -qE 'mock_cli_comp_pid_file.*\.tmp' components/greeter/bin/tycho-greeter-verify.sh && grep -qE '\[\[ -s "\$mock_cli_comp_pid_file" \]\]' components/greeter/bin/tycho-greeter-verify.sh && for i in 1 2 3 4 5; do components/greeter/bin/tycho-greeter-verify.sh --self-test || exit 1; done && scripts/verify-release.sh --check-manifest --check-scripts

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### [USER] 5T: Operator Final DE v1.0 Release Gate & `v1.0.0-rc1` Tag (`FEAT-0006`, `TASK-0003`)

- **Owner:** Operator (requires full cross-crate Rust release verification, `NovOS` `amd64`/`arm64` build consumption check, and annotated git release tagging).
- **Waits on:** `STEP 5S`.
- **Actions:**
  1. Run `scripts/verify-release.sh --check-manifest --check-scripts --check-rust` across all 13 Rust crates, 53 install assets, and 12 component verify scripts (`tycho-compositor` and `osd` `--all-features` tests already passed in `[USER] 5R`; re-run if desired).
  2. Validate `packaging/novos-manifest.toml` consumption in `NovOS` (`amd64` + `arm64`), confirming `/etc/chromium.d/tycho-wayland` sources cleanly under Debian's `/usr/bin/chromium` wrapper.
  3. After Phase 5B.2 `phase-review` passes and closes `BUG-0163`, `FEAT-0006`, and `TASK-0003`, cut the annotated release tag (`git tag -a v1.0.0-rc1 -m "Project-Tycho v1.0.0-rc1"`).


---

### STEP 5U: Fix `tycho-tiler` `Standard16x9` Zone Presets, Add Focus & `unbond` Primitives, and Align `Slid`-Only Settle (`BUG-0167`, `TASK-0164`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5U: Add profile-aware `ZonePreset::rects_for_profile` for `6x6` `Standard16x9` (`BUG-0167`), add `Layout::focus_direction` / `Layout::focus_next` and Sticky `unbond`, and restrict `settle_moved` strictly to `MoveCause::Slid` victims (`TASK-0164`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-tiler/src/lib.rs
  - components/tycho-tiler/src/grid.rs
  - components/tycho-tiler/src/slippery.rs
  - components/tycho-tiler/src/sticky.rs
READ_ONLY_REFS:
  - TILER_SPEC.md:23-88 (Coordinate System, Adaptive Monitor Profiles, resize push-slide-settle §4.2, Sticky EdgeBond §4.5)
  - components/tycho-compositor/src/layout_bridge.rs:622-670 (apply_zone_preset caller contract)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-tiler/Cargo.toml` (zero Wayland/Smithay/Cosmic dependencies must hold), `components/tycho-compositor/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `TILER_SPEC.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Make `ZonePreset` produce valid in-bounds `>= 2x2` rectangles on `6x6` `Standard16x9` lattices (`BUG-0167`), expose deterministic directional and cyclic focus helpers plus Sticky `unbond` (`TASK-0164`), and align `Layout::resize` gravity settle with `TILER_SPEC.md` §4.2 so only `Slid` tiles settle downward while `Pushed` tiles preserve vertical elevation.

Contract & Behavior:
  1. `components/tycho-tiler/src/grid.rs` (`ZonePreset`):
     - Add `pub fn rects_for_profile(self, profile: AspectProfile) -> Vec<Rect>`:
       - For `AspectProfile::SuperUltrawide32x9 | AspectProfile::Wide21x9` (`12x6`): return the existing full-height `12`-column zones (`Cockpit`: `[(0,0,3,6), (3,0,9,6), (9,0,12,6)]`, `TripleEqual`: `[(0,0,4,6), (4,0,8,6), (8,0,12,6)]`, `Dual16x9`: `[(0,0,6,6), (6,0,12,6)]`).
       - For `AspectProfile::Standard16x9` (`6x6`, `min_span == (2, 2)`):
         - `ZonePreset::Dual16x9` -> `[(0, 0, 3, 6), (3, 0, 6, 6)]` (two 50% columns, each `3x6`).
         - `ZonePreset::TripleEqual` -> `[(0, 0, 2, 6), (2, 0, 4, 6), (4, 0, 6, 6)]` (three equal columns, each `2x6` >= `min_span`).
         - `ZonePreset::Cockpit` -> `[(0, 0, 4, 6), (4, 3, 6, 6), (4, 0, 6, 3)]` (primary `4x6` left cockpit pane + stacked `2x3` top-right and `2x3` bottom-right auxiliary panes, keeping all 3 zones `>= 2x2` within `6x6` bounds with zero overlap).
     - Keep `pub fn rects(self) -> Vec<Rect>` delegating to `self.rects_for_profile(AspectProfile::SuperUltrawide32x9)` so existing `12x6` callers remain source-compatible.
  2. `components/tycho-tiler/src/slippery.rs` (`Layout` focus primitives & `Slid`-only settle):
     - Add `pub fn focus_next(&self, current: Option<TileId>, reverse: bool) -> Option<TileId>`:
       - Order tiles deterministically in reading order: top row first (`rect.y1` descending), then left-to-right (`rect.x0` ascending), then `id` ascending.
       - Return `None` when `self.tiles` is empty.
       - When `current` is `None` or not present in `self.tiles`, return the first reading-order tile when `!reverse` and the last reading-order tile when `reverse`.
       - Otherwise advance (`!reverse`) or step backward (`reverse`) by 1 modulo `self.tiles.len()` (returning `Some(id)` even for a single tile).
     - Add `pub fn focus_direction(&self, from: TileId, direction: Direction) -> Result<Option<TileId>, LayoutError>`:
       - Return `Err(LayoutError::TileNotFound(from))` if `from` is not in `self.tiles`.
       - Consider only candidate tiles strictly in `direction` relative to `active = self.tile(from)` (in bottom-left Y-up coordinates: `Right` => `cand.x0 >= active.x1` or if none, center `2*cx > 2*ax` with `cand.x0 > active.x0`; `Left` => `cand.x1 <= active.x0` or center `2*cx < 2*ax` with `cand.x1 < active.x1`; `Up` => `cand.y0 >= active.y1` or center `2*cy > 2*ay` with `cand.y0 > active.y0`; `Down` => `cand.y1 <= active.y0` or center `2*cy < 2*ay` with `cand.y1 < active.y1`), preferring non-overlapping boundary-facing neighbors (`cand.x0 >= active.x1`, etc.) first.
       - Rank candidates deterministically by: (1) whether projections on the orthogonal axis overlap (`overlap_len > 0` preferred over `0`), (2) primary edge gap ascending, (3) orthogonal center distance `|(cand_orth_mid) - (active_orth_mid)|` ascending, (4) reading-order tie-breaker (`-cand.y1`, `cand.x0`, `cand.id`). Return `Ok(None)` when no tile lies in `direction`.
     - In `displace_overlaps` / `settle_moved`: record a victim index in `slid_indices` **only** when its accepted displacement `cause == MoveCause::Slid` (never when `cause == MoveCause::Pushed`). `settle_moved` settles only `slid_indices`, so a tile pushed upward or horizontally over empty lower space does not collapse downward to `y0 = 0`, while T1 and T2 (`Slid` victims) continue to settle identically.
  3. `components/tycho-tiler/src/sticky.rs` & `src/lib.rs` (`unbond` + re-exports):
     - Add `pub fn unbond(windows: &mut [FloatingWindow], id: TileId) -> bool`:
       - If `id` is not found or has `group == None`, return `false`.
       - Clear `w.group = None` on `id`. If at most 1 remaining window in `windows` still holds that former `GroupId`, clear that singleton's `group = None` as well so no orphan 1-window `GroupId` remains; if 2+ remaining windows still share that `GroupId`, recompute connected components under `rects_share_collinear_seam` — clearing `group = None` on any isolated singleton component and keeping existing `GroupId` on the first multi-window connected component (assigning fresh deterministic non-colliding `GroupId`s `max_existing_group_id + 1..` if removing `id` split a 4+ window group into two separate multi-window touching components). Return `true`.
     - Re-export `unbond` from `components/tycho-tiler/src/lib.rs`.

Must still work:
  - All existing Slippery Tiles spec tests (`t1`–`t12`), Sticky `snap`/`bond_touching`/`resize_floating_seam` T-junction tests, startup profile tests, `proptest` invariants, and `cargo_toml_has_zero_wayland_or_smithay_deps`.
  - `ZonePreset::rects(self)` continues returning `12x6` rectangles without breaking `tycho-compositor` before `STEP 5W` lands.

Drops: none

Tests:
  - `zone_presets_standard_16x9_fit_6x6_layout`: verify `Cockpit`, `TripleEqual`, and `Dual16x9` via `rects_for_profile(AspectProfile::Standard16x9)` all pass `Layout::from_tiles(AspectProfile::Standard16x9, ...)` and cover `1920x1080` via `lattice_to_pixels` with zero overlaps or out-of-bounds errors.
  - `focus_next_and_focus_direction_reading_order_and_ties`: place 4+ tiles on `12x6` and `6x6` layouts and verify `focus_next(..., false/true)` wrap-around plus `focus_direction` across `Left`/`Right`/`Up`/`Down`, orthogonal-overlap preference, `Ok(None)` at screen edges, and `Err(LayoutError::TileNotFound)` for unknown IDs.
  - `pushed_victim_does_not_settle_while_slid_victim_settles`: grow active tile `Right` pushing a top-row neighbor `(3, 3, 6, 6)` to `(4, 3, 7, 6)` with empty floor `(4, 0, 7, 3)` underneath -> neighbor stays at `y = 3..6` (`MoveCause::Pushed`, zero `MoveCause::Settled`), while `t1_resize_slide_and_settle` (`MoveCause::Slid`) still settles to `y = 0..4`.
  - `unbond_clears_target_and_singleton_survivors`: bond 2 windows -> `unbond` clears both `group` fields to `None`; bond 3 collinear windows `A-B-C` -> `unbond` on middle `B` clears `A`, `B`, `C` (no touching multi-window component left), while `unbond` on end `C` keeps `A-B` bonded.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-tiler && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace) && grep -qE 'pub fn rects_for_profile' components/tycho-tiler/src/grid.rs && grep -qE 'pub fn focus_direction' components/tycho-tiler/src/slippery.rs && grep -qE 'pub fn focus_next' components/tycho-tiler/src/slippery.rs && grep -qE 'pub fn unbond' components/tycho-tiler/src/sticky.rs && grep -qE 'fn zone_presets_standard_16x9_fit_6x6_layout' components/tycho-tiler/src/grid.rs && grep -qE 'fn pushed_victim_does_not_settle_while_slid_victim_settles' components/tycho-tiler/src/slippery.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5V: Wire Physical `PointerAxis` Scrolling + `winit` Relative Motion and DRM/KMS Pointer Cursor Rendering (`BUG-0171`, `BUG-0172`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5V: Route physical `InputEvent::PointerAxis` scroll events on DRM/KMS & `winit` plus relative `InputEvent::PointerMotion` on `winit` (`BUG-0171`), and implement `CursorImageStatus` tracking + software `GlowRenderer` cursor compositing for DRM/KMS & screencopy (`BUG-0172`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/shell.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/capture.rs
  - components/tycho-compositor/src/drm_backend.rs
  - components/tycho-compositor/src/main.rs
READ_ONLY_REFS:
  - components/tycho-compositor/src/virtual_input.rs:346-402 (AxisFrame forwarding reference)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-compositor/Cargo.toml`, `components/tycho-tiler/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Make physical mouse wheels and touchpads scroll Wayland/XWayland clients smoothly on both `drm-kms` and `winit` (and relative mouse motion work on `winit`), and render a visible, hotspot-accurate pointer cursor (client surface cursor, built-in default arrow fallback, or hidden cursor) on DRM/KMS and screencopy outputs.

Contract & Behavior:
  1. `components/tycho-compositor/src/state.rs`, `src/drm_backend.rs`, and `src/main.rs` (`BUG-0171` physical `PointerAxis` & `winit` `PointerMotion`):
     - Add a backend-agnostic helper on `TychoCompositorState`:
       `pub fn handle_pointer_axis<B: smithay::backend::input::InputBackend>(&mut self, event: &B::PointerAxisEvent)` (plus a direct testable `pub fn handle_pointer_axis_frame(&mut self, frame: AxisFrame)`):
       - Calls `self.notify_idle_activity()`.
       - Builds a `smithay::input::pointer::AxisFrame::new(event.time_msec()).source(event.source())`.
       - For each `[Axis::Horizontal, Axis::Vertical]`:
         - Reads `relative_direction(axis)` and sets `frame = frame.relative_direction(axis, dir.into())`.
         - Extracts `amount(axis)`, falling back to `amount_v120(axis).map(|v120| v120 * 15.0 / 120.0)` when `amount(axis)` is `None` (discrete wheel ticks without pixel amount).
         - When a non-zero value or `amount_v120` or finger-stop (`event.source() == AxisSource::Finger && amount == Some(0.0)`) is present, populates `.value(axis, val)`, optional `.v120(axis, v120 as i32)`, and `.stop(axis)` when `amount == Some(0.0) && event.source() == AxisSource::Finger`.
       - When at least one axis carries a value, v120 step, or stop, forwards `pointer.axis(self, frame)` followed by `pointer.frame(self)` on `self.seat.get_pointer()` (including while session-locked if lock surface holds pointer focus).
     - Wire `InputEvent::PointerAxis { event } => state.handle_pointer_axis::<_>(&event)` in **both** `drm_backend.rs` (`libinput_backend` source) and `main.rs` (`WinitEvent::Input`), and wire `InputEvent::PointerMotion { event } => state.handle_pointer_motion_delta((event.delta_x(), event.delta_y()), event.time_msec())` in `main.rs` (`WinitEvent::Input`).
     - In `handle_pointer_motion_logical`, call `self.request_redraw()` whenever the cursor is visible on DRM/software-cursor paths (or whenever logical pointer coordinates change while `cursor_status != CursorImageStatus::Hidden`) so moving the mouse repaints the cursor immediately without waiting for client surface damage.
  2. `components/tycho-compositor/src/shell.rs`, `src/state.rs`, `src/capture.rs`, `src/drm_backend.rs`, and `src/main.rs` (`BUG-0172` cursor tracking & rendering):
     - Track `cursor_status: CursorImageStatus` (initialized to `CursorImageStatus::default_named()`) and a pre-initialized `default_cursor_buffer: MemoryRenderBuffer` (crisp high-contrast `24x24` `Fourcc::Argb8888` black-outlined white pointer arrow bitmap at tip hotspot `(0, 0)`, zero external icon-theme file dependency) on `TychoCompositorState`.
     - Implement `SeatHandler::cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus)` in `shell.rs`: if `image` is `CursorImageStatus::Surface(ref s)` and `!s.is_alive()`, fall back to `CursorImageStatus::default_named()`; store `self.cursor_status = image` and call `self.request_redraw()`. Also validate liveness before rendering so a destroyed client cursor surface cleanly reverts to `CursorImageStatus::default_named()`.
     - In `capture.rs`:
       - Add a `draw_cursor: bool` parameter (or dedicated `render_output_or_lock_glow_with_cursor`) used with `draw_cursor = true` on `drm_backend.rs` scanout and `fulfill_pending_screencopies_glow_impl` (keeping `draw_cursor = false` on nested `winit` window presentation so the host desktop cursor is not double-drawn, while `zwlr_screencopy_frame_v1` `paint_cursors` is respected if tracked or rendered cleanly).
       - Note Smithay element ordering (`smithay::desktop::space::render_output` puts `custom_elements` **in front of** `space_render_elements`): build cursor render elements (`WaylandSurfaceRenderElement<GlowRenderer>` from `render_elements_from_surface_tree` subtracted by `CursorImageSurfaceData` hotspot scaled to physical coordinates when `CursorImageStatus::Surface(wl_surface)` is committed, or `MemoryRenderBufferRenderElement<GlowRenderer>` from `default_cursor_buffer` when `CursorImageStatus::Named(_)`, or empty when `CursorImageStatus::Hidden`) using a `render_elements!` enum and pass them as `custom_elements` (and prepend them ahead of `lock_surface` elements while session-locked so the user can see the cursor on `swaylock` / lock screens!).
       - Send `send_frames_surface_tree` to any active `CursorImageStatus::Surface(ref cursor_surface)` during frame callback dispatch in `drm_backend.rs` and `main.rs` so animated client cursors never stall.

Must still work:
  - `zwlr_virtual_pointer_v1` axis/motion/button events, Sticky `Meta + BTN_LEFT` floating window drags, `ext-session-lock-v1` blackout security (never leaking workspace windows while locked), and `--no-default-features`, `--features winit-backend`, `--features drm-kms`, and `--all-features` builds.

Drops: none

Tests:
  - `pointer_axis_frame_delivers_wl_pointer_axis_and_v120_to_client`: connect a Wayland client over `init_headless_compositor`, map and focus a surface under the pointer, dispatch `handle_pointer_axis_frame` with vertical wheel (`value` + `v120`) and finger scroll-stop -> client `wl_pointer` receives `AxisSource`, `Axis`, `AxisValue120`, `AxisStop`, and `Frame`.
  - `cursor_image_handler_tracks_named_hidden_and_dead_surface_fallback`: set `CursorImageStatus::Hidden`, `CursorImageStatus::Named`, and a client `wl_surface` cursor via `wl_pointer.set_cursor` (with hotspot `(4, 2)`), verify `state.cursor_status()` updates and requests redraw, then destroy the cursor `wl_surface` and verify automatic fallback to `CursorImageStatus::default_named()`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --all-features) && grep -qE 'pub fn handle_pointer_axis' components/tycho-compositor/src/state.rs && grep -qE 'PointerAxis' components/tycho-compositor/src/drm_backend.rs && grep -qE 'PointerMotion \{' components/tycho-compositor/src/main.rs && grep -qE 'fn pointer_axis_frame_delivers_wl_pointer_axis_and_v120_to_client' components/tycho-compositor/src/state.rs && grep -qE 'fn cursor_image_handler_tracks_named_hidden_and_dead_surface_fallback' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5W: Add Core Tiling-WM Actions, Fullscreen Guards, and User `keybinds.toml` Parser (`TASK-0165`, `BUG-0018`, `BUG-0167`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5W: Wire `ZonePreset::rects_for_profile` + fullscreen tiled-action guards in `WorkspaceSet` (`BUG-0167`, `BUG-0018`), add core tiling-WM actions (focus cycle/direction, `CloseActive`, `MoveToWorkspace`, `ApplyZonePreset`, slot/capture/power/audio hotkeys) across input + IPC, and add a declarative `keybinds.toml` parser (`TASK-0165`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/layout_bridge.rs
  - components/tycho-compositor/src/input.rs
  - components/tycho-compositor/src/ipc.rs
  - components/tycho-compositor/src/state.rs
READ_ONLY_REFS:
  - components/tycho-tiler/src/grid.rs:243-325 (ZonePreset::rects_for_profile)
  - components/tycho-tiler/src/slippery.rs:100-210 (focus_next, focus_direction)
  - components/tycho-control/src/slots.rs:41-175 (canonical slot IDs)
  - components/power-session/src/main.rs:1-120 (`tycho-power-session --key` names)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-compositor/Cargo.toml`, `components/tycho-tiler/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub fn rects_for_profile' components/tycho-tiler/src/grid.rs && grep -qE 'pub fn focus_direction' components/tycho-tiler/src/slippery.rs && grep -qE 'pub fn handle_pointer_axis' components/tycho-compositor/src/state.rs

[MUTATION_SPEC]
Goal: Provide a complete daily-driver keyboard window-management workflow (`Meta+Tab` / `Meta+Shift+Tab`, `Meta+H/J/K/L`, `Meta+Q` / `Meta+Shift+C` window close, `Meta+Shift+1..9` move-to-workspace, `Meta+F1/F2/F3` zone presets, and slot/screenshot/media/lock hotkeys) customizable via `/etc/tycho/keybinds.toml` + `~/.config/tycho/keybinds.toml`, while guarding fullscreen windows and `16:9` zone presets cleanly.

Contract & Behavior:
  1. `components/tycho-compositor/src/layout_bridge.rs` (`BUG-0167`, `BUG-0018`, focus & workspace-move bridge):
     - Add `BridgeError::WindowFullscreen(u64)`.
     - In `resize_active`, `move_active`, and `edge_jump_active`: if the focused window is in `WindowMode::Fullscreen { .. }`, return `Err(BridgeError::WindowFullscreen(id.0))` without mutating background `ws.layout` tiles.
     - In `apply_zone_preset`: replace `preset.rects()` with `preset.rects_for_profile(profile)` so `Standard16x9` (`6x6`) outputs succeed with 2–3+ tiled windows. For overflow tiles beyond `zone_rects.len()`, if an overflow tile's current mode is `WindowMode::Fullscreen { restore: SavedMode::Tiled }`, transition its saved restore mode to `WindowMode::Fullscreen { restore: SavedMode::Floating(centered) }` (keeping it fullscreen at `full_output_rect()` rather than forcefully dropping fullscreen), and otherwise transition it to `WindowMode::Floating(centered)`.
     - Add `pub fn focus_next(&mut self, reverse: bool) -> Option<TileId>`: cycles across the active workspace's windows (tiled windows in `ws.layout` reading order followed by `ws.floating` in deterministic order; uses `Layout::focus_next` when all windows on the workspace are tiled), updates `ws.focused`, and returns the newly focused `TileId`.
     - Add `pub fn focus_direction(&mut self, direction: Direction) -> Result<Option<TileId>, BridgeError>`: resolves directional focus from the active focused window (`Layout::focus_direction` for tiled windows; pixel-center directional nearest-neighbor across active-workspace windows when floating), updates `ws.focused` when `Some(next)` is found, and returns `Ok(Some(next))` or `Ok(None)`.
     - Add `pub fn move_window_to_workspace(&mut self, id: TileId, target_ws: u32) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError>` and `pub fn move_active_to_workspace(&mut self, target_ws: u32) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError>`:
       - Rejects `target_ws == 0` with `Err(BridgeError::InvalidWorkspace(0))`. No-op (`Ok(Vec::new())`) if `record.workspace == target_ws`.
       - Removes `id` from the source workspace (`layout` or `floating`), updates source `ws.focused` fallback to the remaining last tiled/floating window, ensures `target_ws`, places `id` on `target_ws` preserving mode (`Tiled` via `target.layout.place(id)` falling back to floating centered on `NoFit`, `Floating(rect)` clamped into usable area, `Fullscreen { restore }` preserving fullscreen), sets `target.focused = Some(id)` without switching `self.active_workspace`, and returns resulting geometry commits.
  2. `components/tycho-compositor/src/input.rs` & `src/lib.rs` (`CompositorAction` & `KeybindConfig` parser):
     - Change `CompositorAction` (`Clone, PartialEq, Eq, Hash`) to include:
       - Existing: `ResizeEdge(Edge, Direction)`, `MoveTile(Direction)`, `EdgeJump(Direction)`, `SwitchWorkspace(u32)`, `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset(ZonePreset)`, `ExitSession`.
       - New WM actions: `FocusNext { reverse: bool }`, `FocusDirection(Direction)`, `CloseFocused`, `MoveToWorkspace(u32)`.
       - New non-blocking external launcher action: `SpawnCommand { program: String, args: Vec<String> }`.
     - Built-in default bindings (active out of the box when no `keybinds.toml` exists):
       - Keep all existing `Meta + W/A/S/D + Arrow` (`ResizeEdge`), `Meta + Arrow` (`MoveTile`), `Meta + Shift + Arrow` (`EdgeJump`), `Meta + 1..9` (`SwitchWorkspace`), `Meta + Space` (`ToggleFloating`), `Meta + F` (`ToggleFullscreen`), `Meta + Shift + Q` (`ExitSession`).
       - Add: `Meta + Tab` -> `FocusNext { reverse: false }`; `Meta + Shift + Tab` (including `KEY_ISO_Left_Tab`) -> `FocusNext { reverse: true }`; `Meta + H/J/K/L` -> `FocusDirection(Left/Down/Up/Right)`; `Meta + Shift + H/J/K/L` -> `MoveTile(Left/Down/Up/Right)`; `Meta + Q` (without Shift) and `Meta + Shift + C` -> `CloseFocused`; `Meta + Shift + 1..9` -> `MoveToWorkspace(1..9)`; `Meta + F1` -> `ApplyZonePreset(Cockpit)`, `Meta + F2` -> `ApplyZonePreset(TripleEqual)`, `Meta + F3` -> `ApplyZonePreset(Dual16x9)`.
       - Add desktop/media bindings: `Meta + Return` -> `tycho-slot-launch terminal`; `Meta + D` (Wait: `Meta+D` is the Right-edge WASD chord prefix! Keep `Meta+W/A/S/D` strictly as WASD resize chord prefixes so `Meta+D+Arrow` never breaks! Bind launcher/spotlight to `Meta + R` -> `tycho-launcher --spotlight` and `Meta + Slash` -> `tycho-launcher`, browser to `Meta + B` -> `tycho-slot-launch browser`, file manager to `Meta + E` -> `tycho-slot-launch --in-terminal file_manager`, lock screen to `Meta + Escape` -> `tycho-lock`, power menu to `Meta + BackSpace` -> `tycho-power-session --menu`, screenshot full to `Print` -> `tycho-capture full`, region screenshot to `Shift + Print` -> `tycho-capture region`, and XF86 hardware keys without `Meta` required: `XF86AudioRaiseVolume` / `XF86AudioLowerVolume` / `XF86AudioMute` / `XF86AudioMicMute` / `XF86MonBrightnessUp` / `XF86MonBrightnessDown` / `XF86AudioPlay` / `XF86AudioNext` / `XF86AudioPrev` / `XF86PowerOff` -> `tycho-power-session --key <key-name>`).
       - Note on `KEY_1..KEY_9` with `Shift`: under XKB, `Shift + 1` produces `modified_sym() == KEY_exclam` (`!`), `Shift + 2` -> `KEY_at`, etc., depending on layout! Match workspace digits using **raw/unmodified keysym** fallback (`handle.raw_syms()` passed via an optional `raw_keysym: Option<Keysym>` or `handle_key_with_raw`) so `Meta + Shift + 1..9` reliably triggers `MoveToWorkspace(1..9)` on US and international XKB layouts!
     - Add `KeybindConfig` (`load_keybinds_from_str`, `load_keybinds_file`, `load_effective_keybinds` layering defaults -> `/etc/tycho/keybinds.toml` -> `${XDG_CONFIG_HOME:-~/.config}/tycho/keybinds.toml` or `$TYCHO_KEYBINDS_CONFIG`) supporting `[bindings]` TOML entries like `"Meta+Return" = "slot:terminal"`, `"Meta+Shift+C" = "close_focused"`, `"Print" = { exec = ["tycho-capture", "full"] }`, `"Meta+X" = "none"` (to unbind a default), with strict validation (`KeybindConfigError`) that rejects overriding reserved `Meta+W/A/S/D` chord prefixes unless `wasd_resize_chords = false` is explicitly set. Re-export `KeybindConfig` and `KeybindConfigError` from `lib.rs`.
  3. `components/tycho-compositor/src/ipc.rs` & `src/state.rs` (close window, focus/move IPC, non-blocking spawn):
     - Extend `IpcCommand` with `CloseWindow { window_id: Option<u64> }`, `FocusDirection { direction: Direction }`, `FocusNext { reverse: bool }`, and `MoveActiveToWorkspace { index: u32 }` (all session-lock gated in `handle_line`, mapping `BridgeError::WindowFullscreen` to error code `"window_fullscreen"`).
     - For `CloseFocused` / `IpcCommand::CloseWindow`: resolve target `TileId` (`window_id.map(TileId).or_else(|| workspaces.focused_window())`); send `toplevel.send_close()` for Wayland `xdg_toplevel` windows (or `x11.close()` under `#[cfg(feature = "xwayland")]`) without forcibly destroying client resources before the client unmaps; return `BridgeError::NoActiveWindow` / `WindowNotFound` over IPC if absent.
     - For `CompositorAction::SpawnCommand { program, args }`: spawn detached child process non-blockingly (`stdin(Stdio::null())`, `stdout(Stdio::null())`, `stderr(Stdio::null())`, propagating `WAYLAND_DISPLAY`, `TYCHO_COMPOSITOR_SOCK`, and `DISPLAY` if XWayland is active, reaping via background wait or `SIGCHLD`-safe helper so zombies do not accumulate, and logging a `tracing::warn!` without crashing if the binary is missing). Also load `load_effective_keybinds()` into `InputRouter` on `TychoCompositorState::new` (logging a warning and keeping defaults if a user file is malformed).

Must still work:
  - All existing `Meta + W/A/S/D + Arrow` edge-resize chords (including `Meta + D + Right` without triggering a launcher!), orphan release suppression (`Meta` released before chord key), `Sticky` `Meta + Shift` snap mode, and all existing `IpcCommand` JSON wire formats.

Drops: none

Tests:
  - `fullscreen_window_blocks_tiled_mutations_and_16x9_zone_preset_succeeds`: on a `1920x1080` (`Standard16x9`) `WorkspaceSet`, map 3 windows, verify `apply_zone_preset(ZonePreset::Cockpit)` and `Dual16x9` succeed without `InvalidRect`; set focused window fullscreen and verify `resize_active` / `move_active` / `edge_jump_active` return `Err(BridgeError::WindowFullscreen(_))` with background tiles unchanged.
  - `keyboard_focus_move_to_workspace_and_close_toplevel_roundtrip`: map two `xdg_toplevel` clients in headless compositor, cycle focus with `Meta+Tab` and `Meta+H`/`Meta+L`, trigger `Meta+Q` (`CloseFocused`) and verify the focused Wayland client receives `xdg_toplevel::Event::Close`, and move the remaining window to workspace 2 via `Meta+Shift+2` (including `KEY_at` shifted sym with raw `KEY_2`).
  - `keybind_config_parses_overrides_unbinds_and_protects_wasd_chords`: parse a `keybinds.toml` overriding `"Meta+Return"`, unbinding `"Meta+B" = "none"`, adding an `exec` command, and rejecting an accidental `"Meta+D"` override when `wasd_resize_chords` is `true`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --all-features) && grep -qE 'pub struct KeybindConfig' components/tycho-compositor/src/input.rs && grep -qE 'CloseWindow' components/tycho-compositor/src/ipc.rs && grep -qE 'fn fullscreen_window_blocks_tiled_mutations_and_16x9_zone_preset_succeeds' components/tycho-compositor/src/layout_bridge.rs && grep -qE 'fn keybind_config_parses_overrides_unbinds_and_protects_wasd_chords' components/tycho-compositor/src/input.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5X: Wire `input-config` Repeat Info, XKB Reload, `libinput` Device Config, and `ReloadInputConfig` IPC (`BUG-0173`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5X: Parse `input.conf` / `TYCHO_*` input settings in `tycho-compositor`, apply `TYCHO_KB_REPEAT_*` and `TYCHO_XKB_*` to the Smithay seat keyboard, configure `libinput` pointer/touchpad devices on `DeviceAdded` & reload, and expose `IpcCommand::ReloadInputConfig` (`BUG-0173`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/lib.rs
  - components/tycho-compositor/src/input.rs
  - components/tycho-compositor/src/ipc.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/drm_backend.rs
READ_ONLY_REFS:
  - components/input-config/config/input.conf:14-38 (canonical KEY=VALUE contract)
  - components/input-config/bin/tycho-input-apply:94-282 (precedence & validation contract)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/input-config/*`, `components/tycho-compositor/Cargo.toml`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'pub struct KeybindConfig' components/tycho-compositor/src/input.rs && grep -qE 'CloseWindow' components/tycho-compositor/src/ipc.rs

[MUTATION_SPEC]
Goal: Replace hardcoded `seat.add_keyboard(Default::default(), 200, 25)` and unconfigured `libinput` devices with live `input.conf` / `TYCHO_*` loading at startup, on `InputEvent::DeviceAdded`, and at runtime via `IpcCommand::ReloadInputConfig`.

Contract & Behavior:
  1. `components/tycho-compositor/src/input.rs` & `src/lib.rs` (`CompositorInputConfig`):
     - Define `PointerAccelProfile` (`Flat`, `Adaptive`) and `CompositorInputConfig`:
       - `xkb_rules: String` (default `"evdev"`), `xkb_model: String` (default `"pc105"`), `xkb_layout: String` (default `"us"`), `xkb_variant: String` (default `""`), `xkb_options: Option<String>` (default `None`).
       - `kb_repeat_delay_ms: i32` (default `300`, must be `> 0`), `kb_repeat_rate: i32` (default `30`, must be `> 0`).
       - `pointer_accel_profile: PointerAccelProfile` (default `Flat`), `pointer_accel_speed: f64` (default `0.0`, finite in `[-1.0, 1.0]`), `pointer_natural_scroll: bool` (default `false`), `touchpad_tap_to_click: bool` (default `true`).
     - Implement `parse_input_conf_str(&mut self, contents: &str) -> Result<(), InputConfigError>` and `resolve_effective_input_config(explicit_path: Option<&Path>) -> Result<CompositorInputConfig, InputConfigError>` matching `tycho-input-apply` precedence:
       1. Built-in defaults matching `components/input-config/config/input.conf` (`300` ms delay, `30` rate, `flat`, `0.0`, natural scroll `false`, tap-to-click `true`).
       2. If `explicit_path` is `Some(p)`, load `p` (returning error if unreadable/invalid).
       3. Else if `$TYCHO_INPUT_CONFIG` is set and non-empty, load that file; otherwise layer `/etc/tycho/input.conf` (if present) then `${XDG_CONFIG_HOME:-~/.config}/tycho/input.conf` (if present), and finally apply any `TYCHO_XKB_*` / `XKB_DEFAULT_*`, `TYCHO_KB_REPEAT_*`, `TYCHO_POINTER_*`, `TYCHO_TOUCHPAD_*` environment overrides when `explicit_path` is `None`.
     - Validate non-empty `xkb_layout`, positive `kb_repeat_delay_ms` / `kb_repeat_rate` (`i32`), `"flat"` | `"adaptive"` accel profile, `pointer_accel_speed` in `[-1.0, 1.0]`, and `"0"` | `"1"` booleans. Re-export `CompositorInputConfig`, `InputConfigError`, and `PointerAccelProfile` from `lib.rs`.
  2. `components/tycho-compositor/src/state.rs` & `src/ipc.rs` (Seat keyboard init & runtime reload IPC):
     - Store `input_config: CompositorInputConfig` and `pending_libinput_reapply: bool` on `TychoCompositorState`.
     - During `TychoCompositorState::new`, resolve `CompositorInputConfig` (falling back to `CompositorInputConfig::default()` with a `tracing::warn!` if an ambient env/file is malformed so compositor startup never bricks), initialize `seat.add_keyboard(xkb_cfg, cfg.kb_repeat_delay_ms, cfg.kb_repeat_rate)` (falling back to `XkbConfig::default()` if custom XKB names fail `xkbcommon` compilation), and set `pending_libinput_reapply = true`.
     - Add `pub fn apply_input_config(&mut self, cfg: CompositorInputConfig) -> Result<(), String>`:
       - Calls `keyboard.set_xkb_config(self, XkbConfig { rules: &cfg.xkb_rules, model: &cfg.xkb_model, layout: &cfg.xkb_layout, variant: &cfg.xkb_variant, options: cfg.xkb_options.clone() })` (returning `Err` without mutating `self.input_config` if `set_xkb_config` fails with `BadKeymap`), then calls `keyboard.change_repeat_info(cfg.kb_repeat_rate, cfg.kb_repeat_delay_ms)` (note Smithay parameter order `(rate, delay)`!), stores `self.input_config = cfg`, and sets `self.pending_libinput_reapply = true`.
     - Extend `IpcCommand` with `ReloadInputConfig { path: Option<String> }` (session-lock gated in `ipc.rs`). Handle it synchronously so invalid config files or bad XKB layouts return `IpcResponse::Error { code: "invalid_input_config", message }` while valid reloads apply immediately to the seat keyboard, mark `pending_libinput_reapply = true`, and return `IpcPayload::Ack`.
  3. `components/tycho-compositor/src/drm_backend.rs` (`libinput` device configuration):
     - Add `apply_libinput_device_config(device: &mut smithay::reexports::input::Device, cfg: &CompositorInputConfig)`:
       - When `device.config_accel_is_available()`: set `AccelProfile::Flat` or `AccelProfile::Adaptive` if supported in `device.config_accel_profiles()`, and call `device.config_accel_set_speed(cfg.pointer_accel_speed.clamp(-1.0, 1.0))`.
       - When `device.config_scroll_has_natural_scroll()`: call `device.config_scroll_set_natural_scroll_enabled(cfg.pointer_natural_scroll)`.
       - When `device.config_tap_finger_count() > 0`: call `device.config_tap_set_enabled(cfg.touchpad_tap_to_click)`.
     - Track active `libinput::Device` handles in `DrmRuntime` (inserting on `InputEvent::DeviceAdded { mut device }` and configuring `device` immediately; removing on `InputEvent::DeviceRemoved { device }`), and whenever `runtime.bootstrap.state.take_pending_libinput_reapply()` is `true` in the DRM dispatch loop, re-apply `apply_libinput_device_config` across all tracked `libinput::Device` handles.

Must still work:
  - `zwp_virtual_keyboard_v1` custom keymap fd uploads, `ModifiersChanged` (`Caps Lock` / `Num Lock`) IPC events, and all existing `IpcCommand` variants.

Drops: none

Tests:
  - `input_conf_parser_honors_precedence_and_rejects_out_of_range_values`: verify `input.conf` parsing of `TYCHO_KB_REPEAT_DELAY_MS="220"`, `TYCHO_KB_REPEAT_RATE="45"`, `TYCHO_POINTER_ACCEL_PROFILE="adaptive"`, `TYCHO_POINTER_ACCEL_SPEED="-0.35"`, `TYCHO_POINTER_NATURAL_SCROLL="1"`, `TYCHO_TOUCHPAD_TAP_TO_CLICK="0"`, quoted/unquoted values, and rejection of speed `1.5`, delay `0`, or unknown accel profile.
  - `reload_input_config_ipc_updates_wl_keyboard_repeat_info_live`: connect a Wayland client binding `wl_keyboard` v4+ to `init_headless_compositor`, send `IpcCommand::ReloadInputConfig { path: Some(...) }` with `delay = 240, rate = 40`, dispatch Wayland events -> client receives `wl_keyboard::Event::RepeatInfo { rate: 40, delay: 240 }`; sending a malformed `input.conf` returns `IpcResponse::Error` with `code == "invalid_input_config"` and preserves `(40, 240)`.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --all-features) && grep -qE 'pub struct CompositorInputConfig' components/tycho-compositor/src/input.rs && grep -qE 'ReloadInputConfig' components/tycho-compositor/src/ipc.rs && grep -qE 'DeviceAdded' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn reload_input_config_ipc_updates_wl_keyboard_repeat_info_live' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5Y: Implement Real DRM Async Pageflip Tearing Path for `wp-tearing-control-v1` (`BUG-0174`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 5Y: Implement physical DRM async pageflips (`AtomicCommitFlags::PAGE_FLIP_ASYNC` / `PageFlipFlags::ASYNC`) with `FramePacer` VBlank bypass and automatic sync-flip fallback when `should_tear_next_frame` is active (`BUG-0174`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/output_config.rs
  - components/tycho-compositor/src/drm_backend.rs
  - components/tycho-compositor/README.md
READ_ONLY_REFS:
  - components/tycho-compositor/src/tearing.rs:1-140 (evaluate_tearing_active, TearingHint)
  - components/tycho-compositor/src/state.rs:478-525 (should_tear_next_frame)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-compositor/Cargo.toml`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'DeviceAdded' components/tycho-compositor/src/drm_backend.rs && grep -qE 'ReloadInputConfig' components/tycho-compositor/src/ipc.rs

[MUTATION_SPEC]
Goal: Issue real kernel DRM async pageflips (`DRM_MODE_PAGE_FLIP_ASYNC`) instead of VBlank-throttled synchronous flips whenever `wp-tearing-control-v1` tearing is active on a capable DRM driver, while falling back cleanly to synchronous flips whenever modesets/format constraints reject async commits.

Contract & Behavior:
  1. `components/tycho-compositor/src/output_config.rs` & `src/drm_backend.rs` (`FramePacer` / `DrmScanoutTracker` tearing pacing):
     - Because the Linux DRM kernel rejects a second pageflip (`EBUSY`) while a prior flip event is still in flight on the CRTC, `pending_vblank` (flip completion tracking) must still guard concurrent kernel ioctls until the async `DrmEvent::VBlank` (`PAGE_FLIP_EVENT`) arrives — **however**, verify and ensure `FramePacer` / `DrmScanoutTracker` imposes zero artificial VBlank timer delay when `tearing_active` is `true`, and sends `Duration::ZERO` as the Wayland `send_frame` refresh interval hint on async-flipped frames so fullscreen `TearingHint::Async` clients submit their next frame immediately without VSync throttling.
     - Add pure, unit-testable flip-mode selection logic in `drm_backend.rs` (`FlipMode::Sync` vs. `FlipMode::Async`):
       `select_drm_flip_mode(tearing_active: bool, commit_pending: bool, async_flip_rejected_for_config: bool) -> FlipMode`:
       - Returns `FlipMode::Async` only when `tearing_active && !commit_pending && !async_flip_rejected_for_config` (modeset commits via `ALLOW_MODESET` must never carry `PAGE_FLIP_ASYNC`).
  2. `components/tycho-compositor/src/drm_backend.rs` (Direct KMS async pageflip submission + sync fallback):
     - Because Smithay 0.7's `GbmBufferedSurface::queue_buffer()` hardcodes synchronous `DrmSurface::page_flip` without `PAGE_FLIP_ASYNC`, add an async-capable DRM scanout submission path in `drm_backend.rs` using `smithay::reexports::drm::control::{Device as ControlDevice, PageFlipFlags, AtomicCommitFlags, atomic::AtomicModeReq, property}` + `smithay::backend::drm::gbm::framebuffer_from_dmabuf` (or direct `Swapchain<GbmAllocator<DrmDeviceFd>>` + `DrmSurface` wrapper):
       - Cache the `GbmFramebuffer` per swapchain buffer / `Dmabuf` (so DRM `add_planar_framebuffer` is not re-created and destroyed on every frame).
       - When `FlipMode::Sync` is selected (or `commit_pending()` is true): submit via standard synchronous commit/pageflip.
       - When `FlipMode::Async` is selected:
         - On legacy KMS (`drm_surface.is_legacy()`): call `ControlDevice::page_flip(drm_surface, crtc, fb_handle, PageFlipFlags::EVENT | PageFlipFlags::ASYNC, None)`.
         - On atomic KMS (`!drm_surface.is_legacy()`): build an `AtomicModeReq` updating the primary plane's `FB_ID` property to `fb_handle` (clearing `IN_FENCE_FD` / `FB_DAMAGE_CLIPS` if needed so kernel async atomic validation succeeds — Linux atomic KMS rejects `PAGE_FLIP_ASYNC` if any property other than primary `FB_ID` changes!) and submit `ControlDevice::atomic_commit(drm_surface, AtomicCommitFlags::PAGE_FLIP_EVENT | AtomicCommitFlags::PAGE_FLIP_ASYNC | AtomicCommitFlags::NONBLOCK, req)`.
         - Ensure swapchain buffer retention keeps the currently scanned-out framebuffer and pending async framebuffer alive until `DrmEvent::VBlank` retires the previous scanout buffer (preventing premature `rmfb` mid-scanout, and staying properly synchronized if the next frame switches back to `FlipMode::Sync` or VT-switches).
         - **Graceful driver fallback:** Many Linux GPU drivers advertise `DRM_CAP_ATOMIC_ASYNC_PAGE_FLIP` globally while rejecting `PAGE_FLIP_ASYNC` (`EINVAL`) for certain modifiers, planes, or VRR combinations. If an async flip returns `Err`, log a single `tracing::warn!`, latch `async_flip_rejected_for_config = true` on `ActiveScanout` (reset on modeset/reconfigure/format change), update `update_output_hardware_caps(..., false)` so `OutputInfo.tearing_supported` / `tearing_active` honestly reflect hardware reality, and **immediately retry the exact same rendered buffer via synchronous pageflip** so zero frames are dropped!
  3. `components/tycho-compositor/README.md`:
     - Update `## Gaming Display Notes (Phase 3E)` line 20 to document the active `DRM_MODE_PAGE_FLIP_ASYNC` atomic/legacy implementation, primary-plane `FB_ID`-only atomic rule, and automatic `EINVAL` synchronous fallback (removing the obsolete statement that physical scanout remains synchronous-only).

Must still work:
  - Normal synchronous VSync page-flips, VRR (`use_vrr`), VT-switch `PauseSession`/`ActivateSession` recovery, hotplug reconfiguration, `ext-session-lock-v1` synchronous lock blackout, and `--no-default-features` / `--features winit-backend` / `--features drm-kms` / `--all-features` compilation.

Drops: none

Tests:
  - `select_drm_flip_mode_requires_tearing_no_modeset_and_unlatched_driver`: verify `FlipMode::Async` is chosen iff `tearing_active && !commit_pending && !async_flip_rejected_for_config`, and reverts to `FlipMode::Sync` when a modeset is pending or after driver `EINVAL` latch until scanout reconfigure resets the latch.
  - `async_flip_buffer_lifecycle_retains_in_flight_fb_until_vblank_and_falls_back_on_einval`: unit-test the swapchain/async-flip state machine across `Async -> VBlank -> Sync` and `Async (EINVAL) -> immediate Sync retry -> VBlank` transitions, asserting zero buffer leaks, zero double-takes, and `tearing_supported == false` after fallback latch.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --all-features) && grep -qE 'PAGE_FLIP_ASYNC' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn select_drm_flip_mode_requires_tearing_no_modeset_and_unlatched_driver' components/tycho-compositor/src/drm_backend.rs && grep -qE 'fn async_flip_buffer_lifecycle_retains_in_flight_fb_until_vblank_and_falls_back_on_einval' components/tycho-compositor/src/drm_backend.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 5Z: Close Compositor Protocol/State Gaps and Replace 62.5 Hz IPC Polling with `calloop` FD Source (`BUG-0175`, `TASK-0167`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 5Z: Fix stale `floating_drag`, wire live `EdgeBond` floating seam resize/bond/unbond, implement `XdgShellHandler::grab`, send headless frame callbacks, validate `dmabuf_imported` via active renderer, guard the XWayland sandbox test (`BUG-0175`), and replace 62.5 Hz `IpcServer` idle polling with an event-driven `calloop` FD source + hoisted z-order recomputation (`TASK-0167`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - components/tycho-compositor/src/ipc.rs
  - components/tycho-compositor/src/layout_bridge.rs
  - components/tycho-compositor/src/state.rs
  - components/tycho-compositor/src/shell.rs
  - components/tycho-compositor/src/capture.rs
  - components/tycho-compositor/src/xwayland_bridge.rs
  - components/tycho-compositor/src/drm_backend.rs
  - components/tycho-compositor/src/main.rs
READ_ONLY_REFS:
  - components/tycho-tiler/src/sticky.rs:197-240 (bond_touching, unbond)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `components/tycho-compositor/Cargo.toml`, `components/tycho-tiler/*`, `.tracker/*`, `STEPPED_IMPLEMENTATION_PLAN.md`, `docs/DE_ARCHITECTURE.md`, `.orrery/*`, or `.phased/*`.

[PRE_GATE]
grep -qE 'PAGE_FLIP_ASYNC' components/tycho-compositor/src/drm_backend.rs && grep -qE 'pub fn unbond' components/tycho-tiler/src/sticky.rs

[MUTATION_SPEC]
Goal: Close all 6 compositor protocol/state gaps in `BUG-0175` and eliminate 62.5 Hz (`16 ms`) idle CPU wakeups and `O(n^2 log n)` z-order loops (`TASK-0167`) across `headless`, `winit`, and `drm-kms`.

Contract & Behavior:
  1. `components/tycho-compositor/src/layout_bridge.rs`, `src/state.rs`, `src/shell.rs`, `src/capture.rs`, `src/xwayland_bridge.rs`, and `src/main.rs` (`BUG-0175`):
     - **Stale `floating_drag` cleanup:** Clear `self.floating_drag = None` whenever `drag.tile_id` is no longer `WindowMode::Floating(_)` on `self.workspaces.active_workspace()` — specifically after `ToggleFloating`, `ToggleFullscreen`, `ApplyZonePreset`, `MoveToWorkspace`, and `poll_ipc` mode/workspace transitions — so clicks are never suppressed after changing a dragged window's mode.
     - **Live `EdgeBond` floating seam resize & auto-bond:**
       - Expose `unbond_floating(&mut self, id: TileId) -> bool` (delegating to `tycho_tiler::unbond`) and any needed active-workspace floating-window inspection/auto-bond helper on `WorkspaceSet` in `layout_bridge.rs`.
       - When a Sticky floating drag completes (`SnapMode::MagneticAll` active when `BTN_LEFT` is released or after `drag_floating_window` snaps in `MagneticAll` mode), automatically bond the snapped floating window with any touching floating neighbor(s) on the active workspace (`bond_floating` allocating a monotonic `GroupId`), and when dragged in `SnapMode::Free` away from bonded seams (no longer sharing a collinear seam), break stale bonds via `tycho_tiler::unbond`.
       - When the active focused window is `WindowMode::Floating(_)` and `CompositorAction::ResizeEdge(edge, direction)` (or `IpcCommand::ResizeActive { edge, direction }`) is invoked, dispatch `resize_floating_window_seam` using a deterministic `64 px` step (`+64` when growing / moving `Right`/`Down` as appropriate for top-left Y-down `PixelRect` coordinates: `Edge::Left` + `Direction::Left` => `delta_px = -64`, `Edge::Left` + `Direction::Right` => `+64`, `Edge::Right` + `Direction::Right` => `+64`, `Edge::Right` + `Direction::Left` => `-64`, `Edge::Top` + `Direction::Up` => `-64`, `Edge::Top` + `Direction::Down` => `+64`, `Edge::Bottom` + `Direction::Down` => `+64`, `Edge::Bottom` + `Direction::Up` => `-64`, `min_size = (128, 96)`) so `Meta + WASD + Arrow` resizes floating windows and their coupled `EdgeBond` seam neighbors live!
     - **`XdgShellHandler::grab`:** Implement `XdgShellHandler::grab(&mut self, surface: PopupSurface, seat: WlSeat, serial: Serial)` in `shell.rs`: verify `Seat::from_resource(&seat) == Some(self.seat.clone())`, resolve `find_popup_root_surface(&PopupKind::Xdg(surface.clone()))`, call `self.popups.grab_popup::<Self>(root, PopupKind::Xdg(surface), &self.seat, serial)`, and install `PopupKeyboardGrab::new(&grab)` / `PopupPointerGrab::new(&grab)` on the seat keyboard and pointer handles when grab succeeds (ignoring `InvalidGrab` / dead resources safely per Smithay popup manager semantics).
     - **Headless frame callbacks:** In `main.rs` (`run_headless`), when `!bootstrap.state.is_session_locked()`, send `window.send_frame` to `bootstrap.state.space.elements()`, `layer.send_frame` to `layer_map_for_output(&bootstrap.state.output).layers()` (followed by `layer_map.cleanup()`), and `send_frames_surface_tree` to any active client cursor surface — matching `run_winit` so headless Wayland clients waiting on `wl_surface.frame` never hang after frame 1.
     - **`DmabufHandler::dmabuf_imported` renderer validation:** Allow `winit` and `drm-kms` backends to attach a DMA-BUF validator closure or shared renderer import hook on `TychoCompositorState` so when a GPU renderer is active, `dmabuf_imported` verifies `renderer.import_dmabuf(&dmabuf, None).is_ok()` before calling `notifier.successful::<Self>()` (calling `notifier.failed()` on corrupted/unimportable FDs/strides while preserving format+size validation in headless tests without a GPU renderer).
     - **XWayland sandbox test guard:** In `xwayland_bridge.rs` live `XWayland::spawn` test(s), pre-check whether `Xwayland` binary exists on `PATH` **and** `/tmp/.X11-unix` is writable/bindable in the current sandbox (or handle `PermissionDenied` / `ReadOnlyFilesystem` from `spawn_xwayland` when `/tmp/.X11-unix` cannot be created/bound) by skipping cleanly with an explicit message instead of panicking in restricted container sandboxes, while running the full X11 lifecycle assertions whenever `/tmp/.X11-unix` is accessible.
  2. `components/tycho-compositor/src/ipc.rs`, `src/state.rs`, `src/drm_backend.rs`, and `src/main.rs` (`TASK-0167` event-driven IPC & hoisted z-order):
     - Expose the listener raw/borrowed file descriptor on `IpcServer` (`impl AsFd for IpcServer` or `pub fn listener_fd(&self) -> BorrowedFd<'_>`) plus a `has_active_clients(&self) -> bool` helper (true only while a connected non-subscriber client stream is mid-request or has buffered outbound bytes).
     - Register an event-driven `calloop` `Generic` FD source for the `IpcServer` listener (and register accepted client stream FDs or wake on listener/client readiness) in `init_headless_compositor` and `run_winit` so idle `run_headless`, `run_winit`, and `run_drm_compositor` sleep indefinitely (`dispatch(None, ...)` when idle and no client stream has pending partial buffers / pending VBlank backoff) instead of waking every `16 ms` (62.5 Hz)! Keep `state.poll_ipc()` working directly for unit tests that drive `TychoCompositorState::new` without `EventLoop`, and short-circuit `poll_ipc()` before allocating `before_windows` when `ipc.has_pending_activity()` is false and `tearing_active` has not changed.
     - Split `apply_window_rect` internal geometry configuration from `reapply_active_workspace_z_order()` (`apply_window_rect_no_z_order` + single `reapply_active_workspace_z_order()` after batch loops in `sync_usable_area`, `arrange_layers_and_resnap`, `resize_output`, `apply_action`, `resize_floating_window_seam`, `map_toplevel_with_fullscreen`, and `poll_ipc`), keeping public `apply_window_rect` single-call behavior intact while eliminating `O(n^2 log n)` repeated z-order sorts across batch updates.

Must still work:
  - All `TYCHO_COMPOSITOR_SOCK` request/response, `SubscribeEvents` streaming, `MAX_IPC_LINE_BYTES` framing, non-blocking write-buffer backpressure, `Deterministic Tiled -> Floating -> Fullscreen` z-order, and `--all-features` test suite.

Drops: none

Tests:
  - `toggle_floating_clears_stale_floating_drag_and_wasd_resizes_bonded_floating_seam`: start a `Meta + BTN_LEFT` drag on a floating window, toggle it to tiled via `ToggleFloating` before button release -> `floating_drag` is `None` and subsequent clicks reach the client; then float two side-by-side windows, snap/bond their touching seam in `SnapMode::MagneticAll`, and dispatch `CompositorAction::ResizeEdge(Edge::Right, Direction::Right)` on the left window -> both bonded floating windows resize atomically by `64 px` with zero gap/overlap.
  - `xdg_popup_grab_and_event_driven_ipc_wakeup_without_polling`: verify `xdg_popup.grab` succeeds without protocol error and dismisses cleanly on outside click, and verify a `HeadlessBootstrap` `event_loop.dispatch(Some(Duration::from_secs(2)), &mut bootstrap.state)` wakes immediately (`< 250 ms`) and fulfills a concurrent client `IpcCommand::Ping` via the registered `calloop` IPC FD source without an external `poll_ipc()` timer loop.

[POST_GATE]
rktb --path . audit --strict && (cd components/tycho-compositor && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --all-features) && grep -qE 'grab_popup' components/tycho-compositor/src/shell.rs && grep -qE 'fn toggle_floating_clears_stale_floating_drag_and_wasd_resizes_bonded_floating_seam' components/tycho-compositor/src/state.rs && grep -qE 'fn xdg_popup_grab_and_event_driven_ipc_wakeup_without_polling' components/tycho-compositor/src/state.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```
