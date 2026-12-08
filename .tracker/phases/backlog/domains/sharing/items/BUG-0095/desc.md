## Problem Description
Phase 4A review F11 (components/sharing/src/firewall.rs:47-50,109-209): build_firewall_plan only emits Allow rules for currently enabled services and never generates DeleteAllow rules when a previously enabled service is disabled, leaving ports open in ufw. Fix: add stateful diff against active ufw rules/persisted state to emit DeleteAllow entries.

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
