## Problem Description
Confirmed pre-release audit findings.

- `components/greeter/config/regreet.toml:8-9` ships barebones ReGreet config (no CSS/clock/layout styling) and exports `GDK_BACKEND = "wayland"`.
- `components/greeter/bin/tycho-greeter-session:187-193` falls back to scanning `"$XDG_RUNTIME_DIR"/wayland-*` when `tycho-session` is unavailable (partially mitigated by `PREEXISTING_SOCKETS` filter at `:127-135`). (Missing `greetd`/`regreet` package deps and `greeter` user are tracked under `desktop` packaging.)

## Reproduction Steps
1. Inspect `components/greeter`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/greeter`
