# Project-Tycho `clipboard` Component

Wayland clipboard persistence and slot-configurable history picker integration for `tycho-compositor` over `wlr-data-control-v1` / `ext-data-control-v1` (`FEAT-0003`, `TASK-0010`).

## Architecture & Protocol Boundary

- **Protocols:** `zwlr_data_control_manager_v1` (`wlr-data-control-v1`) / `ext-data-control-v1` advertised by `tycho-compositor`.
- **Persistence backend:** `wl-clipboard` (`wl-paste`, `wl-copy`) + `cliphist`.
- **Session binding:** `tycho-clipboard.service` binds to `tycho-session.target` (`PartOf=tycho-session.target`, `After=tycho-session.target`, `WantedBy=tycho-session.target`).
- **Watcher lifecycle:** `tycho-clipboard-daemon` runs a text watcher (`wl-paste --type text --watch cliphist -max-items <N> store`) and, when `TYCHO_CLIPBOARD_WATCH_IMAGES=1`, an image watcher (`--type image`), trapping `INT`, `TERM`, and `EXIT` to terminate and reap every child watcher PID cleanly.

## Install Paths

| Repo File | Target Install Path |
|---|---|
| `config/clipboard.conf` | `/etc/tycho/clipboard.conf` |
| `bin/tycho-clipboard-daemon` | `/usr/bin/tycho-clipboard-daemon` |
| `bin/tycho-clipboard-ctl` | `/usr/bin/tycho-clipboard-ctl` |
| `systemd/tycho-clipboard.service` | `/usr/lib/systemd/user/tycho-clipboard.service` |

## Configuration & Precedence

`tycho-clipboard-daemon` and `tycho-clipboard-ctl` parse `KEY=VALUE` lines safely as data (no shell `eval` or `source`) with the following precedence (lowest to highest):

1. Built-in defaults (`wl-paste`, `wl-copy`, `cliphist`, `MAX_ITEMS=200`, `WATCH_IMAGES=1`, `PICKER_CMD=""`)
2. `/etc/tycho/clipboard.conf`
3. `${XDG_CONFIG_HOME:-~/.config}/tycho/clipboard.conf` (or solely `$TYCHO_CLIPBOARD_CONFIG` when set)
4. Process environment variables

### Picker Slot Configuration

`TYCHO_CLIPBOARD_PICKER_CMD` configures any dmenu-compatible picker command (for example, the Phase 4 `launcher` slot or `fuzzel --dmenu`). When left empty, `tycho-clipboard-ctl pick` exits `1` with a diagnostic naming `TYCHO_CLIPBOARD_PICKER_CMD`. Cancelling the picker (empty stdout) exits `0` without overwriting the current clipboard.

## CLI Usage

```bash
# Preview watcher commands without spawning
tycho-clipboard-daemon --dry-run

# List stored clipboard history
tycho-clipboard-ctl list

# Preview or invoke the configured picker pipeline
tycho-clipboard-ctl pick --dry-run
tycho-clipboard-ctl pick

# Decode a specific history entry/ID into the Wayland clipboard
tycho-clipboard-ctl copy-id "<LINE_OR_ID>"

# Wipe clipboard history and clear the active Wayland clipboard
tycho-clipboard-ctl clear
```

## Offline Verification (`--self-test`)

Run the zero-Python offline self-test suite:

```bash
components/clipboard/bin/tycho-clipboard-verify.sh --self-test
```

This verifies `clipboard.conf`, `tycho-clipboard.service`, `bash -n` and executable bits on all scripts, `tycho-clipboard-daemon --dry-run` and live mock `SIGTERM` child teardown (zero leaked child PIDs), and `tycho-clipboard-ctl` `list`, `pick`, `copy-id`, and `clear` flows.
