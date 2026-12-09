## Problem Description
Confirmed pre-release audit findings.

- `components/desktop-compat/config/tycho-mimeapps.list:13-17` defaults directories and files to Nautilus/Thunar/Evince/Loupe/TextEditor instead of `tycho-files.desktop`.
- `components/desktop-compat/config/desktop-compat.conf:18-19` `TYCHO_XWAYLAND_ENABLE`/`TYCHO_XWAYLAND_DPI` are never read by `tycho-compositor` or `xrdb`.
- `components/desktop-compat/bin/tycho-desktop-compat-init:95,266-270` exports global `GTK_THEME="Adwaita-dark"`, which overrides `libadwaita` styling.

## Reproduction Steps
1. Inspect `components/desktop-compat`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/desktop-compat`
