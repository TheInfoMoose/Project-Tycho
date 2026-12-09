# Networking & Bluetooth (`network`)

## Scope
Replaceable networking and Bluetooth backend (`components/network`, D7, D11) defaulting to Debian `systemd-networkd` + `iwd` behind a swappable `NetworkBackend` trait. Supports WireGuard (`.conf`) and OpenVPN (`.ovpn`) manual entry or config-file upload via the minimal Polkit helper `tycho-network-helper` (`polkit/org.tycho.network.policy`), paired with `tycho-network-ctl` and `bluetui` (`bluez`) for Bluetooth.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `portals-polkit` (`polkit-helper`)
- **Configured by:** `tycho-control` (`network-settings`)
- **Invoked by:** `bar` (`quick-network`)
