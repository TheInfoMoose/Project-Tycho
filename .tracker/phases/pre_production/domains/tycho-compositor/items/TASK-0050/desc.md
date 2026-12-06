## Problem Description
STEP 1K spec gap: MUTATION_SPEC item 1 adds `wayland-protocols-wlr = { version = "0.3", features = ["client"] }` to `components/tycho-compositor/Cargo.toml` and FORBIDDEN_SCOPE explicitly permits updating `components/tycho-compositor/Cargo.lock`, but `ALLOWED_FILES` omits `components/tycho-compositor/Cargo.lock`, causing `phased:step_check` (`phased-step.sh check`) to fail on the Cargo-generated lockfile diff (+1 line for `wayland-protocols-wlr`). Location: `STEPPED_IMPLEMENTATION_PLAN.md:1097-1108`.
Lapse: L2 file outside ALLOWED_FILES
Kind: scope-lapse
Found during: STEP 1K (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
