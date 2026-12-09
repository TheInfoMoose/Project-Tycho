## Problem Description
Phase 5A.1 review F5 (new defect, plan): sync_preview_to_layout skips refreshing when inner cols==0 || rows==0 (terminal height <= 4, width >= 48), leaving an old kitty_sequence intact while sync_kitty_preview (components/tycho-files/src/tui.rs:1382-1404) only checks preview_rect.is_some(). Guard sync_kitty_preview on preview_rect.width > 2 && preview_rect.height > 2.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
