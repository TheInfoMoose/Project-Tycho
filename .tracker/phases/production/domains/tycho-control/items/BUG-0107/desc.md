## Problem Description
Phase 4B review Card 7 (components/tycho-control/src/gui.rs:287,597,635,709): blocking Command::output() on GTK main thread freezes the window during Polkit auth prompts, and discarding app.run_with_args exit code returns exit 0 on display init failure.

## Reproduction Steps
1. Inspect `components/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-control`
