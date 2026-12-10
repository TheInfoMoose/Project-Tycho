## Problem Description
Imported from roadmap step `STEP 5AK`: Align tui-suite config/slots.toml to all 17 canonical tycho-control default slots (fixing bar "Apps" exit 2 and wiring D14 network_tui) and make --in-terminal exec flag configurable (--terminal-exec-flag, TYCHO_TERMINAL_EXEC_FLAG, terminal-basename inference) (BUG-0166)
- Step ID: `STEP 5AK`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/tui-suite/{config/slots.toml`
  - `bin/tycho-slot-launch`
  - `bin/tycho-tui-suite-verify.sh`
  - `README.md}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
