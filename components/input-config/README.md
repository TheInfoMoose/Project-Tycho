# `input-config` — Input & Keymap Configuration

Declarative keyboard layout (XKB), keyboard repeat timing, `libinput` pointer/touchpad parameters, and optional `fcitx5` Wayland Input Method Editor (IME) configuration for Project-Tycho.

## Overview

`input-config` provides a single `KEY=VALUE` configuration contract (`input.conf`) and session initializer (`tycho-input-apply`) that validates input settings, exports normalized environment variables into `systemd --user` and D-Bus, and optionally starts `fcitx5` in non-blocking daemon mode.

### XKB & Keyboard Repeat

- Exports `XKB_DEFAULT_RULES`, `XKB_DEFAULT_MODEL`, `XKB_DEFAULT_LAYOUT`, and (when non-empty) `XKB_DEFAULT_VARIANT` and `XKB_DEFAULT_OPTIONS`.
- Exports validated positive integer keyboard repeat parameters (`TYCHO_KB_REPEAT_DELAY_MS`, `TYCHO_KB_REPEAT_RATE`) consumed by `tycho-compositor`.

### `libinput` Pointer & Touchpad Parameters

- `TYCHO_POINTER_ACCEL_PROFILE`: `flat` (default) or `adaptive`.
- `TYCHO_POINTER_ACCEL_SPEED`: finite decimal in `[-1.0, 1.0]` (default `0.0`).
- `TYCHO_POINTER_NATURAL_SCROLL`: `0` (default) or `1`.
- `TYCHO_TOUCHPAD_TAP_TO_CLICK`: `1` (default) or `0`.

### Optional `fcitx5` Wayland IME

- Controlled by `TYCHO_IME_ENABLE` (`0` default, `1` to enable) and `TYCHO_IME_BACKEND` (`fcitx5` or `none`).
- When enabled with `fcitx5`, `tycho-input-apply`:
  - Exports `QT_IM_MODULE=fcitx`, `XMODIFIERS=@im=fcitx`, and `SDL_IM_MODULE=fcitx`.
  - Does **not** force `GTK_IM_MODULE`, allowing Wayland GTK 4 applications to use native `zwp_text_input_v3`.
  - Launches `fcitx5 -d` detached from stdio with a bounded `0.1s` startup check so `tycho-input.service` (`Type=oneshot`) never hangs and early failures propagate cleanly.

## `tycho-control` Integration

`tycho-control` compiles user input preferences into `${XDG_CONFIG_HOME:-~/.config}/tycho/input.conf` (or `/etc/tycho/input.conf` for system defaults) without touching user overrides outside the managed contract. `tycho-compositor` reads the propagated XKB and `libinput` session variables on startup and via IPC updates.

## Install Paths & Precedence

| Artifact | Install Path |
|---|---|
| Default config | `/etc/tycho/input.conf` |
| User override config | `${XDG_CONFIG_HOME:-~/.config}/tycho/input.conf` |
| Session applier | `/usr/bin/tycho-input-apply` |
| Systemd user unit | `/usr/lib/systemd/user/tycho-input.service` |

Configuration precedence (lowest to highest):
1. Built-in defaults in `tycho-input-apply`
2. `/etc/tycho/input.conf`
3. `${XDG_CONFIG_HOME:-~/.config}/tycho/input.conf` (or solely `$TYCHO_INPUT_CONFIG` when set)
4. Explicit process environment variables

## Verification

Run the offline self-test suite (zero Python, zero live display server required):

```bash
components/input-config/bin/tycho-input-verify.sh --self-test
```
