## Problem Description
Imported from roadmap step `STEP 2B`: Honor pre-commit xdg_toplevel.set_fullscreen/unset_fullscreen, convert resize_output to logical HiDPI coords with deduplicated configures + initial winit scale sync, and verify zwlr_layer_shell_v1 render order & Bottom/Background hit-testing (BUG-0021, BUG-0022, BUG-0025)
- Step ID: `STEP 2B`
- Command: `/boost`
- Roadmap order: 2
- Target files:
  - `components/tycho-compositor/{Cargo.toml`
  - `Cargo.lock}`
  - `components/tycho-compositor/src/{shell`
  - `state`
  - `main}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
