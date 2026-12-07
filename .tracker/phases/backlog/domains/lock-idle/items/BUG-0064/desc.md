## Problem Description
Phase 3B review F8 (components/lock-idle/bin/tycho-lock:123-126,141-147): IFS read -a breaks quoted TYCHO_LOCK_ARGS containing spaces, and /tmp/tycho-lock.lock fallback when XDG_RUNTIME_DIR is unset lacks UID scoping.

## Reproduction Steps
1. Inspect `crates/lock-idle`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/lock-idle`
