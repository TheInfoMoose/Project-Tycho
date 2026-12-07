## Problem Description
components/audio-media/config/wireplumber-tycho.conf:49-65 — WirePlumber 0.5 ignores top-level node.rules (a pipewire.conf section), so node.pause-on-idle=false is never applied to Video/Source or Stream/Input/Video screencast nodes when installed to wireplumber.conf.d/. Replace with valid WirePlumber 0.5 rule sections (monitor.v4l2.rules/monitor.libcamera.rules/stream.rules) or move PipeWire node.rules to a dedicated pipewire.conf.d drop-in.

## Reproduction Steps
1. Inspect `components/audio-media`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/audio-media`
