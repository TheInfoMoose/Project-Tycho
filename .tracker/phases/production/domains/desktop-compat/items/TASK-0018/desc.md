## Problem Description
Research task for placeholder component XWayland, Theming & MIME Defaults (`desktop-compat`): investigate XWayland enablement and DPI scaling for Steam/Proton/X11 apps on 5120x1440, cursor/GTK/Qt dark-mode portal settings, monospace/Nerd font stack for `foot`/`ratatui`, and isolated `mimeapps.list` defaults for side-by-side installs.

Placeholder features:
- `desktop_compat_f1`: XWayland enablement and DPI scaling for Steam, Proton, and legacy X11 apps on 5120x1440
- `desktop_compat_f2`: Unified cursor, GTK/Qt dark-mode portal, font stack, and `xdg-mime` default app configuration

Rocket Factory component: `.rocket/components/desktop-compat.toml` (placeholder)

## Reproduction Steps
1. Inspect `components/desktop-compat`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/desktop-compat`
