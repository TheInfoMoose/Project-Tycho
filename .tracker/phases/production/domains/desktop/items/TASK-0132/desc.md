## Problem Description
Imported from roadmap step `STEP 4S`: Fix tycho-slot-launch to parse configured args = [...] & [slots.<id>.env] (BUG-0103) and layer user.d/*.toml -> user slots.toml -> /etc/tycho/ -> fallback (BUG-0104), with --self-test & README updates (closes FEAT-0022, TASK-0008)
- Step ID: `STEP 4S`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `components/tui-suite/{bin/tycho-slot-launch`
  - `bin/tycho-tui-suite-verify.sh`
  - `README.md}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
