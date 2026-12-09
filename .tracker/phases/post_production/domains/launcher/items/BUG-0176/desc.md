## Problem Description
Confirmed pre-release audit finding (with nuance).

- `components/launcher/src/ui.rs:162-171,913-963` Capture-phase controller intercepts `Up`/`Down` with `Propagation::Stop` to move list selection, blocking sidebar/footer button arrow navigation.
- `components/launcher/src/ui.rs:887-889,973-978` logs launch errors only to `stderr` with no visual UI feedback.
- `components/launcher/src/desktop.rs:240-292` ignores `TryExec=`, `.desktop` escape sequences, and `[Desktop Action]` sections.
- Missing `--dmenu` mode (needed by `clipboard`), `/etc/tycho/launcher.toml`, empty-state UI (`ui.rs:739-784,1196-1244`), bare `>` hint (`spotlight.rs:287-293`), frecency ranking, and `"control"` slot parity in `slots.toml` (nuance: Settings launch currently works via `LoadedSlots::default()` fallback at `lib.rs:139`). (Note: `/tmp/tycho-launcher.sock` fallback is already in BUG-0131.)

## Reproduction Steps
1. Inspect `components/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/launcher`
