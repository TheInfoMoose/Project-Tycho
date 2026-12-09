# `tui-suite` — Pinned Phase 4 App & TUI Companion Slots

Declarative, swappable application and TUI companion slot defaults for Project-Tycho (`FEAT-0022`, `TASK-0008`, D7/D9/D10).
All slots conform to the `tycho-control` `SlotRegistry` TOML contract (`version = 1`) and can be overridden per-user or per-distribution (such as `NovOS` swapping `browser` to `ungoogled-chromium`) without modifying compositor or shell binaries.

## Pinned Phase 4 Slot Defaults (`config/slots.toml`)

| Slot ID | Category | Default Command | Role |
|---|---|---|---|
| `terminal` | `app` | `rio` | GPU-accelerated Rust terminal emulator (Kitty Graphics + Sixel, D10) |
| `browser` | `app` | `chromium` | Debian Wayland browser with hardening policy (swappable to `ungoogled-chromium` in `NovOS`, D10) |
| `file_manager` | `app` | `tycho-files` | Custom pure-Rust TUI file manager with Miller columns and Kitty Graphics previews (D10) |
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

Per-user overrides live in `${XDG_CONFIG_HOME:-~/.config}/tycho/slots.toml` and `${XDG_CONFIG_HOME:-~/.config}/tycho/user.d/*.toml`, layering cleanly over `/etc/tycho/user.d/*.toml`, `/etc/tycho/slots.toml`, and built-in defaults.

## Chromium Wayland Flags & Hardening Policy

- **Wayland, PipeWire & Keyring Flags (`config/chromium-flags.conf` & `config/chromium-wayland.sh`):**
  - `--ozone-platform-hint=auto`
  - `--enable-features=UseOzonePlatform,WebRTCPipeWireCapturer`
  - `--password-store=gnome-libsecret`
  - `config/chromium-wayland.sh` is a POSIX `sh` drop-in installed to `/etc/chromium.d/tycho-wayland` that appends these flags to `CHROMIUM_FLAGS` and exports it for Debian's `/usr/bin/chromium` wrapper. `config/chromium-flags.conf` provides the bare flag list for per-user `${XDG_CONFIG_HOME:-~/.config}/chromium-flags.conf` (shipped as a system reference at `/etc/tycho/chromium-flags.conf`).
- **Managed Hardening Policy (`config/chromium-policy.json`):** Disables telemetry (`MetricsReportingEnabled`), background mode (`BackgroundModeEnabled`), Privacy Sandbox prompts/ad topics (`PrivacySandboxPromptEnabled`, `PrivacySandboxAdTopicsEnabled`), credit-card autofill (`AutofillCreditCardEnabled`), and blocks default web notification prompts (`DefaultNotificationsSetting: 2`) while preserving Wayland rendering and PipeWire WebRTC screen capture.

## Install Paths

| Repository Path | Target Install Path |
|---|---|
| `config/slots.toml` | `/etc/tycho/slots.toml` |
| `config/chromium-flags.conf` | `${XDG_CONFIG_HOME:-~/.config}/chromium-flags.conf` (system reference `/etc/tycho/chromium-flags.conf`) |
| `config/chromium-wayland.sh` | `/etc/chromium.d/tycho-wayland` |
| `config/chromium-policy.json` | `/etc/chromium/policies/managed/tycho-policy.json` |
| `bin/tycho-slot-launch` | `/usr/bin/tycho-slot-launch` |

## `tycho-slot-launch` Usage

```bash
tycho-slot-launch [--slots-file <PATH>] [--dry-run] [--in-terminal] <SLOT_ID> [-- <EXTRA_ARGS>...]
```

`tycho-slot-launch` honors the full `tycho-control` `SlotSpec` TOML contract (`command`, single- and multi-line `args = [...]`, and `[slots.<id>.env]`) without `eval` or Python:

- **Direct launch:** `<slot_cmd> [<slot_args>...] [<extra_args>...]`
- **`--in-terminal` launch:** `<term_cmd> [<term_args>...] -e <slot_cmd> [<slot_args>...] [<extra_args>...]`
- **Environment variables:** Entries from `[slots.<id>.env]` (and `[slots.terminal.env]` under `--in-terminal`, with `<SLOT_ID>` winning on key collisions) are merged in deterministic key order and passed via `exec env` (or prefixed as `KEY=VALUE ...` under `--dry-run`).

Layered resolution precedence (highest to lowest, resolved independently per slot ID so partial user overrides fall back cleanly for unoverridden slots):

- **Default mode** (no `--slots-file` or `$TYCHO_SLOTS_FILE`):
  1. `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/user.d/*.toml` (reverse lexicographical order, matching `tycho-control::load_effective_slots`)
  2. `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/slots.toml`
  3. `/etc/tycho/user.d/*.toml` (reverse lexicographical order)
  4. `/etc/tycho/slots.toml`
  5. `<script_dir>/../config/slots.toml`
- **Explicit mode** (`--slots-file <PATH>` or `$TYCHO_SLOTS_FILE`):
  1. `<dirname(PATH)>/user.d/*.toml` (reverse lexicographical order when `basename(PATH) == "slots.toml"`)
  2. `<PATH>`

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
