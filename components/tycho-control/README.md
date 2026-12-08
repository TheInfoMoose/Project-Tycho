# `tycho-control`

Standalone declarative slot registry, `user.d/`-preserving configuration compiler, live subsystem bridge (`ControlBackend`), and CLI (`tycho-control`) for Project-Tycho.

## Architectural Isolation

`components/tycho-control` is an independent Rust crate with **zero** path dependencies on sibling components under `components/`. All live subsystem interactions cross strict process boundaries:

- **Display / VRR / Tearing:** newline-delimited JSON IPC over `TYCHO_COMPOSITOR_SOCK` (64 KiB line cap, 2s read/write timeouts) matching `tycho-compositor`'s `IpcRequest` / `IpcResponse` contract.
- **Audio:** `tycho-audio-ctl` (`status`, `set <PCT>`, `toggle-mute`).
- **Power Profiles:** `tycho-power-session` (`--profile get`, `--profile set <performance|balanced|power-saver>`).
- **Input / Locale:** `tycho-input-apply` (`TYCHO_INPUT_CONFIG=<path>`).
- **Network / Bluetooth / VPN:** `tycho-network-ctl` (`status`, `bt power <on|off>`, `vpn list`, `vpn import-file <wireguard|openvpn> <PROFILE> <PATH>`).
- **Sharing / SMB / Firewall:** `tycho-sharing-ctl` (`status`, `set-mdns <on|off>`, `service <UNIT> <enable|disable>`, `firewall plan --config <PATH>`, `firewall apply --config <PATH> --confirm`).

### Graceful Degradation & Safety

- `ControlBackend::snapshot()` queries every subsystem independently. If a socket is absent, a daemon is offline, or a CLI binary is missing, that field degrades to `None` (or empty `outputs`) and a descriptive warning is appended to `warnings` rather than failing the snapshot.
- `apply_sharing_firewall(config, confirmed)` enforces explicit confirmation and returns `ControlError::Validation` without spawning any process unless `confirmed == true`.

## Swappable Slot Registry Defaults

| Category | Slot ID | Default Command |
| :--- | :--- | :--- |
| `shell` | `bar`, `launcher`, `notifications`, `osd`, `display_wallpaper` | `tycho-bar`, `tycho-launcher`, `tycho-notifications`, `tycho-osd`, `tycho-wallpaper-daemon` |
| `session` | `greeter`, `power_menu`, `lock` | `regreet`, `tycho-power-session --menu`, `tycho-lock` |
| `app` | `terminal`, `browser`, `file_manager` | `rio`, `chromium`, `yazi` (temporary Phase 4 slot until `tycho-files`) |
| `tui_suite` | `system_monitor`, `bluetooth`, `mixer`, `network_tui`, `git_tui`, `editor` | `btop`, `bluetui`, `wiremix`, `tycho-network-ctl`, `lazygit`, `nvim` |

## `user.d/` Preservation & Atomic Compilation

`compile_configs` validates the full `ControlConfig`, verifies that target paths are not symlinks before touching disk, and atomically writes `slots.toml`, `outputs.toml`, and `input.conf` (write temporary file → `sync_all()` → `rename`).

Any files inside `<config-dir>/user.d/` remain byte-for-byte untouched. When resolving effective slots via `load_effective_slots`, precedence is:

1. Built-in `SlotRegistry::default()`
2. `<config-dir>/slots.toml`
3. `<config-dir>/user.d/*.toml` (sorted lexicographically)

## Dual Settings UI (`tui` & `gui`)

`tycho-control` provides feature parity across two settings interfaces covering all 7 pages (`display`, `audio`, `power`, `input`, `network`, `sharing`, `slots`):

- **Terminal Control Deck (`tycho-control tui`):** Built on `ratatui` + `crossterm` with full keyboard navigation (`Tab`/`Shift+Tab`/`1`–`7`, `j`/`k`, `Enter`/`Space`, `+`/`-` for audio volume, `r` refresh, `q`/`Esc` quit) and an explicit `'y'` confirmation step before applying sharing firewall rules.
- **GTK 4 Settings App (`tycho-control gui`, `sway-settings` port):** Built on `gtk4` (`org.tycho.Control`) behind the default `gtk4-ui` feature. Strictly enforces Project-Tycho's **zero-animation policy** (`StackTransitionType::None`, transition duration `0`, `gtk-enable-animations = false`, and CSS `transition: none; animation: none;`).

### Building Without GTK 4

To build a headless/TUI-only binary without GTK 4 system libraries:

```bash
cargo build --no-default-features
cargo test --no-default-features
```

When compiled with `--no-default-features`, `tycho-control gui` returns a validation error stating that `gtk4-ui` is not enabled.

## CLI Usage

```bash
tycho-control status [--config-dir <DIR>]
tycho-control slots list [--config-dir <DIR>]
tycho-control slots get <ID> [--config-dir <DIR>]
tycho-control slots set <ID> <CMD> [--category <shell|session|app|tui_suite>] [--arg <ARG>]... [--config-dir <DIR>] [--dry-run]
tycho-control compile [--config <FILE>] [--output-dir <DIR>] [--dry-run]
tycho-control display set-vrr <off|on|fullscreen-only> [--output <NAME>] [--dry-run]
tycho-control display set-tearing <on|off> [--output <NAME>] [--dry-run]
tycho-control power set-profile <performance|balanced|power-saver> [--dry-run]
tycho-control tui [--config-dir <DIR>] [--dry-run]
tycho-control gui [--config-dir <DIR>] [--dry-run]
```

Exit codes:
- `0`: success
- `1`: runtime backend error or missing slot (`slots get`)
- `2`: CLI usage or validation error
