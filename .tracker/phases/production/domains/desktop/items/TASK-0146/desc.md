## Problem Description
Imported from roadmap step `STEP 5C`: Switch default file_manager slot from temporary yazi to tycho-files across tycho-control, tui-suite, and launcher while preserving slots.toml/user.d/ user overrides (D10)
- Step ID: `STEP 5C`
- Command: `/goal`
- Roadmap order: 3
- Target files:
  - `components/tycho-control/{src/slots.rs`
  - `README.md}`
  - `components/tui-suite/{config/slots.toml`
  - `bin/tycho-tui-suite-verify.sh`
  - `README.md}`
  - `components/launcher/src/{lib`
  - `spotlight}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
