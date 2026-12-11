# `tycho-power-session` (`components/power-session`)

Standalone Rust power/session action engine, GTK 4 + `gtk4-layer-shell` power popup menu, hardened single-instance toggle socket, and hardware volume/brightness/media/lid key dispatcher for Project-Tycho.

## Scope & Architecture

- **GTK 4 + `gtk4-layer-shell` popup (`--menu`, `gtk4-ui` feature):** Adapted from `sway-power-menu` per D6 (`docs/DE_ARCHITECTURE.md`):
  - **Zero animations:** Disables GTK animations (`gtk-enable-animations = false`) and enforces `transition: none; animation: none;` in CSS.
  - **Layer-shell contract:** Opens an undecorated, non-resizable `Layer::Top` window (`namespace = "tycho-power-session"`) anchored `top|right` (`margin-top = 4px`, `margin-right = 6px`, width `230..360px`) with `KeyboardMode::Exclusive`.
  - **Dismissal, destructive confirmation & keyboard navigation:** Closes cleanly on `Escape` (or returns from the confirmation view back to the action list), focus loss after the 200ms grace window, compositor `zwlr_layer_surface_v1.closed` teardown (`connect_destroy`), or a second invocation over the toggle socket. Arrow (`Up`/`Down`) keys wrap focus across the active view's buttons and `Enter`/`Space` activates the focused button. When `confirm_destructive_actions = true` (default), clicking `Suspend`, `Reboot`, or `Shut Down` opens a zero-animation in-popup confirmation prompt (`Cancel` default-focused, `Confirm` styled `.danger`) before closing and running the deferred action.
  - **Feature gating:** `gtk4-ui` is enabled by default; `--no-default-features` compiles the headless CLI/action core with zero GTK dependencies (`run_power_menu` returns `PowerError::SlotUnconfigured("gtk4-ui")`).
- **Compositor IPC (no `swayipc` / hardcoded paths):** `logout` connects to `$TYCHO_COMPOSITOR_SOCK` (or `--socket <PATH>`) and sends the newline-delimited v1 JSON request `{"version":1,"command":"ExitSession"}`. Lock (`tycho-lock` by default) and optional full power screen actions are driven by `PowerSessionConfig` slot commands.
- **Power management & profiles (D9):** `suspend`, `reboot`, and `shutdown` invoke `systemctl suspend` / `systemctl reboot` / `systemctl poweroff` (`systemd-logind`). Performance / Balanced / Power-Saver profile switching (`--profile`, `--key power-profile-cycle`) uses `powerprofilesctl` with automatic fallback to Linux ACPI `platform_profile` sysfs (`low-power` <-> `power-saver`). For unprivileged desktop sessions, sysfs writes can route through `tycho-power-profile-helper` (`platform_profile_helper_command`, default `/usr/libexec/tycho-power-profile-helper`) authorized via its Polkit policy (`pkexec` / `org.tycho.power-profile.set`).
- **Hardened toggle & OSD sockets:** `acquire_or_toggle` creates a `0o600` Unix domain socket (default `${XDG_RUNTIME_DIR}/tycho-power-session.sock`, configurable via `--toggle-socket <PATH>`), signals an already-running instance with `"toggle\n"`, and verifies `fs::symlink_metadata().file_type().is_socket()` before unlinking stale sockets (never unlinking regular files, directories, or symlinks). Live `--key` and `--profile set|cycle` invocations also deliver versioned `OsdEnvelope` JSON frames best-effort to `tycho-osd.sock` (`--osd-socket` > `osd_socket_path` > `$XDG_RUNTIME_DIR/tycho-osd.sock`), degrading cleanly with a stderr warning when `tycho-osd` is absent.

## CLI Usage

```bash
tycho-power-session --menu [--toggle-socket PATH] [--socket PATH] [--config PATH] [--dry-run]
tycho-power-session --action <lock|suspend|logout|reboot|shutdown|full-power-menu> [--socket PATH] [--config PATH] [--dry-run]
tycho-power-session --key <volume-up|volume-down|volume-mute|mic-mute|brightness-up|brightness-down|media-play-pause|media-next|media-prev|lid-close|power-profile-cycle> [--socket PATH] [--osd-socket PATH] [--config PATH] [--dry-run]
tycho-power-session --profile <get|set <performance|balanced|power-saver>|cycle> [--osd-socket PATH] [--config PATH] [--dry-run]
tycho-power-session --list-actions
tycho-power-session --help
```

`--menu --dry-run` prints the deterministic layer-shell layout summary and ordered menu entries to stdout without requiring a Wayland display or touching the toggle socket.

## Configuration Schema (TOML)

When `--config <PATH>` is omitted, `tycho-power-session` automatically loads the first existing configuration file in precedence order:
`${XDG_CONFIG_HOME:-$HOME/.config}/tycho/power-session.toml` > `/etc/tycho/power-session.toml` > built-in defaults.

All fields are optional and default to:

```toml
lock_command = ["tycho-lock"]
# full_power_menu_command = ["wlogout"] # optional slot; unset omits Full Power Screen from --menu and returns SlotUnconfigured for --action
audio_ctl_command = "tycho-audio-ctl"
brightness_ctl_command = "brightnessctl"
player_ctl_command = "playerctl"
volume_step_pct = 5
volume_max_pct = 150
brightness_step_pct = 5
lid_close_action = "suspend"
power_profile_backend = "auto" # "auto" | "power-profiles-ctl" | "sysfs"
power_profiles_ctl_command = "powerprofilesctl"
platform_profile_sysfs_path = "/sys/firmware/acpi/platform_profile"
platform_profile_choices_sysfs_path = "/sys/firmware/acpi/platform_profile_choices"
confirm_destructive_actions = true
# osd_socket_path = "/run/user/1000/tycho-osd.sock" # optional override; defaults to $XDG_RUNTIME_DIR/tycho-osd.sock
platform_profile_helper_command = "/usr/libexec/tycho-power-profile-helper"
```

## Versioned `OsdEvent` JSON Contract (`version = 1`)

When `--key` produces an OSD notification or `--profile set|cycle` changes the active power profile, `tycho-power-session` delivers the newline-delimited `OsdEnvelope` JSON frame best-effort to `tycho-osd.sock` (`--osd-socket` > `osd_socket_path` > `$XDG_RUNTIME_DIR/tycho-osd.sock`, skipped on `--dry-run`) while preserving the stdout JSON contract (`OsdEnvelope` for `--key`, `PowerProfileStatus` for `--profile`):

```json
{"version":1,"event":{"kind":"volume","volume_pct":65,"muted":false}}
{"version":1,"event":{"kind":"mic_mute","muted":true}}
{"version":1,"event":{"kind":"brightness","brightness_pct":40}}
{"version":1,"event":{"kind":"media","action":"play-pause"}}
{"version":1,"event":{"kind":"caps_lock","active":true}}
{"version":1,"event":{"kind":"power_profile","profile":"performance"}}
```

## Verification

```bash
cd components/power-session
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test --workspace
```
