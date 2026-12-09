## Problem Description
In components/greeter/bin/tycho-greeter-verify.sh:247-292 (test 5a), tycho-greeter-session backgrounds mock_cli_comp and immediately invokes mock_session_cli (wait-ready), which exits 1 without waiting for mock_cli_comp_pid_file. tycho-greeter-session's cleanup() trap can SIGTERM mock_cli_comp before it writes its PID file, causing flaky 'FAIL: mock-cli compositor did not record its PID' failures during scripts/verify-release.sh --check-scripts. Fix: wait in a bounded poll loop inside mock_session_cli until mock_cli_comp_pid_file is non-empty (or the --pid process exits) before returning exit 1.

## Reproduction Steps
1. Inspect `components/greeter`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/greeter`
