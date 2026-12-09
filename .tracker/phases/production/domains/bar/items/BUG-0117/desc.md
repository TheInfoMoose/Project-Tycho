## Problem Description
Phase 4C review F1: components/bar/src/ui.rs:498-503 & sni.rs:144-153. run_bar_ui spawns StatusNotifierWatcher with an empty SniState without registering tycho-bar as a StatusNotifierHost, leaving IsStatusNotifierHostRegistered permanently false so compliant SNI tray clients skip registration. Fix: register org.kde.StatusNotifierHost-<pid> on SniState when starting the watcher.

## Reproduction Steps
1. Inspect `components/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/bar`
