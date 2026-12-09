## Problem Description
Confirmed pre-release audit finding (with nuance).

- `components/tycho-compositor/src/state.rs:302` hardcodes `seat.add_keyboard(Default::default(), 200, 25)` ignoring `TYCHO_KB_*` repeat delay/rate and runtime `input-config` updates. (Nuance: `XkbConfig::default()` does inherit `XKB_DEFAULT_*` env vars via `xkbcommon` at startup if already exported, but runtime IPC reload is absent.)
- `components/tycho-compositor/src/drm_backend.rs:995-1000,1522` never configures `libinput` devices (`TYCHO_POINTER_*` / `TYCHO_TOUCHPAD_*` natural scroll, mouse acceleration, tap-to-click are completely inert).

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
