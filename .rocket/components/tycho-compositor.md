# Tycho Compositor (`tycho-compositor`)

## Scope
Custom Rust Wayland compositor built on `smithay` (`components/tycho-compositor`, D1, D3, D5, D9) providing DRM/KMS (with per-output Adaptive Sync / VRR and `wp-tearing-control-v1`) and nested `winit`/headless backends, unified `libinput`/`libseat` and virtual input routing, `xdg-shell`, `wlr-layer-shell`, `ext-session-lock-v1`, `ext-idle-notify-v1`, `data-control`, `zwlr_screencopy_manager_v1`/`ext-image-copy-capture-v1` + `linux-dmabuf-v1`, optional `XWayland`, and Unix-socket IPC. Links pure-Rust `tycho-tiler` directly in-process for instant-snap layouts with zero animations and zero in-compositor media codecs or shell chrome.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-tiler` (`layout-engine`, direct in-process Rust library crate)
- **Consumed by:** `session-entry` (`wayland-compositor`), `tycho-control` (`compositor-ipc`), `input-config` (`input-ipc`), `bar` (`layer-shell-ipc`), `launcher` (`layer-shell`), `notifications` (`layer-shell`), `osd` (`layer-shell-ipc`), `power-session` (`session-ipc`), `lock-idle` (`session-lock-idle`), `clipboard` (`data-control`), `display-wallpaper` (`layer-shell`), `desktop-compat` (`xwayland-bridge`), `screenshot-capture` (`screencopy`), `portals-polkit` (`screencast-capture`), `sharing` (`wayvnc-capture`)
