## Problem Description
Phase 1 Review Finding F14 (`README.md:27`).

`README.md:27` contains a pre-existing hardcoded local filesystem path (`rktb --path /srv/devshare/Project-Tycho audit --strict`) while `AGENTS.md` uses `.`.

Fix sketch: Replace `/srv/devshare/Project-Tycho` with `.` in `README.md:27`. Blast radius: `README.md`.

## Reproduction Steps
1. Inspect `crates/desktop`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/desktop`
