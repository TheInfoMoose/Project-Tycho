# Desktop

## Scope
Umbrella architecture and `.rocket/` containment root (`docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`, `TUI_DESKTOP_SUMMARY.md`) for Project-Tycho (D1–D12), targeting `amd64` and `arm64` Linux standalone or declaratively consumed by `NovOS`:
- **Non-workspace isolation:** Every Rust component lives as a standalone package under `components/<id>/` with its own `Cargo.toml` and `Cargo.lock` (zero root `Cargo.toml`). `tycho-compositor` links pure-Rust `tycho-tiler` directly in-process; all other components communicate strictly over Wayland protocols, D-Bus, versioned IPC, or `tycho-control` slot contracts.
- **Core stack:** Custom `smithay` `tycho-compositor` (VRR + `wp-tearing-control-v1`, instant snaps, zero animations, D1/D3/D5/D9), decoupled `greetd` + `ReGreet` `greeter` (D4), gaming-tuned `PipeWire`/`WirePlumber` `audio-media` (D4/D9), GTK 4 first shell chrome (`bar` with built-in SNI tray, `launcher`, `notifications`, `osd`, `power-session`, D2/D4/D6), dual `tycho-control` UIs (`ratatui` Control Deck + GTK 4 settings, D6/D11), and replaceable `network`, `sharing`, `tui-suite`, and `tycho-files` components (D7/D8/D10/D11). CUPS printing and SANE scanning remain out of base DE scope; custom terminal and browser are queued post-stable (D12).

## Connections
- **Contains (24 child components):** `audio-media`, `bar`, `clipboard`, `desktop-compat`, `display-wallpaper`, `greeter`, `input-config`, `keyring-secrets`, `launcher`, `lock-idle`, `network`, `notifications`, `osd`, `portals-polkit`, `power-session`, `removable-media`, `screenshot-capture`, `session-entry`, `sharing`, `tui-suite`, `tycho-compositor`, `tycho-control`, `tycho-files`, `tycho-tiler`
