## Problem Description
Phase 5A review F1 (components/tycho-files/src/main.rs:29, fs_core.rs:208-211, tui.rs:339-345): CliArgs::default().path is '.' and never resolved against current_dir(), so Path::parent() is Some(""), Parent pane displays (root), and h/Left does nothing. Resolve starting path to an absolute path before indexing and running TUI.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
