# Screen Locker & Idle Daemon (`lock-idle`)

## Scope
Wayland screen locker (`ext-session-lock-v1`) and idle/DPMS management daemon (`ext-idle-notify-v1`) integrated with `tycho-compositor` and `systemd-logind` (`components/lock-idle`, D4). Ships `bin/tycho-lock`, `bin/tycho-idle-daemon`, `bin/tycho-lock-idle-verify.sh`, `config/lock-idle.conf`, and `systemd/tycho-idle.service`.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`session-lock-idle`)
- **Used by:** `session-entry`, `power-session` (invokes lock)
