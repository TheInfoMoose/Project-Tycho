## Problem Description
Phase 5A.1 review F1 (regression, plan): FilesApp::refresh_preview sets needs_reindex=true whenever entry.is_dir and snapshot.preview_dir is absent, while index_miller_columns discards read_dir errors via .await.ok() -> preview_dir: None. Selecting any unreadable directory (/lost+found, /root, chmod 000) causes an infinite IndexWorker reindex loop and displays (empty) instead of PreviewContent::Error. Fix in components/tycho-files/src/{fs_core,tui}.rs.

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
