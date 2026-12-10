## Problem Description
STEP 5AN spec gap: ALLOWED_FILES excludes `components/launcher/src/ui.rs` (and FORBIDDEN_SCOPE explicitly forbids modifying it), but adding `DesktopEntry.actions` and `SpotlightItem::RunHint(String)` causes compile errors in `components/launcher/src/ui.rs`:
1. `components/launcher/src/ui.rs:404-434` (`build_spotlight_launch_plan`) is an exhaustive match on `SpotlightItem` and is required by Contract & Behavior item 2 to return `Err(LauncherError::EmptyCommand)` for `SpotlightItem::RunHint(_)`.
2. `components/launcher/src/ui.rs:1450-1463` (`tests::sample_entry`) constructs `DesktopEntry` directly and fails to compile under `--all-targets` / `cargo test` without initializing `actions`.
Additionally, Contract & Behavior item 2 refers to `SpotlightItemKind::Run` with `badge() == "RUN"`, whereas `components/launcher/src/spotlight.rs:9-23` defines `SpotlightKind::Run` with `badge() == "Run"` (asserted by existing test `spotlight_ranking_run_prefix_and_tycho_builtin_actions` at `components/launcher/src/spotlight.rs:431`).
Location: `components/launcher/src/ui.rs:404`, `components/launcher/src/ui.rs:1451`, `components/launcher/src/spotlight.rs:9`.
Lapse: L2 file outside ALLOWED_FILES
Kind: scope-lapse
Found during: STEP 5AN (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
