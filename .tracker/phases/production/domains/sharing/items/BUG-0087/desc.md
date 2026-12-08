## Problem Description
Phase 4A review F3 (components/sharing/src/main.rs:15-26, src/bin/tycho-sharing-helper.rs:17-22,104-115): tycho-sharing-helper implements set-mdns <on|off>, and config.rs/firewall.rs implement mDNS drop-in rendering/writing, but tycho-sharing-ctl exposes no subcommand to invoke it. Fix: wire mdns <on|off> (honoring --dry-run) in tycho-sharing-ctl and document it in README.md.

## Reproduction Steps
1. Inspect `crates/sharing`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/sharing`
