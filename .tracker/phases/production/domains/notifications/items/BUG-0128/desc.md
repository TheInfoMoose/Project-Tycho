## Problem Description
Phase 4C review F15+F18: components/notifications/src/main.rs:101-109 unconditionally consumes args.next() as body even when it starts with '-' (breaking '--notify-test Hi --config ...'); both components/notifications/src/main.rs and components/osd/src/main.rs have 0 CLI unit tests. Peek next arg in --notify-test and add CLI parser unit tests to both binaries.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
