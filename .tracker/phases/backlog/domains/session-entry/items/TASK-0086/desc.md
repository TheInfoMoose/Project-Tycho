## Problem Description
components/session-entry/src/main.rs:122-533 has zero unit tests (parse_args_from and CLI subcommands untested), and components/greeter/bin/tycho-greeter-verify.sh:152 hardcodes TYCHO_GREETER_SESSION_CLI=/nonexistent/tycho-session so the primary wait-ready IPC discovery branch is never tested. Add CLI arg-parsing unit tests in session-entry/src/main.rs and a mock wait-ready case in tycho-greeter-verify.sh.

## Reproduction Steps
1. Inspect `crates/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/session-entry`
