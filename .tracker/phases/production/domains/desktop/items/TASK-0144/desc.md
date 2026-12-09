## Problem Description
Imported from roadmap step `STEP 5A`: Implement standalone components/tycho-files async filesystem core (FilesConfig, tokio::fs concurrent directory & 3-column Miller indexer, generation-cancelled IndexWorker, recursive copy/move with conflict policies, FreeDesktop.org Trash + restore, cycle-safe two-phase bulk rename, .tar/.tar.gz/.zip archive inspection, and /proc/mounts udisks2 mount discovery + tycho-removable-media-ctl runner) (D10)
- Step ID: `STEP 5A`
- Command: `/boost`
- Roadmap order: 1
- Target files:
  - `components/tycho-files/{Cargo.toml`
  - `Cargo.lock`
  - `src/{lib`
  - `fs_core`
  - `ops}.rs}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
