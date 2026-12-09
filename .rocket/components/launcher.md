# App & Command Launcher (`launcher`)

## Scope
GTK 4 port of `sway-apps-menu` (`tycho-launcher` in `components/launcher`, D2, D6) providing a categorized App Menu and `--spotlight` App/Action/Run Launcher over `gtk4-layer-shell` (`wlr-layer-shell`) with zero animations. Reads XDG `.desktop` entries honoring `$XDG_CURRENT_DESKTOP`, exposes a Unix toggle socket, and consumes `tycho-control` slot configuration.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`layer-shell`)
- **Configured by:** `tycho-control` (`slot-contract`)
- **Invokes:** `tui-suite`
