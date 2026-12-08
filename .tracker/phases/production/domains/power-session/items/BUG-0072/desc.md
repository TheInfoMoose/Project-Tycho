## Problem Description
In components/power-session/src/main.rs:320-373 and actions.rs:678-705, --key power-profile-cycle --dry-run with power_profile_backend = sysfs calls fs::write directly on platform_profile_sysfs_path instead of performing a dry run. Short-circuit PowerProfileCycle under --dry-run or route sysfs I/O through ActionRunner and add a regression test.

## Reproduction Steps
1. Inspect `components/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/power-session`
