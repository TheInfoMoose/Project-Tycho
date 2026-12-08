## Problem Description
components/tycho-control/src/gui.rs:758-792 (and siblings 478-566, 579-608): confirm_check stays sensitive while apply_sharing_firewall runs off-thread (Polkit prompt) and its toggled handler unconditionally calls apply_fw_btn.set_sensitive(check.is_active()), allowing concurrent duplicate firewall applies; Audio -5%/+5%/Mute and Power buttons also disable only the clicked button rather than the sibling control group. Fix: disable confirm_check (or guard connect_toggled with an in_flight flag) during flight and disable sibling Audio/Power button containers while a mutation is in flight.

## Reproduction Steps
1. Inspect `crates/tycho-control`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/tycho-control`
