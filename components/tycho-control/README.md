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
```

Exit codes:
- `0`: success
- `1`: runtime backend error or missing slot (`slots get`)
- `2`: CLI usage or validation error
