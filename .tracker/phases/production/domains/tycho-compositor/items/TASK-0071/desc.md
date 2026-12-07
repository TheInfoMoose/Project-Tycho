## Problem Description
STEP 2M spec gap: STEP 2M requires `xwayland = ["smithay/xwayland"]` and strictly offline resolution (`CARGO_NET_OFFLINE=true` in `[MUTATION_SPEC]` and `[POST_GATE]`) with no dependencies added outside the cached registry, but `smithay 0.7.0`'s `xwayland` feature depends on optional crates `encoding_rs = "0.8.33"` and `scopeguard = "1.1.0"` which are missing from `CARGO_HOME` (`/workspace/target/orrery-cargo-home/registry/cache/`). Running `CARGO_NET_OFFLINE=true cargo check --features xwayland` fails immediately with `error: no matching package named 'encoding_rs' found`. Location: `components/tycho-compositor/Cargo.toml:7-11`.
Lapse: L4 other (offline Cargo registry cache missing `encoding_rs` and `scopeguard` required by `smithay/xwayland`)
Kind: scope-lapse
Found during: STEP 2M (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
