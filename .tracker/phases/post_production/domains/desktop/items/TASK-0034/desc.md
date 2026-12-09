## Problem Description
Phase 0 review F4 (origin: plan). .rocket/components/*.md has 5 orphaned retired cards (cosmic-adapter, osd-notifications, panel-host, river-adapter, system-tray), 5 missing new cards (audio-media, greeter, notifications, osd, tycho-compositor), and 11 stale active cards referencing retired river-adapter/panel-host/Spike S1/Spike S4.

## Reproduction Steps
1. Inspect `crates/desktop`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/desktop`
