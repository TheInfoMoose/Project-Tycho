# Screenshots & Screen Capture (`screenshot-capture`)

## Scope
Wayland region, window, and full-screen screenshot capture and screen recording using `zwlr_screencopy_manager_v1` / `ext-image-copy-capture-v1` and `PipeWire` streams over `tycho-compositor` (`components/screenshot-capture`, D4, D5). Ships `bin/tycho-capture`, `bin/tycho-capture-verify.sh`, and `config/screenshot-capture.conf`.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `tycho-compositor` (`screencopy`), `audio-media` (`pipewire-stream`), `portals-polkit`
- **Data flow to:** `clipboard`
