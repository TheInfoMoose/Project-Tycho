## Problem Description
Confirmed pre-release audit findings (with nuance).

- 16/24 functional `.rocket/components/*.toml` retain `flags = ["placeholder"]` despite implementation.
- `.tracker/project.toml` `[[components.registry]]` omits `network`, `sharing`, `tycho-files`, and `scripts/verify-release.sh` (`:425-429`).
- `STEPPED_IMPLEMENTATION_PLAN.md:33-38` and `.orrery/phase.toml:5-11` still list `STEP 5S`/`[USER] 5T` as `Up Next` post-`v1.0.0-rc1` tag (`aab0a13`).
- `README.md:14-18` presents v1.0 components without noting unwired runtime gaps or missing live hardware baselines. (Nuance: `TUI_DESKTOP_SUMMARY.md:32-70` retains retired names in body, but lines 1-3 explicitly mark it superseded/historical.)

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
