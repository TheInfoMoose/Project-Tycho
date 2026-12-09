## Problem Description
Confirmed pre-release audit findings.

- `components/lock-idle/config/lock-idle.conf:16` passes only `-f` to `swaylock` with no dark theme config (stock white screen on lock).
- `components/lock-idle/config/lock-idle.conf:29-30` and `bin/tycho-idle-daemon:70-71` leave `TYCHO_DPMS_OFF_CMD=""` and `TYCHO_DPMS_ON_CMD=""` (screen never sleeps; depends on compositor `zwlr_output_power_management_v1`).
- No `Meta+L` lock hotkey is wired. (Note: `/tmp/tycho-lock.lock` fallback is already tracked in BUG-0064.)

## Reproduction Steps
1. Inspect `components/lock-idle`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/lock-idle`
