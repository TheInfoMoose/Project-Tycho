## Problem Description
Imported from roadmap step `STEP 3E`: Implement audio-media (PipeWire + WirePlumber tycho-audio.target & config drop-in + standalone Rust tycho-audio-ctl CLI implementing versioned JSON volume/mute/sink contract) (FEAT-0001)
- Step ID: `STEP 3E`
- Command: `/goal`
- Roadmap order: 5
- Target files:
  - `components/audio-media/{Cargo.toml`
  - `Cargo.lock}`
  - `components/audio-media/src/{lib`
  - `main}.rs`
  - `components/audio-media/{systemd/tycho-audio.target`
  - `config/wireplumber-tycho.conf}`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
