# `tui-suite` — Pinned Phase 4 App & TUI Companion Slots

Declarative, swappable application and TUI companion slot defaults for Project-Tycho (`FEAT-0022`, `TASK-0008`, D7/D9/D10).
All slots conform to the `tycho-control` `SlotRegistry` TOML contract (`version = 1`) and can be overridden per-user or per-distribution (such as `NovOS` swapping `browser` to `ungoogled-chromium`) without modifying compositor or shell binaries.

## Pinned Phase 4 Slot Defaults (`config/slots.toml`)

| Slot ID | Category | Default Command | Role |
|---|---|---|---|
| `terminal` | `app` | `rio` | GPU-accelerated Rust terminal emulator (Kitty Graphics + Sixel, D10) |
| `browser` | `app` | `chromium` | Debian Wayland browser with hardening policy (swappable to `ungoogled-chromium` in `NovOS`, D10) |
| `file_manager` | `app` | `yazi` | Temporary Phase 4 file manager slot (superseded by `tycho-files` in Phase 5A, D10) |
| `system_monitor` | `tui_suite` | `btop` | System resource monitor TUI (D9) |
| `bluetooth` | `tui_suite` | `bluetui` | Bluetooth management TUI over `bluez` (D7) |
| `mixer` | `tui_suite` | `wiremix` | PipeWire/WirePlumber audio mixer TUI |
| `git_tui` | `tui_suite` | `lazygit` | Git repository management TUI |
| `editor` | `tui_suite` | `nvim` | Terminal text editor |

## Swapping Slots via `tycho-control`

Inspect effective slots or swap any slot cleanly:

```bash
tycho-control slots list
tycho-control slots set browser ungoogled-chromium --category app
```

Per-user overrides are stored in `${XDG_CONFIG_HOME:-~/.config}/tycho/slots.toml` and overlay `/etc/tycho/slots.toml`.

## Chromium Wayland Flags & Hardening Policy

- **Wayland, PipeWire & Keyring Flags (`config/chromium-flags.conf`):**
  - `--ozone-platform-hint=auto`
  - `--enable-features=UseOzonePlatform,WebRTCPipeWireCapturer`
  - `--password-store=gnome-libsecret`
- **Managed Hardening Policy (`config/chromium-policy.json`):** Disables telemetry (`MetricsReportingEnabled`), background mode (`BackgroundModeEnabled`), Privacy Sandbox prompts/ad topics (`PrivacySandboxPromptEnabled`, `PrivacySandboxAdTopicsEnabled`), credit-card autofill (`AutofillCreditCardEnabled`), and blocks default web notification prompts (`DefaultNotificationsSetting: 2`) while preserving Wayland rendering and PipeWire WebRTC screen capture.

## Install Paths

| Repository Path | Target Install Path |
|---|---|
| `config/slots.toml` | `/etc/tycho/slots.toml` |
| `config/chromium-flags.conf` | `${XDG_CONFIG_HOME:-~/.config}/chromium-flags.conf` (or `/etc/chromium.d/tycho-wayland`) |
| `config/chromium-policy.json` | `/etc/chromium/policies/managed/tycho-hardening.json` |
| `bin/tycho-slot-launch` | `/usr/bin/tycho-slot-launch` |

## `tycho-slot-launch` Usage

```bash
tycho-slot-launch [--slots-file <PATH>] [--dry-run] [--in-terminal] <SLOT_ID> [-- <EXTRA_ARGS>...]
```

Slots file precedence (highest to lowest):
1. `--slots-file <PATH>`
2. `$TYCHO_SLOTS_FILE`
3. `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/slots.toml`
4. `/etc/tycho/slots.toml`
5. `<script_dir>/../config/slots.toml`

Examples:

```bash
tycho-slot-launch browser
tycho-slot-launch --in-terminal system_monitor
tycho-slot-launch --dry-run --in-terminal bluetooth
```

## Verification

Run the offline self-test suite:

```bash
components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test
```
