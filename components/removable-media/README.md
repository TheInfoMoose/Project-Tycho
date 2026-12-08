# `removable-media` — Headless Removable Media Automount & Safe Ejection

`removable-media` (`FEAT-0018`, `TASK-0021`) provides headless `udisks2` + Polkit USB and external drive automounting and safe mount/unmount/eject CLI tooling for Project-Tycho.

## Architecture

- **Automount daemon:** `udiskie` launched headless via `tycho-removable-media-daemon` with `--automount --notify --no-tray --no-file-manager` by default (slot-swappable via `TYCHO_AUTOMOUNT_BIN`).
- **Polkit integration:** `tycho-removable-media.service` orders itself after `tycho-polkit-agent.service` so interactive privilege prompts (when required by Polkit rules) are handled cleanly by `portals-polkit`.
- **Mount layout for `tycho-files` and `bar`:** `udisks2` mounts removable volumes under `/run/media/<user>/<label>` (`TYCHO_MOUNT_ROOT="/run/media"`). `tycho-files` (`file_manager` slot) and `bar` consume this mount root and call `tycho-removable-media-ctl` for explicit user-driven mount, unmount, and safe ejection.

## Install Paths

| Repo Path | Target Install Path |
|---|---|
| `components/removable-media/config/removable-media.conf` | `/etc/tycho/removable-media.conf` |
| `components/removable-media/systemd/tycho-removable-media.service` | `/usr/lib/systemd/user/tycho-removable-media.service` |
| `components/removable-media/bin/tycho-removable-media-daemon` | `/usr/bin/tycho-removable-media-daemon` |
| `components/removable-media/bin/tycho-removable-media-ctl` | `/usr/bin/tycho-removable-media-ctl` |

User overrides are read from `${XDG_CONFIG_HOME:-~/.config}/tycho/removable-media.conf` (or solely from `$TYCHO_REMOVABLE_MEDIA_CONFIG` when set), with process environment variables taking highest precedence.

## CLI Usage (`tycho-removable-media-ctl`)

```bash
tycho-removable-media-ctl list [--dry-run]
tycho-removable-media-ctl mount /dev/sdb1 [--no-user-interaction] [--dry-run]
tycho-removable-media-ctl unmount /dev/sdb1 [--no-user-interaction] [--dry-run]
tycho-removable-media-ctl eject /dev/sdb1 [--no-user-interaction] [--dry-run]
```

- Block device paths are strictly validated (`^/dev/[A-Za-z0-9._/-]+$`, rejecting `..`).
- `eject` runs `udisksctl unmount` first and invokes `udisksctl power-off` **only** if `unmount` exits `0`. If the volume is busy, `eject` immediately propagates the non-zero exit code without powering off the device.

## Offline Verification

Run the offline self-test suite (no live `udisks2` daemon or hardware required):

```bash
components/removable-media/bin/tycho-removable-media-verify.sh --self-test
```
