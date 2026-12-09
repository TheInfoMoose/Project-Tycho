## Problem Description
Confirmed pre-release audit findings (with nuance).

- `components/audio-media/systemd/tycho-audio.target:4-5` has `After=tycho-session.target` and `Wants=pipewire.service pipewire-pulse.service wireplumber.service` without `pipewire.socket` ordering.
- `components/audio-media/src/{main.rs:9-19,lib.rs:201-276}` has no sink/source/profile switching commands in `tycho-audio-ctl`.
- `components/audio-media/config/wireplumber-tycho.conf:40-41,57-58,73-74` sets `node.pause-on-idle = false` and `session.suspend-timeout-seconds = 0` unconditionally (prevents laptop ALSA power saving).

## Reproduction Steps
1. Inspect `components/audio-media`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/audio-media`
