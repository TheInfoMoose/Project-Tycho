# `tycho-compositor`

Custom Rust Wayland compositor built on `smithay` (Anvil-derived) for Project-Tycho.

- **Target Phase:** Phase 1–2, 3E, 5D (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone Rust package inside `components/tycho-compositor/` with its own `Cargo.toml` and `Cargo.lock` (zero root Cargo workspace). Links pure-Rust `tycho-tiler` (`path = "../tycho-tiler"`) directly as an in-process layout library crate while all other desktop components remain process-isolated over Wayland, D-Bus, or versioned IPC.

## Responsibilities

- **Display & Output Management:** DRM/KMS multi-output modesetting and per-connector hotplug, DRM/KMS Adaptive Sync (VRR via `vrr_supported`/`use_vrr`), declarative multi-output profile loading (`--outputs-config <PATH>`, `$TYCHO_OUTPUT_PROFILES_FILE`, `~/.config/tycho/outputs.toml`, `/etc/tycho/outputs.toml`), live output configuration via `zwlr_output_manager_v1` (v4), per-output DPMS power control via `zwlr_output_power_management_v1`, scaling/DPI, frame pacing, and a nested `winit`/headless backend for development and automated testing.
- **Unified Input & Seat Routing:** `libinput` + `libseat` handling, keyboard/pointer/touch focus, Wayland IME (`zwp_text_input_v3` + `zwp_input_method_v2`), and virtual input injection (`zwp_virtual_keyboard_v1`, `zwlr_virtual_pointer_manager_v1`, virtual touch) routed through the same input pipeline as physical hardware.
- **Wayland Protocols & Surface State:** Core surfaces (`wl_compositor`, `wl_shm`, `wl_subcompositor`, `wl_seat`, `wl_output`, `wl_data_device_manager`), `xdg-shell` (`xdg_wm_base`, `zxdg-decoration-manager-v1`, `zxdg-output-manager-v1`), `zwlr_layer_shell_v1`, `zwlr_output_manager_v1` (v4), `zwlr_output_power_management_v1` (v1), `zwp_text_input_v3` + `zwp_input_method_v2`, `wp_viewporter`, `zwp_linux_dmabuf_v1`, `wp_fractional_scale_v1`, `wp_tearing_control_v1` (fullscreen and session-lock-gated tearing eligibility), `ext-session-lock-v1`, `ext-idle-notify-v1`, `zwlr_data_control_manager_v1` / `ext-data-control-v1`, and optional rootless `XWayland`.
- **Layout Integration (`tycho-tiler`):** Consumes `tycho-tiler` for Slippery Tiles and Sticky Tiles (`EdgeBond`) geometry and commits resulting rectangles immediately (instant snaps).
- **IPC & Capture Hooks:** Versioned Unix-socket IPC (`TYCHO_COMPOSITOR_SOCK`) for workspace/window/output/modifier state and commands — including live session-lock-gated VRR and tearing policy toggles (`SetOutputVrr`, `SetOutputTearing`) and `OutputInfo` VRR/tearing telemetry — plus `zwlr_screencopy_manager_v1` / `ext-image-copy-capture-v1` + DMA-BUF export hooks.

## Gaming Display Notes (Phase 3E)

- **Declarative Output Profiles (`--outputs-config <PATH>`):** Loads `[[outputs]]` profiles (`OutputProfileConfig`) including `vrr` (`"off"` | `"on"` | `"fullscreen-only"`) and `allow_tearing` (`bool`) from `outputs.toml` (e.g. `/etc/tycho/outputs.toml`), validating connector names, resolutions, refresh rates, and HiDPI scales at startup.
- **Live IPC Control:** `SetOutputVrr { output, mode }` and `SetOutputTearing { output, allow_tearing }` update active output policies at runtime over `TYCHO_COMPOSITOR_SOCK` and are rejected while the session is locked (`ext-session-lock-v1`).
- **DRM/KMS Async Page-Flip Tearing (`DRM_MODE_PAGE_FLIP_ASYNC`):** `tycho-compositor` advertises `wp_tearing_control_v1`, evaluates fullscreen/lock/policy tearing eligibility (`evaluate_tearing_active`, `should_tear_next_frame`), and probes DRM driver async-flip capability (`ASyncPageFlip` / `AtomicASyncPageFlip`). When tearing is active without a pending modeset, the DRM/KMS scanout path submits physical async page-flips directly via `PageFlipFlags::EVENT | PageFlipFlags::ASYNC` on legacy KMS or an atomic `AtomicCommitFlags::PAGE_FLIP_EVENT | AtomicCommitFlags::PAGE_FLIP_ASYNC | AtomicCommitFlags::NONBLOCK` commit updating only the primary plane's `FB_ID` property (satisfying Linux atomic KMS async validation), sending `Duration::ZERO` as the Wayland `send_frame` interval hint while retaining in-flight scanout framebuffers until `DrmEvent::VBlank`. If a driver rejects an async flip (e.g. `EINVAL` for the active modifier/VRR combination), `tycho-compositor` logs a warning, latches synchronous fallback for the current scanout configuration, updates `OutputInfo.tearing_supported` / `tearing_active` to `false`, and immediately retries the same rendered buffer via synchronous page-flip with zero dropped frames.

## Phase 5D Multi-Output, DPMS, IME & Output-Management Contracts

- **Declarative `outputs.toml` Auto-Load Precedence:** When `--outputs-config <PATH>` is supplied, `tycho-compositor` loads and validates that file strictly. When omitted, it probes in order:
  1. `$TYCHO_OUTPUT_PROFILES_FILE`
  2. `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/outputs.toml` (`~/.config/tycho/outputs.toml`)
  3. `/etc/tycho/outputs.toml`
  The first existing file is parsed and validated via `arrange_outputs`; if none exists, connected outputs fall back to their preferred hardware modes arranged left-to-right.
- **Multi-Output DRM/KMS Arrangement & Per-Connector Hotplug:** Connected DRM connectors are assigned independent CRTCs and arranged into non-overlapping logical rectangles (`arrange_outputs`), preserving explicit `position` overrides while auto-placing unlisted connectors left-to-right at their preferred hardware mode. On udev hotplug, unchanged connector/CRTC/mode scanouts keep their swapchains and in-flight page-flips intact, newly connected outputs gain `wl_output` globals and scanout surfaces, and disconnected outputs unmap cleanly and tear down their CRTC surfaces, lock surfaces, and power controllers.
- **Per-Output DPMS (`zwlr_output_power_management_v1` v1):** Exposes exclusive per-output power control (`On` / `Off`) over `zwlr_output_power_manager_v1`. Powering an output `Off` pauses scanout rendering and drives its DRM CRTC/DPMS state inactive; powering `On` restores scanout and schedules a redraw. Competing controllers on the same output or removed outputs receive `failed`.
- **Wayland IME (`zwp_text_input_v3` + `zwp_input_method_v2`):** Bridges focused client text-input surfaces (`zwp_text_input_v3`) with an active input-method engine (`zwp_input_method_v2`) including keyboard grabs, preedit/commit/delete-surrounding-text forwarding, and input-popup surface positioning, while suppressing IME forwarding when the session is locked (`ext-session-lock-v1`).
- **Live Output Management (`zwlr_output_manager_v1` v4):** Advertises all connected heads (including client-disabled `enabled == 0` heads), available modes, physical dimensions, make/model/serial, transform, scale, position, and VRR (`adaptive_sync`) state with a monotonic configuration `serial`. Supports atomic `test` and `apply` of mode, custom-mode, position, transform, scale, enable/disable, and adaptive-sync changes, enforces `wlr-output-management-unstable-v1` protocol errors (`AlreadyUsed`, `AlreadyConfiguredHead`, `UnconfiguredHead`, `AlreadySet`, `InvalidMode`, `InvalidCustomMode`, `InvalidTransform`, `InvalidScale`, `InvalidAdaptiveSyncState`), rejects stale serials with `Cancelled`, rejects overlapping layouts, zero-enabled-head configurations, unsupported VRR enablement, or session-locked mutations with `Failed`, and queues live DRM/KMS scanout reconfiguration when physical mode, transform, enabled set, or VRR changes.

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
