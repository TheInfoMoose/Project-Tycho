# `lock-idle` — Screen Locker & Idle/DPMS Daemon

Provides slot-configurable, race-free screen locking (`ext-session-lock-v1`) and idle/DPMS/suspend session management (`ext-idle-notify-v1` + `systemd-logind`) bound to `tycho-session.target`.

## Architecture & Protocol Wiring

- **`ext-session-lock-v1` (Screen Locker):** `tycho-lock` invokes the configured Wayland screen locker (default: `swaylock -f`) guarded by a non-blocking `flock(1)` lock on `${XDG_RUNTIME_DIR:-/tmp}/tycho-lock.lock`. Concurrent lock requests (for example, manual hotkey + `logind` `PrepareForSleep` firing simultaneously) exit `0` immediately instead of spawning duplicate lockers.
- **`ext-idle-notify-v1` (Idle & DPMS):** `tycho-idle-daemon` launches the configured idle daemon (default: `swayidle -w`) to drive idle lock, optional display power-off/resume hooks (`TYCHO_DPMS_OFF_CMD` / `TYCHO_DPMS_ON_CMD`), and system suspend (`systemctl suspend`).
- **`systemd-logind` (`PrepareForSleep` / `Lock`):** `swayidle -w` subscribes to `logind` D-Bus `Lock` and `PrepareForSleep` signals via its `lock` and `before-sleep` callbacks, invoking `TYCHO_LOCK_CMD` (default: `/usr/bin/tycho-lock`) before suspend or on explicit `loginctl lock-session`.
- **Session Target Binding:** `systemd/tycho-idle.service` binds with `PartOf=tycho-session.target`, `After=tycho-session.target`, and `WantedBy=tycho-session.target`.

## Files

| Path | Install Target | Purpose |
|---|---|---|
| `config/lock-idle.conf` | `/etc/tycho/lock-idle.conf` | Declarative defaults for locker, idle daemon, timeouts, and DPMS hooks |
| `bin/tycho-lock` | `/usr/bin/tycho-lock` | `flock`-guarded `ext-session-lock-v1` locker wrapper (`--dry-run`, `--help`) |
| `bin/tycho-idle-daemon` | `/usr/bin/tycho-idle-daemon` | `ext-idle-notify-v1` + `logind` idle/DPMS daemon wrapper (`--dry-run`, `--help`) |
| `systemd/tycho-idle.service` | `/usr/lib/systemd/user/tycho-idle.service` | User service bound to `tycho-session.target` |
| `bin/tycho-lock-idle-verify.sh` | *(repo / packaging test)* | Offline `--self-test` verifier |

## Configuration & Slot Overrides

Configuration is parsed safely as `KEY=VALUE` data (never `source`d or `eval`ed) with the following precedence (lowest to highest):

1. Built-in defaults
2. `/etc/tycho/lock-idle.conf`
3. `${XDG_CONFIG_HOME:-~/.config}/tycho/lock-idle.conf`
4. Process environment variables (`TYCHO_LOCK_BIN`, `TYCHO_LOCK_ARGS`, `TYCHO_IDLE_BIN`, `TYCHO_LOCK_CMD`, `TYCHO_LOCK_TIMEOUT_SECS`, `TYCHO_DPMS_TIMEOUT_SECS`, `TYCHO_SUSPEND_TIMEOUT_SECS`, `TYCHO_DPMS_OFF_CMD`, `TYCHO_DPMS_ON_CMD`)

For deterministic testing or explicit profile selection, set `TYCHO_LOCK_IDLE_CONFIG=/path/to/lock-idle.conf` to load only that file (process environment variables still take highest precedence).

### Swapping Slots

To substitute another `ext-session-lock-v1` locker or configure output DPMS hooks, override the relevant keys in `~/.config/tycho/lock-idle.conf`:

```ini
TYCHO_LOCK_BIN="gtklock"
TYCHO_LOCK_ARGS=""
TYCHO_DPMS_OFF_CMD="wlopm --off *"
TYCHO_DPMS_ON_CMD="wlopm --on *"
```

Setting any timeout (`TYCHO_LOCK_TIMEOUT_SECS`, `TYCHO_DPMS_TIMEOUT_SECS`, or `TYCHO_SUSPEND_TIMEOUT_SECS`) to `0` disables that idle stage. Non-numeric or negative timeout values fail fast with exit code `2`.

## Verification

Run the offline self-test suite (no live Wayland compositor or Python required):

```bash
components/lock-idle/bin/tycho-lock-idle-verify.sh --self-test
```
