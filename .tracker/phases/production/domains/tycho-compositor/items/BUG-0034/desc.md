## Problem Description
Phase 2 review Finding 6 (origin: coder). In state.rs:425-430,673-675,866-871,908-988,1336-1338: suppressing client pointer buttons via floating_drag.is_some() drops BTN_RIGHT release if BTN_RIGHT was pressed before Meta+BTN_LEFT drag started (stuck button), and leaks an orphan BTN_LEFT release if floating_drag is cancelled mid-drag by SwitchWorkspace, unmap_toplevel, or drag_floating_window error. Track suppressed_pointer_buttons: HashSet<u32> mirroring intercepted_keycodes.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
