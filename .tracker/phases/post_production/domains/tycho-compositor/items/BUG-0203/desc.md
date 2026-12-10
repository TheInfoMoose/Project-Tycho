## Problem Description
In components/tycho-compositor/src/drm_backend.rs:2412-2420,2518, render_and_queue_flips() skips every OutputPowerMode::Off scanout (and empty scanouts), and confirm_pending_session_lock() is only invoked after a queued page flip. When all displays are DPMS-Off via zwlr_output_power_v1 (or 0 outputs are connected) and a screen locker calls ext_session_lock_manager_v1.lock(), ext_session_lock_v1.locked is never emitted, stalling lock/suspend handshakes. Also ensure multi-output On scanouts have all queued a locked frame before confirming.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
