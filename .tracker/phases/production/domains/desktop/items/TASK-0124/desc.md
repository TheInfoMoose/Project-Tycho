## Problem Description
Imported from roadmap step `STEP 4K`: Fix OpenVPN inline-tag parser differential (ASCII-only whitespace trimming/tokenization, exact lowercase <tag>/</tag> matching, reject nested <...> inside opaque blocks) and block genkey, memstats, ifconfig-pool-persist in components/network/src/vpn.rs (BUG-0097)
- Step ID: `STEP 4K`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/network/src/vpn.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
