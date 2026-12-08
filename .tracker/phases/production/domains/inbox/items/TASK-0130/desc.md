## Problem Description
Imported from roadmap step `STEP 4Q`: Scrub all 13 inherited TYCHO_* input env vars in SystemControlBackend::apply_input_config (BUG-0102) and harden tycho-control CLI slots set (<CMD> flag rejection, scoped -h/--help parsing) (BUG-0110)
- Step ID: `STEP 4Q`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/tycho-control/src/{bridge`
  - `main}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
