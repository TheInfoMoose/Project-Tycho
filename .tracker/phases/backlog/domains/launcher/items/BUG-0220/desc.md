## Problem Description
In components/launcher/src/lib.rs (lines 593-595) and components/launcher/src/spotlight.rs (lines 261-263), terminal-wrapped launches unconditionally push -e instead of mirroring tycho-slot-launch terminal exec-flag resolution (wezterm start --, gnome-terminal/kgx --, TYCHO_TERMINAL_EXEC_FLAG stripped from child env). Pairs with BUG-0132.

## Reproduction Steps
1. Inspect `crates/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/launcher`
