## Problem Description
Imported from roadmap step `STEP 3K`: Integrate lock-idle (lock-idle.conf, flock-guarded tycho-lock wrapper over ext-session-lock-v1, tycho-idle-daemon over ext-idle-notify-v1 + logind before-sleep/lock hooks, user service, and --self-test verifier) (FEAT-0012, TASK-0012)
- Step ID: `STEP 3K`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `components/lock-idle/{README.md`
  - `config/lock-idle.conf`
  - `systemd/tycho-idle.service`
  - `bin/tycho-lock`
  - `bin/tycho-idle-daemon`
  - `bin/tycho-lock-idle-verify.sh}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
