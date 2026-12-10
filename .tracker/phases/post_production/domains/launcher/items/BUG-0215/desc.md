## Problem Description
In components/launcher/src/spotlight.rs (lines 497-505), search_spotlight_with_frecency looks up desktop action frecency under format!("{}::{}", app.id, desktop_action.id), while components/launcher/src/ui.rs (lines 721-727) spotlight_frecency_key writes SpotlightItem::Action launches under action.name. Unify read/write keys and add a round-trip ranking test.

## Reproduction Steps
1. Inspect `components/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/launcher`
