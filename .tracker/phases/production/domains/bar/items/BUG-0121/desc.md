## Problem Description
Phase 4C review F5: components/bar/src/lib.rs:153-157,531 & ui.rs:433,691,859. BarConfig::validate only checks !clock_format.trim().is_empty(), so malformed strftime strings (e.g. '%Q' or trailing '%') panic via chrono DelayedFormat::to_string(). Validate StrftimeItems for Item::Error and format fallibly via fmt::Write.

## Reproduction Steps
1. Inspect `components/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/bar`
