## Problem Description
STEP 2A spec gap: POST_GATE sets `CARGO_NET_OFFLINE=true` and runs `cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --all-features`, but `CARGO_HOME=/workspace/target/orrery-cargo-home` is missing `bytemuck_derive v1.12.1` (required by `drm-kms` feature in `components/tycho-compositor/Cargo.lock:137-140`), causing exit 101 (`failed to download bytemuck_derive v1.12.1: attempting to make an HTTP request, but --offline was specified`). Default-feature fmt, clippy, and all 24 tests pass offline. Location: `components/tycho-compositor/Cargo.lock:137`.
Lapse: L4 other
Kind: scope-lapse
Found during: STEP 2A (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
