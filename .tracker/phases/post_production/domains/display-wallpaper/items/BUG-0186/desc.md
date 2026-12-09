## Problem Description
Confirmed pre-release audit findings.

- `components/display-wallpaper/config/outputs.toml:20-27` ships an uncommented hardware-specific `DP-1` `5120x1440@120Hz` stanza as active default.
- `components/display-wallpaper/bin/tycho-wallpaper-daemon:67,174-189,208-232` parses `TYCHO_OUTPUT_PROFILES_FILE` only in `--dry-run` and ignores it in live mode, launching a single `exec swaybg` with no per-output map or hotplug watcher.

## Reproduction Steps
1. Inspect `components/display-wallpaper`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/display-wallpaper`
