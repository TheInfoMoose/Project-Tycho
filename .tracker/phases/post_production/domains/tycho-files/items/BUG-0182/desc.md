## Problem Description
Confirmed pre-release audit findings.

- `components/tycho-files/src/tui.rs:338-352` (`enter_selected`) on regular files outside `--chooser-file` mode is a no-op (only records `chosen_paths` and sets `"Selected: <name>"`; zero `xdg-open` or MIME opener calls exist in crate).
- `mount_device`, `unmount_device`, and `restore_trashed_item` (`components/tycho-files/src/ops.rs:71-72,143-149,554-568`) are never wired into `tui.rs`.
- Missing `tycho-files.desktop` entry. (Note: comma rename split is in BUG-0150, `--inspect` FIFO guard in BUG-0156.)

## Reproduction Steps
1. Inspect `crates/tycho-files`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-files`
