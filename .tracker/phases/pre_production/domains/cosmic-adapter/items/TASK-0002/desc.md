## Problem Description
Implement Cosmic-Comp Adapter (`cosmic-adapter`) component: Phase 2 compositor adapter integrating `tycho-tiler` with `cosmic-comp` without maintaining a full compositor fork.

Features:
- `cosmic_adapter_f1`: `cosmic-comp` layout integration driven by `tycho-tiler`
- `cosmic_adapter_f2`: Move animation sequencing, workspace overflow, and startup profile matching

Rocket Factory component: `.rocket/components/cosmic-adapter.toml` (phase-2)

## Reproduction Steps
1. Inspect `components/cosmic-adapter`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/cosmic-adapter`
