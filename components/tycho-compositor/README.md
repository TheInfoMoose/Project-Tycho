# `tycho-compositor`

Custom Rust Wayland compositor built on `smithay` (Anvil-derived) for Project-Tycho.

- **Target Phase:** Phase 1–2, 3E (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone Rust package inside `components/tycho-compositor/` with its own `Cargo.toml` and `Cargo.lock` (zero root Cargo workspace). Links pure-Rust `tycho-tiler` (`path = "../tycho-tiler"`) directly as an in-process layout library crate while all other desktop components remain process-isolated over Wayland, D-Bus, or versioned IPC.

## Responsibilities

- **Display & Output Management:** DRM/KMS modesetting, DRM/KMS Adaptive Sync (VRR via `vrr_supported`/`use_vrr`), declarative multi-output profile loading (`--outputs-config <PATH>`), scaling/DPI, frame pacing, and a nested `winit`/headless backend for development and automated testing.
- **Unified Input & Seat Routing:** `libinput` + `libseat` handling, keyboard/pointer focus, and virtual input injection (`zwp_virtual_keyboard_v1`, `zwlr_virtual_pointer_manager_v1`, virtual touch) routed through the same input pipeline as physical hardware.
- **Wayland Protocols & Surface State:** Core surfaces (`wl_compositor`, `wl_shm`, `wl_subcompositor`, `wl_seat`, `wl_output`, `wl_data_device_manager`), `xdg-shell` (`xdg_wm_base`, `zxdg-decoration-manager-v1`, `zxdg-output-manager-v1`), `zwlr_layer_shell_v1`, `wp_viewporter`, `zwp_linux_dmabuf_v1`, `wp_fractional_scale_v1`, `wp_tearing_control_v1` (fullscreen and session-lock-gated tearing eligibility), `ext-session-lock-v1`, `ext-idle-notify-v1`, `zwlr_data_control_manager_v1` / `ext-data-control-v1`, and optional rootless `XWayland`.
- **Layout Integration (`tycho-tiler`):** Consumes `tycho-tiler` for Slippery Tiles and Sticky Tiles (`EdgeBond`) geometry and commits resulting rectangles immediately (instant snaps).
- **IPC & Capture Hooks:** Versioned Unix-socket IPC (`TYCHO_COMPOSITOR_SOCK`) for workspace/window/output/modifier state and commands — including live session-lock-gated VRR and tearing policy toggles (`SetOutputVrr`, `SetOutputTearing`) and `OutputInfo` VRR/tearing telemetry — plus `zwlr_screencopy_manager_v1` / `ext-image-copy-capture-v1` + DMA-BUF export hooks.

## Gaming Display Notes (Phase 3E)

- **Declarative Output Profiles (`--outputs-config <PATH>`):** Loads `[[outputs]]` profiles (`OutputProfileConfig`) including `vrr` (`"off"` | `"on"` | `"fullscreen-only"`) and `allow_tearing` (`bool`) from `outputs.toml` (e.g. `/etc/tycho/outputs.toml`), validating connector names, resolutions, refresh rates, and HiDPI scales at startup.
- **Live IPC Control:** `SetOutputVrr { output, mode }` and `SetOutputTearing { output, allow_tearing }` update active output policies at runtime over `TYCHO_COMPOSITOR_SOCK` and are rejected while the session is locked (`ext-session-lock-v1`).
- **DRM/KMS Async Page-Flip Tearing (`DRM_MODE_PAGE_FLIP_ASYNC`):** `tycho-compositor` advertises `wp_tearing_control_v1`, evaluates fullscreen/lock/policy tearing eligibility (`evaluate_tearing_active`, `should_tear_next_frame`), and probes DRM driver async-flip capability (`ASyncPageFlip` / `AtomicASyncPageFlip`). When tearing is active without a pending modeset, the DRM/KMS scanout path submits physical async page-flips directly via `PageFlipFlags::EVENT | PageFlipFlags::ASYNC` on legacy KMS or an atomic `AtomicCommitFlags::PAGE_FLIP_EVENT | AtomicCommitFlags::PAGE_FLIP_ASYNC | AtomicCommitFlags::NONBLOCK` commit updating only the primary plane's `FB_ID` property (satisfying Linux atomic KMS async validation), sending `Duration::ZERO` as the Wayland `send_frame` interval hint while retaining in-flight scanout framebuffers until `DrmEvent::VBlank`. If a driver rejects an async flip (e.g. `EINVAL` for the active modifier/VRR combination), `tycho-compositor` logs a warning, latches synchronous fallback for the current scanout configuration, updates `OutputInfo.tearing_supported` / `tearing_active` to `false`, and immediately retries the same rendered buffer via synchronous page-flip with zero dropped frames.

## Out of Scope

- **Zero Animations & Eye Candy:** No spring curves, slide transitions, blur shaders, or decorative shadows inside `tycho-compositor`.
- **Zero Media Codecs or Remote Transport:** No GStreamer pipelines, AV1/H.264/HEVC codecs, WebRTC/RDP/VNC servers, SSH tunnels, or keyring management inside the compositor binary.
- **No Shell Chrome or Greeter:** Status bar, launcher, notifications, OSD, wallpaper, screen locker UI, and pre-login greeter run strictly as separate processes.

## Protocol & IPC Interfaces

- Wayland server socket (`WAYLAND_DISPLAY`)
- Versioned Unix-socket JSON/msgpack IPC (`TYCHO_COMPOSITOR_SOCK`)
- DMA-BUF / SHM capture export for `screenshot-capture`, XDG screencast portal, and external remote-session tools

## Dependencies

- **System:** `libwayland`, `libxkbcommon`, `libinput`, `libudev`, `libseat` (`seatd` or `systemd-logind`), `libgbm`, `libEGL`, `libpixman`, `libdisplay-info`, optional `xwayland`
- **Rust Crates:** `smithay`, `wayland-rs` (`wayland-server`, `wayland-protocols`), `input`, `drm`, `gbm`, `libseat`, `calloop`
