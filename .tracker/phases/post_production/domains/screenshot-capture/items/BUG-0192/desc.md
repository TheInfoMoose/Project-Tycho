## Problem Description
Confirmed pre-release audit findings.

- `components/screenshot-capture/bin/tycho-capture:519-523` routes `screenshot window` (when `--geometry` omitted) to `run_selector` (`slurp` region drag) instead of querying compositor window geometry via IPC.
- `components/screenshot-capture/bin/tycho-capture:489,636` names output files with `$(date +%Y%m%d-%H%M%S)` without a collision guard, overwriting sub-second captures.
- Missing `Print` hotkey binding and notification toast integration.

## Reproduction Steps
1. Inspect `components/screenshot-capture`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/screenshot-capture`
