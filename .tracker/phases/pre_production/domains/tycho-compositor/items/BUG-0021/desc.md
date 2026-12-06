## Problem Description
From phase-1-2 review (F2 regression, shell.rs:193-240, state.rs:227-325). Because new_toplevel defers map_toplevel until initial wl_surface.commit, fullscreen_request calls tile_id_for_surface which returns None and silently drops pre-commit xdg_toplevel.set_fullscreen requests. Track requested_fullscreen on pending_toplevels and apply workspaces.set_fullscreen before initial configure in map_toplevel; add round-trip test.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
