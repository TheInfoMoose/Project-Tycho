## Problem Description
Phase 0 review F1 (origin: plan). docs/baselines/phase0-ram-vram.md:46-54 puts Section 3 (Raw Captures) before Section 4 (Takeaways & Budget Thresholds), while scripts/measure-baseline.sh:331-332 appends to EOF (>>). Fix: reorder Raw Captures as the final section or insert captures under Section 3 before Section 4.

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
