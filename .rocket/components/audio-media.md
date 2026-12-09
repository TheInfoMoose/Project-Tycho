# Audio & Media (`audio-media`)

## Scope
Gaming-tuned user-session audio and media routing powered by `PipeWire` and `WirePlumber` (D4, D9), with dynamic clock rates (`44.1`/`48`/`88.2`/`96 kHz`, low `min-quantum`), `libspa-0.2-bluetooth` headset codecs, compatibility bridges, and the standalone Rust JSON CLI `tycho-audio-ctl` (`components/audio-media`). Ships `config/pipewire-tycho.conf`, `config/pipewire-client-tycho.conf`, `config/wireplumber-tycho.conf`, `config/wireplumber-bluetooth-tycho.conf`, `systemd/tycho-audio.target`, and `bin/tycho-audio-verify.sh`.

## Connections
- **Contained by:** `desktop`
- **Used by:** `session-entry` (session startup), `osd` (`volume-status`), `power-session` (`media-keys`), `screenshot-capture` (`pipewire-stream`), `portals-polkit` (`pipewire-portal`)
