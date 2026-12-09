## Problem Description
Imported from roadmap step `STEP 4AB`: Harden components/notifications: separate MAX_CONTROL_RESPONSE_BYTES (512 KiB) for 50-entry ControlRequest::History (BUG-0125), wrap multi-action buttons in gtk4::FlowBox within 320px (BUG-0126), render app_icon to match "icon-static" (BUG-0127), and fix --notify-test flag greediness + add binary CLI tests (BUG-0128) (closes FEAT-0013)
- Step ID: `STEP 4AB`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `components/notifications/src/{lib`
  - `ui`
  - `main}.rs`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
