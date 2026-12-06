# `osd`

Transient On-Screen Display (OSD) overlay pop-ups for volume, brightness, and Caps Lock in Project-Tycho.

- **Target Phase:** Phase 4 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/osd/` with its own `Cargo.toml` and `Cargo.lock` when built as a Rust crate (zero root Cargo workspace, zero cross-component path dependencies).

## Responsibilities

- Render lightweight, transient `wlr-layer-shell` overlay pop-ups for volume/mute changes, display brightness adjustments, and Caps Lock/modifier state changes.
- Follow the GTK 4 first shell chrome track (with optional Phase 5 pure-Rust UI evaluation) and instant-display / zero-animation policy.
- Subscribe to `audio-media` (PipeWire/WirePlumber), backlight/hardware state, and `tycho-compositor` IPC events.

## Out of Scope

- **No General Notification Queue:** Application notifications (`org.freedesktop.Notifications`) belong to `components/notifications` (split per D4).
- **No Compositor Coupling:** Runs strictly as an external Wayland client outside `tycho-compositor` (which keeps zero animations and zero media codecs).
- **No Persistent Bar or Power Menu:** Persistent status telemetry belongs to `bar`, and power actions belong to `power-session`.

## Protocol & IPC Interfaces

- Wayland `zwlr_layer_shell_v1` (overlay layer, non-interactive)
- `tycho-compositor` Unix-socket IPC (`TYCHO_COMPOSITOR_SOCK`) for Caps Lock/modifier and hardware key triggers
- `audio-media` (`PipeWire` / `WirePlumber`) volume/sink state and system backlight interfaces
- `tycho-control` slot and configuration contract

## Dependencies

- **System:** `wayland-client`, `wayland-protocols`, GTK 4 runtime (`GLib`, `Cairo`, `Pango`, `Graphene`, `GdkPixbuf`, `libepoxy`, `fontconfig`, `pkg-config`), `pipewire` / `wireplumber`
- **Rust Crates / Packages:** `gtk4-rs`, `gtk4-layer-shell`, `zbus` (optional), PipeWire/backlight client bindings
