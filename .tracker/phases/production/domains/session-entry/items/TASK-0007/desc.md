## Problem Description
Implement Session Entry & Terminal (`session-entry`) component: side-by-side Wayland desktop session entry, systemd/D-Bus environment setup, `foot --server` daemon, and startup profile app launcher.

Features:
- `session_entry_f1`: Side-by-side `.desktop` Wayland session entry and `foot --server` startup
- `session_entry_f2`: Startup profile command launcher coordinating with compositor adapter

Rocket Factory component: `.rocket/components/session-entry.toml` (phase-2)

## Reproduction Steps
1. Inspect `components/session-entry`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/session-entry`
