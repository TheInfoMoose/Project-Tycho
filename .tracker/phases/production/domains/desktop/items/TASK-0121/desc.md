## Problem Description
Imported from roadmap step `STEP 4H`: Make SystemdIwdBackend::snapshot() iterate all wlan links (preferring connected / routable / carrier interface) and degrade non-fatal Wi-Fi (iwd) and Bluetooth (bluetoothctl/bluetoothd) failures to active_ssid: None / offline BluetoothStatus (BUG-0090)
- Step ID: `STEP 4H`
- Command: `/goal`
- Roadmap order: 3
- Target files:
  - `components/network/src/backend.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
