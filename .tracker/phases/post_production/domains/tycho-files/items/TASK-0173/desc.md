## Problem Description
Confirmed pre-release audit findings.

- `components/tycho-files/src/tui.rs:289,1341` `refresh_preview` calls `build_preview` synchronously on the UI thread (decoding images/thumbnails/PNG/base64 at `preview.rs:241-276` or reading archives at `preview.rs:439`).
- `components/tycho-files/src/tui.rs:384-512` omits `mkdir`/`touch`, archive extraction, sort direction toggle (`sort_descending` is config-only), manual refresh `R`, path jump, and `?` help overlay.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
