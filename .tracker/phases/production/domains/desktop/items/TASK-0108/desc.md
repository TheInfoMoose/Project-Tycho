## Problem Description
Imported from roadmap step `STEP 3AB`: Fix session-entry is_process_alive EPERM handling under Linux /proc hidepid=2 (BUG-0076), preserve PID file & exit 1 in screenshot-capture record stop when recorder survives SIGINT timeout (BUG-0073), and allow :/+ in removable-media validate_block_dev for /dev/disk/by-id/ & /dev/disk/by-path/ (BUG-0074)
- Step ID: `STEP 3AB`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/session-entry/src/ipc.rs`
  - `components/screenshot-capture/bin/{tycho-capture`
  - `tycho-capture-verify.sh}`
  - `components/removable-media/bin/{tycho-removable-media-ctl`
  - `tycho-removable-media-verify.sh}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
