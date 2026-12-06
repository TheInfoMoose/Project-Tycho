## Problem Description
STEP 2B spec gap: POST_GATE runs `CARGO_NET_OFFLINE=true` with `cargo clippy --workspace --all-targets --all-features -- -D warnings` and `cargo test --workspace --all-features`, vs the offline sandbox `CARGO_HOME=/workspace/target/orrery-cargo-home` is missing `bytemuck_derive v1.12.1` (required by the `drm-kms` feature and already locked in `components/tycho-compositor/Cargo.lock`). Location: `components/tycho-compositor/Cargo.lock:138`.
Lapse: L4 other (offline Cargo cache missing locked `--all-features` dependency `bytemuck_derive v1.12.1`)
Kind: scope-lapse
Found during: STEP 2B (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
