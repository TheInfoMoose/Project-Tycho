## Problem Description
components/network/src/backend.rs:423-449: when no wlan is connected, snapshot() falls back to wlan_candidates.first() even if iwctl failed on wlan_candidates[0] and succeeded on wlan_candidates[1]; also partition groups routable and carrier into one tier so an earlier carrier-only wlan beats a later routable wlan. Track first_valid_iwd_iface and order routable before carrier.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
