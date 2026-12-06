# `notifications`

Desktop notification daemon implementing `org.freedesktop.Notifications` over D-Bus on `wlr-layer-shell` for Project-Tycho.

- **Target Phase:** Phase 4 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/notifications/` with its own `Cargo.toml` and `Cargo.lock` when built as a Rust crate (zero root Cargo workspace, zero cross-component path dependencies).

## Responsibilities

- Implement the D-Bus `org.freedesktop.Notifications` specification for desktop applications and system services.
- Render notification cards as a separate `wlr-layer-shell` client (GTK 4 first, slot-swappable via `tycho-control` with off-the-shelf daemons such as `mako`/`swaync` or a future Phase 5 pure-Rust UI evaluation).
- Respect zero-animation desktop behavior (instant show/dismiss without slide or fade transitions).

## Out of Scope

- **No Transient Hardware OSD:** Volume, brightness, and Caps Lock overlays belong to `components/osd` (split from `notifications` per D4).
- **No Compositor Coupling:** Runs strictly as an external Wayland client outside `tycho-compositor` (which keeps zero animations and zero media codecs).

## Protocol & IPC Interfaces

- D-Bus session bus (`org.freedesktop.Notifications`)
- Wayland `zwlr_layer_shell_v1` (top/overlay layer)
- `tycho-control` slot and configuration contract

## Dependencies

- **System:** `wayland-client`, `wayland-protocols`, `dbus` / `dbus-broker`, GTK 4 runtime (`GLib`, `Cairo`, `Pango`, `Graphene`, `GdkPixbuf`, `libepoxy`, `fontconfig`, `pkg-config`)
- **Rust Crates / Packages:** `gtk4-rs`, `gtk4-layer-shell`, `zbus` (or slot-swappable `mako`/`swaync`)
