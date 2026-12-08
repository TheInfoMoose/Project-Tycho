# `network` — Networking & Bluetooth

Replaceable networking and Bluetooth backend for Project-Tycho (`D7`, `docs/DE_ARCHITECTURE.md`).

- **Target Phase:** Phase 4A (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/network/` (zero root Cargo workspace; owns an independent `Cargo.toml` and `Cargo.lock` once implemented; interacts with `tycho-control`, `bar`, and `portals-polkit` strictly via D-Bus, systemd units, and Polkit helper contracts).

## Responsibilities

- Provide a swappable `NetworkBackend` trait defaulting to Debian's `systemd-networkd` + `iwd` stack.
- Support WireGuard (`.conf` via `wg-quick@`) and OpenVPN (`.ovpn` via `openvpn-client@`) via manual entry or config-file upload through a minimal Polkit helper.
- Integrate `bluetui` (`bluez`) for Bluetooth device pairing and management.
- Expose full configuration and status to both `tycho-control` UIs (`ratatui` Control Deck and GTK 4 settings app) with quick access from `bar`.

## Out of Scope

- **No Compositor Coupling:** Must not link against `tycho-compositor` or `tycho-tiler`.
- **No Printing / Scanning:** CUPS printing and SANE scanning remain explicitly out of base DE scope.
- **No Hardcoded Vendor Network Daemons:** Alternative backends (e.g., NetworkManager) remain swappable through the `NetworkBackend` boundary without changing UI consumers.
