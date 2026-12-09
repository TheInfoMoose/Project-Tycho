## Problem Description
Confirmed pre-release audit finding.

- `components/bar/src/sni.rs:312-348,446-518` only reads `Id`/`Title`/`IconName`/`Status` once on register; omits `IconPixmap`, `NewIcon`/`NewStatus` signals, `SecondaryActivate`/`ContextMenu`/`dbusmenu`.
- `components/bar/src/ui.rs:652,663` dims rather than hides `Passive` SNI items and calls `activate_sni_item(..., 0, 0)`.
- `components/bar/src/ui.rs:405-420` creates a single layer-shell window (single-monitor only).
- `components/bar/src/ui.rs:892,903-909` polls `AtomicBool` every 100ms and spawns 3 CLIs + 2 IPC calls every 2s. (Note: child zombie reaping is tracked in BUG-0129, CLI timeout in BUG-0130, widget rebuild in BUG-0133, SNI metadata refresh in BUG-0137, EOF backoff in BUG-0140.)

## Reproduction Steps
1. Inspect `components/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/bar`
