## Problem Description
Imported from roadmap step `STEP 4J`: Add set-mdns <on|off> CLI subcommand to tycho-sharing-ctl and canonicalize Debian ssh.service (accepting sshd.service as compatibility alias) across ALLOWED_SHARING_UNITS, SharingManager::snapshot(), control_sharing_service(), CLI, and README (BUG-0087, BUG-0088)
- Step ID: `STEP 4J`
- Command: `/goal`
- Roadmap order: 5
- Target files:
  - `components/sharing/src/{lib`
  - `firewall`
  - `main}.rs`
  - `components/sharing/README.md`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
