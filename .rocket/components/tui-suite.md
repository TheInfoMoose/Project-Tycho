# Integrated TUI Suite (`tui-suite`)

## Scope
Replaceable keyboard-first app and TUI companion slot definitions compiled by `tycho-control` (`components/tui-suite`, D2, D9, D10). Ships `config/slots.toml`, `config/chromium-flags.conf`, `config/chromium-policy.json`, `bin/tycho-slot-launch`, and `bin/tycho-tui-suite-verify.sh` with pinned swappable defaults:
- `terminal`: `rio` (pure Rust, GPU-accelerated, Kitty Graphics + Sixel)
- `browser`: Debian `chromium` (Wayland flags, PipeWire screencast, `keyring-secrets`, hardening policy; swappable to `ungoogled-chromium` in `NovOS`)
- `system_monitor`: `btop`
- `bluetooth`: `bluetui` (`bluez`)
- `file_manager`: `tycho-files` (swappable via `tycho-control` slot contract)

## Connections
- **Contained by:** `desktop`
- **Configured by:** `tycho-control` (`slot-contract`)
- **Invoked by:** `session-entry` (`startup-slots`), `bar`, `launcher`
