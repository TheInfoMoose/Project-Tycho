## Problem Description
components/tycho-control/src/tui.rs:523-526 and 233-250: when snapshot.audio is None, row 1 tells the user 'Press Enter to retry mute or +/- to set volume', but pressing Enter on row 1 is blocked by the selected_row == 0 guard and points to 'row 0 (Volume)'. Fix: move the [Enter:retry mute +/-:vol] hint to degraded row 0 and update row 1 copy.

## Reproduction Steps
1. Inspect `crates/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-control`
