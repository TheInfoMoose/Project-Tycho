## Problem Description
Phase 3B review F7 (components/portals-polkit/config/tycho-portals.conf:9-13): omits org.freedesktop.impl.portal.Secret; because default=gtk does not implement Secret and gnome-keyring.portal declares UseIn=gnome, sandboxed Flatpak/portal apps find no Secret backend under XDG_CURRENT_DESKTOP=Tycho. Route org.freedesktop.impl.portal.Secret=gnome-keyring;oo7-portal and assert in tycho-portals-verify.sh.

## Reproduction Steps
1. Inspect `components/portals-polkit`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/portals-polkit`
