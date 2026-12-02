## Problem Description
Research task for Desktop (`desktop`): investigate how per-tile scaling (`desktop_f1`: `scalable-tiles`) should work given that `foot` likely lacks runtime IPC font resizing (`TUI_DESKTOP_SUMMARY.md` §7), e.g., compositor surface scaling, separate `footclient` profiles, or dropping per-tile font scaling.

Rocket Factory component: `.rocket/components/desktop.toml`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
