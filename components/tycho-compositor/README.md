# `tycho-compositor`

Custom Rust Wayland compositor built on `smithay` (Anvil-derived) for Project-Tycho.

- **Target Phase:** Phase 1–2 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone Rust package inside `components/tycho-compositor/` with its own `Cargo.toml` and `Cargo.lock` (zero root Cargo workspace). Links pure-Rust `tycho-tiler` (`path = "../tycho-tiler"`) directly as an in-process layout library crate while all other desktop components remain process-isolated over Wayland, D-Bus, or versioned IPC.

## Responsibilities

- **Display & Output Management:** DRM/KMS modesetting, multi-output configuration, scaling/DPI, frame pacing, and a nested `winit`/headless backend for development and automated testing.
- **Unified Input & Seat Routing:** `libinput` + `libseat` handling, keyboard/pointer focus, and virtual input injection (`zwp_virtual_keyboard_v1`, `zwlr_virtual_pointer_manager_v1`, virtual touch) routed through the same input pipeline as physical hardware.
- **Wayland Protocols & Surface State:** Core surfaces (`wl_compositor`, `wl_shm`, `wl_subcompositor`, `wl_seat`, `wl_output`, `wl_data_device_manager`), `xdg-shell` (`xdg_wm_base`, `zxdg-decoration-manager-v1`, `zxdg-output-manager-v1`), `zwlr_layer_shell_v1`, `wp_viewporter`, `zwp_linux_dmabuf_v1`, `wp_fractional_scale_v1`, `ext-session-lock-v1`, `ext-idle-notify-v1`, `zwlr_data_control_manager_v1` / `ext-data-control-v1`, and optional rootless `XWayland`.
- **Layout Integration (`tycho-tiler`):** Consumes `tycho-tiler` for Slippery Tiles and Sticky Tiles (`EdgeBond`) geometry and commits resulting rectangles immediately (instant snaps).
- **IPC & Capture Hooks:** Versioned Unix-socket IPC (`TYCHO_COMPOSITOR_SOCK`) for workspace/window/output/modifier state and commands, plus `zwlr_screencopy_manager_v1` / `ext-image-copy-capture-v1` + DMA-BUF export hooks.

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
