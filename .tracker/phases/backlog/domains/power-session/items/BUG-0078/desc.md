## Problem Description
In components/power-session/src/actions.rs:605-615, cycle_power_profile falls back to status.profile.next() when status.profile is not found in a non-empty status.available list, which can choose an unsupported profile rejected by set_power_profile_sysfs. Return status.available[0] when available is non-empty and add a unit test.

## Reproduction Steps
1. Inspect `crates/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/power-session`
