## Problem Description
Confirmed pre-release audit findings.

- `scripts/measure-baseline.sh:252` uses `trap 'rm -rf "$tmp_dir"' RETURN` under `set -euo pipefail` (`:2`), leaking `$tmp_dir` on early error exit. (Note: `cosmic-workspac` 15-char truncation is already tracked in BUG-0006.)
- `scripts/phased-step.sh:927,1126` invokes bare `neb` without `~/.local/bin/neb` fallback.

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
