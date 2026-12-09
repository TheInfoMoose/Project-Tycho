## Problem Description
F2 (Phase 4C.1 review): components/bar/src/sni.rs:446-468 calls register_local_host(pid) before Builder::session()...build() without rolling back SniState::hosts on D-Bus failure, leaving is_host_registered() == true. Also line 513 comments 'Keep the owned D-Bus connection alive if the signal stream terminates.' right above drop(connection).

## Reproduction Steps
1. Inspect `crates/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/bar`
