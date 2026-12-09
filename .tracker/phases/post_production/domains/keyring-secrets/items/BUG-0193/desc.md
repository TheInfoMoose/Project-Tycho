## Problem Description
Confirmed pre-release audit finding (with nuance).

- `components/keyring-secrets/systemd/tycho-keyring.service:7-9` is `Type=oneshot` with no `Restart=`, while `bin/tycho-keyring-init:241,248,254,277` spawns unsupervised background keyring/ssh-agent daemons.
- Nuance: `oo7-daemon` (`:176`) is non-default (`gnome-keyring` is default at `:77`) and env-overrideable via `TYCHO_OO7_BIN`; `/etc/pam.d/swaylock` (`pam/tycho-keyring-handoff.conf:11`) is a fallback comment.

## Reproduction Steps
1. Inspect `components/keyring-secrets`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/keyring-secrets`
