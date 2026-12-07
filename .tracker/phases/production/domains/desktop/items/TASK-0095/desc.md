## Problem Description
Imported from roadmap step `STEP 3P`: Fix keyring-secrets non-blocking oo7-daemon startup + missing-binary error & stale fallback ssh-agent socket probe (BUG-0057, BUG-0061, closes FEAT-0010), clipboard picker error exit propagation (BUG-0060, closes FEAT-0003), and portals-polkit Secret portal routing (BUG-0062)
- Step ID: `STEP 3P`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `components/keyring-secrets/bin/{tycho-keyring-init`
  - `tycho-keyring-verify.sh}`
  - `components/clipboard/bin/{tycho-clipboard-ctl`
  - `tycho-clipboard-verify.sh}`
  - `components/portals-polkit/{config/tycho-portals.conf`
  - `bin/tycho-portals-verify.sh}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
