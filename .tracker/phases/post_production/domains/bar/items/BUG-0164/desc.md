## Problem Description
Confirmed pre-release audit finding (Forensic Integrity Violation).

`components/bar/src/lib.rs:405-414,761-766` only deserializes/accepts `WireIpcPayload::Ack` for `SwitchWorkspace` (missing `GeometryCommits` variant altogether), and the unit test mock at `:881-886` returns `"Ack"`, whereas `components/tycho-compositor/src/ipc.rs:652-667` returns `IpcPayload::GeometryCommits(commits)`. Clicking workspace pills in `tycho-bar` fails live wire deserialization.

Remediation:
- Add `GeometryCommits` variant support to `WireIpcPayload` in `components/bar/src/lib.rs`.
- Update the unit test mock server to return real `GeometryCommits` JSON matching `tycho-compositor`.

## Reproduction Steps
1. Inspect `components/bar`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/bar`
