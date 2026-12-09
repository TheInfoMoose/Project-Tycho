# Clipboard Manager (`clipboard`)

## Scope
Wayland clipboard persistence and history picker using `wlr-data-control-v1` / `ext-data-control-v1` over `tycho-compositor` (`wl-clipboard` / `cliphist` integration in `components/clipboard`, D4). Ships `bin/tycho-clipboard-daemon`, `bin/tycho-clipboard-ctl`, `bin/tycho-clipboard-verify.sh`, `config/clipboard.conf`, and `systemd/tycho-clipboard.service`.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`data-control`)
- **Used by:** `session-entry`, `screenshot-capture` (copies captured screenshots)
