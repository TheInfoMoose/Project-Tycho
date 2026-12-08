## Problem Description
In components/screenshot-capture/bin/tycho-capture:736-749, cmd_record_stop deletes PID_FILE, prints stopped=1, and exits 0 after 3s even if STATE_PID is still running (orphaning wf-recorder and breaking record status and double-start protection). Re-check kill -0 after the wait loop, keep PID_FILE and exit 1 on stderr if still alive, and add a stubborn-recorder test in tycho-capture-verify.sh.

## Reproduction Steps
1. Inspect `components/screenshot-capture`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/screenshot-capture`
