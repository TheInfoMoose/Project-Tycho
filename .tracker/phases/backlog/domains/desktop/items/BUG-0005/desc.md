## Problem Description
Phase 0 review F6 (origin: coder). scripts/measure-baseline.sh:100-111,149,329 pipes sort -k1,1nr into head -n 10 under pipefail (PIPESTATUS=0 0 141 0 0 on >4000-line ps output; masked today only by command-substitution errexit clearing). Fix: cap at NR <= 10 inside awk while draining stdin.

## Reproduction Steps
1. Inspect `crates/desktop`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/desktop`
