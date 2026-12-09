# Input & Keymap Configuration (`input-config`)

## Scope
Declarative keyboard layout (XKB), repeat rate, `libinput` pointer acceleration/sensitivity, and optional `fcitx5` IME configuration compiled by `tycho-control` and applied via `tycho-compositor` IPC (`components/input-config`, D4, D11). Ships `bin/tycho-input-apply`, `bin/tycho-input-verify.sh`, `config/input.conf`, and `systemd/tycho-input.service`.

## Connections
- **Contained by:** `desktop`
- **Configured by:** `tycho-control` (`slot-contract`)
- **Data flow to:** `tycho-compositor` (`input-ipc`)
