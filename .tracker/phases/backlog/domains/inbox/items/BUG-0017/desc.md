## Problem Description
Phase 1 Review Finding F9 (`components/tycho-tiler/src/profile.rs:26-46`, `components/tycho-compositor/src/layout_bridge.rs:258-264`).

`WorkspaceSet::map_window` increments `nth_window_of_app` globally per `app_id`, while `resolve_startup` filters `StartupRule`s by both `app_id` and `title_substring` before applying `.nth(nth_window_of_app)`. When two startup rules share the same `app_id` with distinct `title_substring` filters (or an untitled window opens before a titled rule), the second window gets `nth = 1` on a 1-element filtered iterator and returns `None`.

Fix sketch: Track consumed startup rule indices or count `nth` per matching rule bucket instead of globally per `app_id`. Blast radius: `profile.rs`, `layout_bridge.rs`.

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
