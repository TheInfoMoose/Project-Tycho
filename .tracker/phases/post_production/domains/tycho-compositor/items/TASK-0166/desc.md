## Problem Description
Confirmed pre-release audit finding.

- `components/tycho-compositor/src/main.rs:505-518` returns `Vec::new()` when `--outputs-config` is omitted (never auto-loads `/etc/tycho/outputs.toml`).
- `components/tycho-compositor/src/state.rs:262-267` & `drm_backend.rs:804-889,1058` manage only a single `Output` (`"tycho-0"`) and discard `arrange_outputs()` (`drm_backend.rs:686`).
- Zero implementations of DPMS (`zwlr_output_power_management_v1`), `zwp_text_input_v3` (IME), or `zwlr_output_manager_v1` (`wlr-output-management`).

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
