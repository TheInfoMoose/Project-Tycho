## Problem Description
components/tycho-control/src/gui.rs:304-315: spawn_backend_task uses 'if let Ok(result) = gtk4::gio::spawn_blocking(work).await' and ignores JoinError, so any panic on the blocking pool leaves the triggering button/switch permanently insensitive or startup stuck on 'Loading settings...'. Fix: handle Err(_) by restoring sensitivity and surfacing a worker failure in status_label.

## Reproduction Steps
1. Inspect `crates/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-control`
