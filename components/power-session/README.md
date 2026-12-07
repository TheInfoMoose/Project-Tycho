# `tycho-power-session` (`components/power-session`)

Standalone Rust core engine for Project-Tycho's power/session lifecycle actions, hardened single-instance toggle socket, and hardware volume/brightness/media/lid key dispatching.

## Scope & Architecture

- **Zero GUI / Sway / COSMIC coupling:** This crate contains no `gtk4`, `gtk4-layer-shell`, or `swayipc` dependencies and no hardcoded user home paths.
- **Compositor IPC:** `logout` connects to `$TYCHO_COMPOSITOR_SOCK` (or `--socket <PATH>`) and sends the newline-delimited v1 JSON request `{"version":1,"command":"ExitSession"}`.
- **Power management:** `suspend`, `reboot`, and `shutdown` invoke `systemctl suspend` / `systemctl reboot` / `systemctl poweroff` (`systemd-logind`).
- **Hardened toggle socket:** `acquire_or_toggle` creates a `0o600` Unix domain socket, signals an already-running instance with `"toggle\n"`, and verifies `fs::symlink_metadata().file_type().is_socket()` before unlinking stale sockets (never unlinking regular files, directories, or symlinks).
- **Phase 3B GTK 4 popup UI:** Following `[USER] 3G` (host GTK 4 + `gtk4-layer-shell` dev setup), the Phase 3B layer-shell popup menu consumes `PowerActionDescriptor`, `PowerDispatcher`, and `acquire_or_toggle` directly from this crate.

## CLI Usage

```bash
tycho-power-session --action <lock|suspend|logout|reboot|shutdown|full-power-menu> [--socket PATH] [--config PATH] [--dry-run]
tycho-power-session --key <volume-up|volume-down|volume-mute|mic-mute|brightness-up|brightness-down|media-play-pause|media-next|media-prev|lid-close> [--socket PATH] [--config PATH] [--dry-run]
tycho-power-session --list-actions
tycho-power-session --help
```

## Configuration Schema (TOML)

All fields are optional and default to:

```toml
lock_command = ["swaylock", "-f"]
# full_power_menu_command = ["wlogout"] # optional slot; unset returns SlotUnconfigured
audio_ctl_command = "tycho-audio-ctl"
brightness_ctl_command = "brightnessctl"
player_ctl_command = "playerctl"
volume_step_pct = 5
volume_max_pct = 150
brightness_step_pct = 5
lid_close_action = "suspend"
```

## Versioned `OsdEvent` JSON Contract (`version = 1`)

When `--key` produces an OSD notification, `tycho-power-session` prints a single JSON line (`OsdEnvelope`) to stdout for Phase 4 `osd`:

```json
{"version":1,"event":{"kind":"volume","volume_pct":65,"muted":false}}
{"version":1,"event":{"kind":"mic_mute","muted":true}}
{"version":1,"event":{"kind":"brightness","brightness_pct":40}}
{"version":1,"event":{"kind":"media","action":"play-pause"}}
{"version":1,"event":{"kind":"caps_lock","active":true}}
```

## Verification

```bash
cd components/power-session
CARGO_NET_OFFLINE=true cargo fmt --all -- --check
CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets -- -D warnings
CARGO_NET_OFFLINE=true cargo test --workspace
```
