## Problem Description
packaging/novos-manifest.toml:529-532 maps components/tui-suite/config/chromium-flags.conf verbatim to /etc/chromium.d/tycho-wayland. Debian /usr/bin/chromium sources /etc/chromium.d/* with POSIX dot expecting CHROMIUM_FLAGS shell assignment, so raw --ozone-platform-hint=auto lines fail as shell commands. Ship a dedicated shell drop-in for /etc/chromium.d/tycho-wayland (and install chromium-flags.conf to /etc/tycho/chromium-flags.conf), updating tycho-tui-suite-verify.sh and novos-manifest.toml.

## Reproduction Steps
1. Inspect `components/tui-suite`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tui-suite`
