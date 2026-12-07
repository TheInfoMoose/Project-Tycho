## Problem Description
Phase 3B review F9 (components/portals-polkit/bin/tycho-portals-verify.sh:92-141): all existing tests set TYCHO_POLKIT_AGENT explicitly; add mock-PATH coverage for resolve_standard_agent priority order and missing-agent exit 1.

## Reproduction Steps
1. Inspect `crates/portals-polkit`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/portals-polkit`
