# Control Deck & Slot Registry (`tycho-control`)

## Scope
Standalone Rust component (`tycho-control` in `components/tycho-control`, D2, D6, D11) owning the declarative slot registry (`bar`, `launcher`, `notifications`, `osd`, `greeter`, `display-wallpaper`, `tui-suite`, `tycho-files`), a `user.d/`-preserving TOML config compiler, and **dual** settings UIs: the `ratatui` Control Deck TUI and the GTK 4 settings UI (ported from `sway-settings` with zero animations). Exposes Display/VRR, Audio, Power Profiles, Input, Network/VPN/Bluetooth, Sharing/SMB/Firewall, and Slot configuration with keyboard and mouse parity.

## Connections
- **Contained by:** `desktop`
- **Consumed by:** `session-entry` (`slot-config`)
- **Data flow to:** `tycho-compositor` (`compositor-ipc`), `tui-suite` (`slot-contract`), `bar` (`slot-contract`), `launcher` (`slot-contract`), `notifications` (`slot-contract`), `osd` (`slot-contract`), `display-wallpaper` (`slot-contract`), `input-config` (`slot-contract`), `network` (`network-settings`), `sharing` (`sharing-settings`), `tycho-files` (`slot-contract`)
