## Problem Description
Phase 0 review F5 (origin: coder). scripts/measure-baseline.sh:22-26,133-143,164 returns 0 on missing MemTotal/MemAvailable (reporting 0 MiB or 100% RAM used) and prints '- **VRAM Used:** N/A MiB' when VRAM is N/A. Fix: fail non-zero on missing MemTotal/MemAvailable and omit ' MiB' for N/A.

## Reproduction Steps
1. Inspect `crates/desktop`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/desktop`
