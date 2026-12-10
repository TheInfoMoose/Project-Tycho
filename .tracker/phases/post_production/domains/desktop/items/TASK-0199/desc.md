## Problem Description
Imported from roadmap step `STEP 5AN`: Harden launcher .desktop parser (TryExec, escape unescaping, [Desktop Action]), add Spotlight bare > hint & FrecencyStore ranking, ship config/launcher.toml + /etc/tycho/launcher.toml auto-load, and add pure-Rust filter_dmenu_items (BUG-0176)
- Step ID: `STEP 5AN`
- Command: `/boost`
- Roadmap order: 5
- Target files:
  - `components/launcher/{src/desktop.rs`
  - `src/spotlight.rs`
  - `src/lib.rs`
  - `config/launcher.toml}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
