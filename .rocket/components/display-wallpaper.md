# Display & Wallpaper (`display-wallpaper`)

## Scope
Multi-aspect HiDPI output profiles (`32:9`, `21:9`, `16:9`/`16:10`, including per-output Adaptive Sync / VRR toggles), hotplug configuration, and `wlr-layer-shell` background wallpaper surface over `tycho-compositor` managed via `tycho-control` (`components/display-wallpaper`, D4, D9). Ships `bin/tycho-wallpaper-daemon`, `bin/tycho-display-wallpaper-verify.sh`, `config/display-wallpaper.conf`, `config/outputs.toml`, and `systemd/tycho-wallpaper.service`.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`layer-shell`)
- **Configured by:** `tycho-control` (`slot-contract`)
- **Used by:** `session-entry`
