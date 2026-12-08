# `notifications` (`tycho-notifications`)

Standalone desktop notification daemon implementing `org.freedesktop.Notifications` over D-Bus on `wlr-layer-shell` for Project-Tycho.

- **Binary:** `tycho-notifications` (`components/notifications/Cargo.toml`)
- **Target Phase:** Phase 4 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone Rust crate inside `components/notifications/` with its own `Cargo.toml` and `Cargo.lock` (zero root Cargo workspace, zero cross-component `path` dependencies).

## Responsibilities

- Implement the D-Bus `org.freedesktop.Notifications` (spec v1.2) service at `/org/freedesktop/Notifications` via `zbus`:
  - Methods: `GetCapabilities`, `Notify`, `CloseNotification`, `GetServerInformation`.
  - Signals: `NotificationClosed`, `ActionInvoked`.
- Manage urgency (`Low`, `Normal`, `Critical`), in-place `replaces_id` updates, per-urgency expiration timeouts, interactive action buttons, bounded notification history, and Do Not Disturb (DND) mode (suppressing `Low`/`Normal` popups while still displaying `Critical` alerts and recording all notifications in history).
- Render notification cards on a zero-animation GTK 4 `gtk4-layer-shell` (`Layer::Overlay`, `Edge::Top | Edge::Right`, `KeyboardMode::None`, namespace `tycho-notifications`) stack, slot-swappable via `tycho-control` with off-the-shelf daemons or a future Phase 5 pure-Rust UI evaluation.
- Expose a hardened `0o600` Unix domain control socket (`$XDG_RUNTIME_DIR/tycho-notifications.sock`) supporting `Status`, `SetDnd`, `ToggleDnd`, `DismissAll`, and `History` JSON line requests.

## Out of Scope

- **No Transient Hardware OSD:** Volume, brightness, and Caps Lock overlays belong to `components/osd` (split from `notifications` per D4).
- **No Compositor Coupling:** Runs strictly as an external Wayland client outside `tycho-compositor` (which keeps zero animations and zero media codecs).

## CLI Usage

```bash
tycho-notifications [--config <PATH>] [--control-socket <PATH>]
tycho-notifications --dry-run
tycho-notifications --status
tycho-notifications --dnd on|off|toggle
tycho-notifications --dismiss-all
tycho-notifications --notify-test "Summary" "Optional body"
```

## Protocol & IPC Interfaces

- D-Bus session bus (`org.freedesktop.Notifications` at `/org/freedesktop/Notifications`)
- Wayland `zwlr_layer_shell_v1` (`Layer::Overlay`, `Edge::Top | Edge::Right`)
- Hardened `0o600` Unix domain control socket (`$XDG_RUNTIME_DIR/tycho-notifications.sock`)
- `tycho-control` slot and configuration contract

## Dependencies

- **System:** `wayland-client`, `wayland-protocols`, `dbus` / `dbus-broker`, GTK 4 runtime (`GLib`, `Cairo`, `Pango`, `Graphene`, `GdkPixbuf`, `libepoxy`, `fontconfig`, `pkg-config`)
- **Rust Crates:** `zbus`, `serde`, `serde_json`, `toml`, `thiserror`, optional `gtk4` + `gtk4-layer-shell` (`default = ["gtk4-ui"]`)
