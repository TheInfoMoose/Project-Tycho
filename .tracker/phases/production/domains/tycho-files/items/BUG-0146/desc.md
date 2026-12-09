## Problem Description
Phase 5A review F5 (components/tycho-files/src/tui.rs:153,217-226,1259-1262): FilesApp::new encodes Kitty previews at fallback 36x18 before first draw, and Event::Resize calls refresh_preview() before terminal.draw updates last_regions.preview. Track last_preview_dims and refresh image previews after draw whenever preview rect dimensions change.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
