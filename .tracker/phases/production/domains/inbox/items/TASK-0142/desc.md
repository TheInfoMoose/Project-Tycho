## Problem Description
Imported from roadmap step `STEP 4AC`: Harden components/osd: add bounded exponential reconnect backoff on compositor IPC EOF/write/read/frame errors (BUG-0119) and add binary CLI parser tests + --send/--once conflict rejection (BUG-0128) (closes FEAT-0014)
- Step ID: `STEP 4AC`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `components/osd/src/{ui`
  - `main}.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
