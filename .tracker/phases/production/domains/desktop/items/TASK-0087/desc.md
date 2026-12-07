## Problem Description
Imported from roadmap step `STEP 3H`: Fix greeter --dry-run/error-exit/live-socket unlink safety + regression tests (BUG-0053, FEAT-0008) and replace ignored PipeWire node.rules in wireplumber-tycho.conf with valid WirePlumber 0.5 + PipeWire client.conf.d screencast rules (BUG-0054, FEAT-0001)
- Step ID: `STEP 3H`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `components/greeter/bin/{tycho-greeter-session`
  - `tycho-greeter-verify.sh}`
  - `components/audio-media/config/{wireplumber-tycho.conf`
  - `pipewire-client-tycho.conf}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
