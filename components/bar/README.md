# `tycho-bar` (`components/bar`)

Standalone Rust status bar panel, `tycho-compositor` IPC telemetry bridge, built-in D-Bus `org.kde.StatusNotifierWatcher` (SNI) tray host, and quick-access shell launcher for Project-Tycho.

## Responsibility

- Renders a single-row Wayland status bar anchored to the top or bottom screen edge with automatic exclusive-zone reservation.
- Displays live workspace pills (with click-to-switch), focused application title, local clock, SNI system tray icons, and quick-access controls for Network/Bluetooth, Audio, Power Profiles, System Monitor, Application Launcher, and Power Menu.
- Provides headless `--status` (versioned JSON snapshot) and `--dry-run` (layer-shell geometry, narrow/wide label formatting, and quick-action bindings) inspection modes for CI and diagnostics.

## Zero-Animation GTK 4 + `gtk4-layer-shell` Contract

- **Layer-shell surface:** Undecorated, non-resizable `gtk4::Window` initialized with `gtk4-layer-shell` on `Layer::Top`, `namespace = "tycho-bar"`, anchored `left|right|top` (or `left|right|bottom`), `auto_exclusive_zone_enable()`, and `KeyboardMode::None`.
- **Zero animations:** Disables GTK animations globally (`gtk-enable-animations = false`) and enforces `transition: none; animation: none;` across all widgets in `BAR_CSS`.
- **Non-blocking main thread:** All compositor IPC calls, subsystem CLI queries, mute/profile toggles, and quick-action launches execute off the GTK main thread via `gio::spawn_blocking` with in-flight guards and error recovery.
- **Feature gating:** `gtk4-ui` is enabled by default; `--no-default-features` compiles the headless core library and CLI (`--status`, `--dry-run`) without GTK dependencies.

## IPC, D-Bus SNI & Quick-Access Slot Bindings

- **Compositor IPC (`$TYCHO_COMPOSITOR_SOCK` / `--socket`):** Uses the newline-delimited v1 JSON protocol (`GetWorkspaces`, `GetState`, `SwitchWorkspace`, and a reconnecting background `SubscribeEvents` listener reacting to `WorkspaceChanged`, `FocusChanged`, and `OutputsChanged`). `SwitchWorkspace` accepts both live compositor `GeometryCommits` payloads and `Ack` replies.
- **D-Bus SNI tray (`org.kde.StatusNotifierWatcher`):** Served on the session bus via `zbus` at `/StatusNotifierWatcher` with automatic `NameOwnerChanged` cleanup when tray clients exit. If the session bus is unavailable, the bar logs a warning and continues running.
- **Quick-access controls & telemetry:**
  - **Apps:** `tycho-slot-launch launcher`
  - **Network:** status via `tycho-network-ctl status`; click opens `tycho-control gui`
  - **Bluetooth:** status via `tycho-network-ctl status`; click opens `tycho-slot-launch --in-terminal bluetooth` (`bluetui`)
  - **Audio:** status/mute toggle via `tycho-audio-ctl status` / `toggle-mute`; Mixer button opens `tycho-slot-launch --in-terminal mixer`
  - **Power Profile:** status/cycle via `tycho-power-session --profile get` / `cycle`
  - **Monitor:** click opens `tycho-slot-launch --in-terminal system_monitor` (`btop`)
  - **Power Menu:** click opens `tycho-power-session --menu`

## CLI Usage

```bash
tycho-bar [--position <top|bottom>] [--height <PX>] [--config <PATH>] [--socket <PATH>]
tycho-bar --status [--config <PATH>] [--socket <PATH>]
tycho-bar --dry-run [--position <top|bottom>] [--height <PX>] [--config <PATH>] [--socket <PATH>]
tycho-bar --help
```

- `--status` prints a single-line `BarSnapshot` JSON document (degrading offline subsystems gracefully) and exits `0`.
- `--dry-run` prints the layer-shell configuration, narrow (`800px`) and wide (`1920px`) formatted labels, SNI tray count, and quick-action bindings without requiring a Wayland display.

## Configuration & Systemd User Service

- **Config auto-load precedence:**
  1. Explicit `--config <PATH>` (must exist and parse cleanly; errors if missing or invalid).
  2. User override at `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/bar.toml` (loaded if present as a file).
  3. System default at `/etc/tycho/bar.toml` (shipped in `config/bar.toml`; loaded if present as a file).
  4. Built-in `BarConfig::default()`.
  Malformed TOML or out-of-bounds values in any selected or auto-discovered config file fail fast with an error instead of silently falling back. CLI `--position` and `--height` flags override loaded config values before validation.
- **Systemd user unit (`systemd/tycho-bar.service`):** Ships a ready-to-enable `systemd --user` service (`PartOf=tycho-session.target`, `After=tycho-session.target`, `WantedBy=tycho-session.target`) executing `/usr/bin/tycho-bar` with `Restart=on-failure` (`RestartSec=1s`).

## Standalone Isolation & Out-of-Scope Boundaries

- `components/bar` is an independent Rust crate with its own `Cargo.toml` and `Cargo.lock` (no root workspace). It interacts with other desktop components strictly through Wayland layer-shell, `tycho-compositor` Unix-socket IPC, D-Bus, and `tycho-control` slot commands.
- **Out of scope:** Window management/tiling (`tycho-compositor` / `tycho-tiler`), notification popups (`components/notifications`), transient volume/brightness overlays (`components/osd`), full settings UI (`components/tycho-control`), and animations.

## Verification

```bash
cd components/bar
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test --workspace
cargo test --no-default-features
```
