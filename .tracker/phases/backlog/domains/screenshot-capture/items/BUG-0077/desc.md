## Problem Description
In components/screenshot-capture/bin/tycho-capture:304,693-694, PID_FILE falls back to un-namespaced /tmp/tycho-capture-record.pid when XDG_RUNTIME_DIR is unset and writes via redirection after check_pid_file_safe. Scope /tmp fallback by UID and write atomically via mktemp + mv.

## Reproduction Steps
1. Inspect `crates/screenshot-capture`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/screenshot-capture`
