## Problem Description
Imported from roadmap step `STEP 5S`: Fix BUG-0163: eliminate mock_cli_comp startup/SIGTERM PID-recording race in components/greeter/bin/tycho-greeter-verify.sh test 5a via atomic PID write + pre-write startup-delay regression guard and bounded mock_session_cli poll loop until $mock_cli_comp_pid_file is non-empty (or --pid exits)
- Step ID: `STEP 5S`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/greeter/bin/tycho-greeter-verify.sh`

## Reproduction Steps
1. Inspect `components/greeter`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/greeter`
