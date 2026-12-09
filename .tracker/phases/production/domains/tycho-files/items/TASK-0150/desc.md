## Problem Description
Phase 5A review F13 (components/tycho-files/src/tui.rs:1452-1606, components/osd/src/rust_ui.rs:957-1039): add regression assertions covering default relative '.' path resolution, ConfirmDelete target snapshot + modal mouse isolation, IndexWorker stale generation drop, post-draw Kitty resize dims, fixed-mount eject refusal, and full Media play-pause glyph rendering in render_osd_pill_argb8888.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
