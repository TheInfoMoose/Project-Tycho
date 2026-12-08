## Problem Description
components/tycho-compositor/src/state.rs:2020-2060 (with :641-664, drm_backend.rs:1541-1543) — poll_ipc() updates self.output_display.tearing_active silently before update_output_hardware_caps() compares prev, suppressing IpcEvent::OutputsChanged broadcasts when tearing_active toggles via wp_tearing_control_v1 commit, fullscreen toggle, or session lock/unlock. Broadcast OutputsChanged when tearing_active changes (deduplicated with policy changes) and add a subscriber test.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
