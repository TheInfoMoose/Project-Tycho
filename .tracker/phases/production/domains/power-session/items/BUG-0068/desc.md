## Problem Description
components/power-session/src/ui.rs:349-370: clicking Suspend/Reboot/Shutdown/Lock runs PowerDispatcher::execute_action synchronously on the GTK main thread before win.close(), leaving the exclusive-keyboard Layer::Top popup frozen/open during suspend/resume and while swaylock starts. Fix: record the clicked PowerAction, call win.close() first to exit main_loop and tear down the layer surface, then dispatch execute_action after main_loop.run() returns.

## Reproduction Steps
1. Inspect `components/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/power-session`
