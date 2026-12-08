## Problem Description
Phase 4A review F7 (components/network/src/backend.rs:365-445): snapshot() aborts entirely if iwd is stopped/unmanaged/rfkill-off or if bluetoothctl/bluetoothd is missing/inactive with an error other than 'no default controller', breaking bar and tycho-control status polling; also checks only the first wlan link, missing secondary USB Wi-Fi adapters. Fix: degrade non-fatal Wi-Fi/Bluetooth query errors and inspect all wlan links.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
