## Problem Description
components/keyring-secrets/bin/tycho-keyring-init:266, components/input-config/bin/tycho-input-apply:341, and components/desktop-compat/bin/tycho-desktop-compat-init:287-294: bare OO7_BIN/FCITX5_BIN matching an executable in PWD (absent from PATH) slips past -f && -x then exits 127; directory path containing / in TYCHO_{GSETTINGS,SYSTEMCTL,DBUS_UPDATE}_BIN slips past -x then exits 126. Fix: standardize all three on tycho-wallpaper-daemon check (if == */*, require -f && -x; else command -v).

## Reproduction Steps
1. Inspect `crates/keyring-secrets`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/keyring-secrets`
