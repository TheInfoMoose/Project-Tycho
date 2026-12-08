## Problem Description
Phase 4A review F12 (components/network/Cargo.toml:22): toml = '0.8' (and transitive toml_edit crates in Cargo.lock) is declared as a direct dependency but never used anywhere in components/network/src/. Fix: remove toml from Cargo.toml and refresh Cargo.lock offline.

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
