# `osd` (`tycho-osd`)

Standalone transient On-Screen Display (OSD) overlay daemon for volume, microphone mute, brightness, media actions, Caps Lock, Num Lock, and power-profile feedback in Project-Tycho.

- **Binary:** `tycho-osd` (library crate `tycho_osd`)
- **Target Phase:** Phase 4 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone Rust crate inside `components/osd/` with its own `Cargo.toml` and `Cargo.lock` (zero root Cargo workspace, zero cross-component `path` dependencies).

## Responsibilities

- Render lightweight, non-interactive `zwlr_layer_shell_v1` `Layer::Overlay` pop-ups anchored to the bottom edge (horizontally centered, `KeyboardMode::None`, `namespace = "tycho-osd"`) using either:
  - Default GTK 4 (`gtk4-ui` feature, `gtk4-layer-shell`), or
  - Opt-in pure-Rust `smithay-client-toolkit` + `tiny-skia` (`rust-ui` feature, zero C UI dependencies, `wl_shm` software rasterization with mixed-case 5x7 bitmap glyphs and vector symbolic icons).
- Enforce instant display and instant auto-hide with zero CSS transitions/animations (`transition: none;`, `animation: none;`, and `gtk-enable-animations = false`) and event-driven 0 Hz idle waits in both backends (`glib` event-driven wakeup + one-shot timer in `gtk4-ui`, `poll(2)` over the Wayland fd and Unix wakeup pipe with exact deadline timeouts in `rust-ui`).
- Consume versioned `OsdEnvelope` v1 JSON lines from:
  - A hardened `0o600` Unix domain socket (`$XDG_RUNTIME_DIR/tycho-osd.sock`), refusing regular files, directories, symlinks, and active listeners while unlinking only stale `ConnectionRefused` sockets.
  - Optional `--stdin` newline-delimited JSON input.
- Subscribe to `tycho-compositor` IPC (`TYCHO_COMPOSITOR_SOCK`) `SubscribeEvents` and emit `CapsLock` and `NumLock` OSD updates strictly on `ModifiersChanged` state transitions.

## Out of Scope

- **No General Notification Queue:** Application notifications (`org.freedesktop.Notifications`) belong to `components/notifications` (split per D4).
- **No Compositor Coupling:** Runs strictly as an external Wayland client outside `tycho-compositor`.
- **No Persistent Bar or Power Menu:** Persistent status telemetry belongs to `bar`, and power actions belong to `power-session`.

## `OsdEnvelope` v1 JSON Contract

Wire-compatible with `power-session` (`OSD_EVENT_VERSION = 1`, `MAX_OSD_LINE_BYTES = 16384`):

```json
{"version":1,"event":{"kind":"volume","volume_pct":75,"muted":false}}
{"version":1,"event":{"kind":"mic_mute","muted":true}}
{"version":1,"event":{"kind":"brightness","brightness_pct":80}}
{"version":1,"event":{"kind":"media","action":"play-pause"}}
{"version":1,"event":{"kind":"caps_lock","active":true}}
{"version":1,"event":{"kind":"num_lock","active":true}}
{"version":1,"event":{"kind":"power_profile","profile":"power-saver"}}
```

## Configuration & Systemd Service

- **Default config:** `config/osd.toml` (installed to `/etc/tycho/osd.toml`). Precedence: `--config <PATH>` > `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/osd.toml` > `/etc/tycho/osd.toml` > built-in defaults (`hide_timeout_ms = 1500`, `width_px = 260`, `margin_bottom_px = 64`, `subscribe_compositor_ipc = true`).
- **Systemd user unit:** `systemd/tycho-osd.service` (`PartOf=tycho-session.target`, `After=tycho-session.target`, `WantedBy=tycho-session.target`).

## CLI Usage

```bash
tycho-osd [--config <PATH>] [--socket <PATH>] [--compositor-socket <PATH>] \
          [--backend <gtk4|rust>] [--benchmark-frames <N>] \
          [--send <JSON>] [--once <JSON>] [--stdin] [--dry-run] [-h|--help]
```

- Validate and inspect effective layer-shell configuration with a sample event:
  ```bash
  tycho-osd --dry-run --once '{"version":1,"event":{"kind":"volume","volume_pct":75,"muted":false}}'
  ```
- Send an OSD envelope to a running `tycho-osd` daemon:
  ```bash
  tycho-osd --send '{"version":1,"event":{"kind":"brightness","brightness_pct":65}}'
  ```
- Run the daemon with the opt-in pure-Rust (`sctk` + `tiny-skia`) backend (requires `--features rust-ui`):
  ```bash
  cargo run --no-default-features --features rust-ui -- --backend rust
  ```
- Benchmark pure-Rust ARGB8888 software rasterization latency (`--benchmark-frames <N>` outputs JSON metrics and exits):
  ```bash
  cargo run --release --no-default-features --features rust-ui -- \
    --benchmark-frames 200 \
    --once '{"version":1,"event":{"kind":"volume","volume_pct":75,"muted":false}}'
  ```

For empirical `gtk4-ui` vs. `rust-ui` measurements and toolkit recommendations, see [docs/baselines/phase5a-rust-ui-eval.md](../../docs/baselines/phase5a-rust-ui-eval.md).

## Build & Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --no-default-features --all-targets -- -D warnings
cargo clippy --no-default-features --features rust-ui --all-targets -- -D warnings
cargo clippy --all-features --all-targets -- -D warnings
cargo test --workspace
cargo test --no-default-features
cargo test --no-default-features --features rust-ui
cargo test --all-features
```
