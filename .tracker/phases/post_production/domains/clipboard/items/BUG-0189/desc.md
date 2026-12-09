## Problem Description
Confirmed pre-release audit findings.

- `components/clipboard/config/clipboard.conf:29` leaves `TYCHO_CLIPBOARD_PICKER_CMD=""`, causing `components/clipboard/bin/tycho-clipboard-ctl:243-246` (`pick`) to exit `1` out-of-the-box.
- `components/clipboard/bin/tycho-clipboard-daemon:150-164` only watches `wl-paste --type text/image` (no `--primary` selection watcher).

## Reproduction Steps
1. Inspect `components/clipboard`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/clipboard`
