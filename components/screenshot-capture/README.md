# Project-Tycho `screenshot-capture` Component

Standalone Wayland screenshot and screen-recording CLI (`tycho-capture`) and declarative configuration for `tycho-compositor` (`FEAT-0019`, `TASK-0016`).

## Architecture & Protocol Boundary

- **Screenshot & capture protocol:** `zwlr_screencopy_manager_v1` (and future `ext-image-copy-capture-v1` clients) advertised by `tycho-compositor`.
- **Default capture stack (slot-swappable):**
  - `grim` (`TYCHO_SCREENSHOT_BIN`) for full-screen, region, output, and window image capture.
  - `slurp` (`TYCHO_REGION_SELECTOR_BIN`) for interactive region/window geometry selection (`<X,Y WxH>`).
  - `wl-copy` (`TYCHO_WL_COPY_BIN`) from the `clipboard` component for immediate Wayland clipboard handoff (`--type image/<format>`).
  - `wf-recorder` (`TYCHO_RECORDER_BIN`) for PipeWire-compatible screen recording with optional PipeWire audio source selection (`--audio` / `--audio=<device>`).
- **Recording state:** Active recording metadata (`PID` and `OUTPUT`) is tracked in `${XDG_RUNTIME_DIR:-/tmp}/tycho-capture-record.pid`. Symlinks and non-regular files at the PID path are refused, stale PID files are cleaned automatically, and `record stop` terminates the recorder cleanly via `SIGINT`.

## Install Paths

| Repo File | Target Install Path |
|---|---|
| `config/screenshot-capture.conf` | `/etc/tycho/screenshot-capture.conf` |
| `bin/tycho-capture` | `/usr/bin/tycho-capture` |

## Configuration & Precedence

`tycho-capture` parses allowlisted `KEY="VALUE"` settings as data (zero shell evaluation, zero Python) with the following precedence (lowest to highest):

1. Built-in defaults (`grim`, `slurp`, `wl-copy`, `wf-recorder`, `png`, clipboard copy enabled, audio off, `mp4`)
2. `/etc/tycho/screenshot-capture.conf`
3. `${XDG_CONFIG_HOME:-~/.config}/tycho/screenshot-capture.conf` (or solely `$TYCHO_SCREENSHOT_CONFIG` when set)
4. Process environment variables

### Slot Swappability

Every capture backend binary is configurable via `screenshot-capture.conf` or environment overrides (`TYCHO_SCREENSHOT_BIN`, `TYCHO_REGION_SELECTOR_BIN`, `TYCHO_WL_COPY_BIN`, `TYCHO_RECORDER_BIN`). Output directories default at runtime to `${XDG_PICTURES_DIR:-${HOME}/Pictures}/Screenshots` and `${XDG_VIDEOS_DIR:-${HOME}/Videos}/Recordings` when left empty.

## CLI Usage

```bash
# Full-screen screenshot (saved + copied to clipboard by default)
tycho-capture screenshot full

# Interactive region or window screenshot, or explicit geometry
tycho-capture screenshot region --both
tycho-capture screenshot window --geometry "100,120 1280x720" --save
tycho-capture screenshot output DP-1 --clipboard --format png

# Preview screenshot command without creating files or spawning binaries
tycho-capture screenshot full --dry-run

# Screen recording lifecycle (PipeWire-compatible)
tycho-capture record start --output-name DP-1 --audio
tycho-capture record status
tycho-capture record stop

# Preview recording commands without touching PID state
tycho-capture record start --dry-run
tycho-capture record stop --dry-run
```

## Offline Verification (`--self-test`)

Run the offline verification suite:

```bash
components/screenshot-capture/bin/tycho-capture-verify.sh --self-test
```

This checks required files and executable permissions, `screenshot-capture.conf` defaults, `bash -n` syntax, zero-`eval`/zero-`python` compliance, `--dry-run` output for screenshot and recording flows, exit `2` validation on invalid inputs, mock live `grim` + `slurp` + `wl-copy` capture and clipboard handoff, selector failure propagation, and mock live `wf-recorder` start/status/double-start/stop/stale-PID/symlink checks.
