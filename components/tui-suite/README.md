# `tui-suite` — Canonical Tycho Slot Defaults & TUI Companion Suite

Declarative, swappable shell, session, application, and TUI companion slot defaults for Project-Tycho (`FEAT-0022`, `TASK-0008`, D7/D9/D10/D14).
All 17 canonical slots conform to the `tycho-control` `SlotRegistry` TOML contract (`version = 1`) and can be overridden per-user or per-distribution (such as `NovOS` swapping `browser` to `ungoogled-chromium`) without modifying compositor or shell binaries.

## Canonical Default Slots (`config/slots.toml`)

| Slot ID | Category | Default Command | Default Args | Role |
|---|---|---|---|---|
| `bar` | `shell` | `tycho-bar` | `[]` | Status bar and SNI system tray |
| `launcher` | `shell` | `tycho-launcher` | `[]` | Categorized application menu and spotlight launcher |
| `notifications` | `shell` | `tycho-notifications` | `[]` | Desktop notification daemon |
| `osd` | `shell` | `tycho-osd` | `[]` | Transient on-screen display pop-ups |
| `display_wallpaper` | `shell` | `tycho-wallpaper-daemon` | `[]` | Multi-output background wallpaper layer client |
| `greeter` | `session` | `regreet` | `[]` | Pre-login `greetd` graphical greeter |
| `power_menu` | `session` | `tycho-power-session` | `["--menu"]` | Power and session lifecycle menu |
| `lock` | `session` | `tycho-lock` | `[]` | Wayland session screen locker |
| `terminal` | `app` | `rio` | `[]` | GPU-accelerated Rust terminal emulator (Kitty Graphics + Sixel, D10) |
| `browser` | `app` | `chromium` | `[]` | Debian Wayland browser with hardening policy (swappable to `ungoogled-chromium` in `NovOS`, D10) |
| `file_manager` | `app` | `tycho-files` | `[]` | Custom pure-Rust TUI file manager with Miller columns and Kitty Graphics previews (D10) |
| `system_monitor` | `tui_suite` | `btop` | `[]` | System resource monitor TUI (D9) |
| `bluetooth` | `tui_suite` | `bluetui` | `[]` | Bluetooth management TUI over `bluez` (D7) |
| `mixer` | `tui_suite` | `wiremix` | `[]` | PipeWire/WirePlumber audio mixer TUI |
| `network_tui` | `tui_suite` | `tycho-control` | `["tui", "--tab", "network"]` | Network and VPN management TUI (D14) |
| `git_tui` | `tui_suite` | `lazygit` | `[]` | Git repository management TUI |
| `editor` | `tui_suite` | `nvim` | `[]` | Terminal text editor |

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
tycho-slot-launch [--slots-file <PATH>] [--dry-run] [--in-terminal] [--terminal-exec-flag <FLAG>] <SLOT_ID> [-- <EXTRA_ARGS>...]
```

`tycho-slot-launch` honors the full `tycho-control` `SlotSpec` TOML contract (`command`, single- and multi-line `args = [...]`, and `[slots.<id>.env]`) without `eval` or Python:

- **Direct launch:** `<slot_cmd> [<slot_args>...] [<extra_args>...]`
- **`--in-terminal` launch:** `<term_cmd> [<term_args>...] [<exec_flag_tokens>...] <slot_cmd> [<slot_args>...] [<extra_args>...]`
- **`--in-terminal` exec-flag resolution (highest to lowest precedence):**
  1. `--terminal-exec-flag <FLAG>` (or `--terminal-exec-flag=<FLAG>`). Multi-word values such as `"start --"` split on ASCII whitespace without globbing; an explicit empty value (`""`) omits the exec flag and passes `<slot_cmd>` directly.
  2. Process environment variable `TYCHO_TERMINAL_EXEC_FLAG` (if set, including empty `""`).
  3. `[slots.terminal.env]` `TYCHO_TERMINAL_EXEC_FLAG` in the resolved `terminal` slot (keeps full `SlotRegistry` TOML compatibility; omitted from launched child `ENV_PAIRS` when consumed as launcher config).
  4. Built-in default inferred from `basename` of `<term_cmd>`: `wezterm` → `start --`, `gnome-terminal` or `kgx` → `--`, all other terminals (`rio`, `alacritty`, `foot`, `kitty`, `ghostty`, etc.) → `-e`.
- **Environment variables:** Entries from `[slots.<id>.env]` (and `[slots.terminal.env]` under `--in-terminal`, excluding `TYCHO_TERMINAL_EXEC_FLAG`, with `<SLOT_ID>` winning on key collisions) are merged in deterministic key order and passed via `exec env` (or prefixed as `KEY=VALUE ...` under `--dry-run`).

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
tycho-slot-launch launcher
tycho-slot-launch browser
tycho-slot-launch --in-terminal system_monitor
tycho-slot-launch --dry-run --in-terminal --terminal-exec-flag "start --" bluetooth
TYCHO_TERMINAL_EXEC_FLAG="" tycho-slot-launch --dry-run --in-terminal system_monitor
```

## Verification

Run the offline self-test suite:

```bash
components/tui-suite/bin/tycho-tui-suite-verify.sh --self-test
```
