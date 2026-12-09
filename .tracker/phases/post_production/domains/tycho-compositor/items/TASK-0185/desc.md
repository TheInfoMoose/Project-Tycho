## Problem Description
STEP 5Z spec gap: Contract & Behavior item 1 requires breaking stale floating EdgeBonds via `tycho_tiler::unbond` when dragged in `SnapMode::Free` away from bonded seams, but `WorkspaceSet.workspaces` and `WorkspaceState.floating` (`Vec<FloatingWindow>`) are private to `components/tycho-compositor/src/layout_bridge.rs` (lines 60-103, 1017-1088), which has no `unbond_floating` method and is outside `ALLOWED_FILES` (listed only in `READ_ONLY_REFS`). Location: `components/tycho-compositor/src/layout_bridge.rs:1017-1088`.
Lapse: L2 file outside ALLOWED_FILES
Kind: scope-lapse
Found during: STEP 5Z (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
