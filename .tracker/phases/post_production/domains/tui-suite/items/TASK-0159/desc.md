## Problem Description
Imported from roadmap step `STEP 5O`: Fix BUG-0159: ship POSIX sh Debian Chromium drop-in (components/tui-suite/config/chromium-wayland.sh exporting CHROMIUM_FLAGS), remap chromium-flags.conf -> /etc/tycho/chromium-flags.conf & map chromium-wayland.sh -> /etc/chromium.d/tycho-wayland in packaging/novos-manifest.toml, verify sh -n + sh -eu sourcing in tycho-tui-suite-verify.sh, and update components/tui-suite/README.md
- Step ID: `STEP 5O`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/tui-suite/config/chromium-wayland.sh`
  - `components/tui-suite/bin/tycho-tui-suite-verify.sh`
  - `packaging/novos-manifest.toml`
  - `components/tui-suite/README.md`

## Reproduction Steps
1. Inspect `components/tui-suite`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tui-suite`
