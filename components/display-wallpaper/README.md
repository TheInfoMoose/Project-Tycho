# Project-Tycho `display-wallpaper` Component

Multi-aspect HiDPI output profile templates (`32:9`, `21:9`, `16:9`/`16:10`) and zero-animation `wlr-layer-shell` background wallpaper daemon integration for `tycho-compositor` (`FEAT-0007`, `TASK-0011`).

## Architecture & Protocol Boundary

- **Background Layer Protocol:** `zwlr_layer_shell_v1` (`background` layer behind all windows), advertised by `tycho-compositor`.
- **Zero-Animation Policy:** Static solid-color or image rendering via `swaybg` (default slot) with instant snaps and zero transition animations.
- **Session Binding:** `tycho-wallpaper.service` binds to `tycho-session.target` (`PartOf=tycho-session.target`, `After=tycho-session.target`, `WantedBy=tycho-session.target`).
- **Output Profile Schema Alignment:** `config/outputs.toml` mirrors `tycho_compositor::output_config::OutputProfileConfig` directly (`connector`, `physical_px`, `refresh_mhz`, `scale`, optional `position`, `vrr` [`"off"` | `"on"` | `"fullscreen-only"`, default `"off"`], and `allow_tearing` [`bool`, default `false`]) across Project-Tycho's three aspect tiers:
  - `32:9` primary super-ultrawide (`5120x1440`)
  - `21:9` ultrawide (`3440x1440`)
  - `16:9` / `16:10` standard & laptop displays (`2560x1440`, `1920x1080`, HiDPI `2560x1600`)
  - **Live VRR & Tearing Toggling:** Per-output `vrr` and `allow_tearing` defaults loaded from `outputs.toml` can be toggled live at runtime via `tycho-compositor` Unix-socket IPC (`SetOutputVrr` and `SetOutputTearing`) and `tycho-control` (session-lock-gated).

## Install Paths

| Repo File | Target Install Path |
|---|---|
| `config/display-wallpaper.conf` | `/etc/tycho/display-wallpaper.conf` |
| `config/outputs.toml` | `/etc/tycho/outputs.toml` |
| `bin/tycho-wallpaper-daemon` | `/usr/bin/tycho-wallpaper-daemon` |
| `systemd/tycho-wallpaper.service` | `/usr/lib/systemd/user/tycho-wallpaper.service` |

## Configuration, Precedence & Slot Overrides

`tycho-wallpaper-daemon` parses `KEY=VALUE` lines safely as data (allowlisted keys only, no shell `eval` or `source`) with the following precedence (lowest to highest):

1. Built-in defaults (`TYCHO_WALLPAPER_BIN="swaybg"`, `TYCHO_WALLPAPER_OUTPUT="*"`, `TYCHO_WALLPAPER_MODE="fill"`, `TYCHO_WALLPAPER_COLOR="#1a1d24"`, `TYCHO_WALLPAPER_IMAGE=""`, `TYCHO_OUTPUT_PROFILES_FILE="/etc/tycho/outputs.toml"`)
2. `/etc/tycho/display-wallpaper.conf`
3. `${XDG_CONFIG_HOME:-~/.config}/tycho/display-wallpaper.conf` (or solely `$TYCHO_DISPLAY_WALLPAPER_CONFIG` when set)
4. Process environment variables

To swap the wallpaper client slot via `tycho-control` or user config, override `TYCHO_WALLPAPER_BIN` with any `swaybg`-compatible `wlr-layer-shell` background client. User output overrides live in `~/.config/tycho/outputs.toml` (or `tycho-control` `user.d/`).

## CLI Usage

```bash
# Preview resolved wallpaper argv and output profiles path without spawning
tycho-wallpaper-daemon --dry-run

# Launch the configured wlr-layer-shell background client (replaces process via exec)
tycho-wallpaper-daemon
```

## Offline Verification (`--self-test`)

Run the zero-Python offline self-test suite:

```bash
components/display-wallpaper/bin/tycho-display-wallpaper-verify.sh --self-test
```

This validates `display-wallpaper.conf`, `outputs.toml` (`32:9`, `21:9`, `16:9` and `OutputProfileConfig` fields), `tycho-wallpaper.service`, `bash -n` and zero-eval/zero-python hygiene, `--dry-run` solid-color and image modes, exit `2` on invalid settings/flags, exit `1` on missing image or binary in live mode, and live mock `swaybg` `exec` argv capture including image paths containing spaces.
