# `audio-media`

User-session audio and media routing component integrating `PipeWire` and `WirePlumber` (0.5 SPA-JSON) for Project-Tycho, tuned for low-latency gaming audio and Bluetooth headset codecs (`D9`).

- **Target Phase:** Phase 3 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/audio-media/` (zero root Cargo workspace, zero cross-component path dependencies).

## Responsibilities

- Manage user-session audio and media graph routing via `PipeWire` and `WirePlumber` (`systemd/tycho-audio.target`).
- Provide gaming-tuned dynamic PipeWire clock rates (`44.1`, `48`, `88.2`, and `96 kHz`) with low `min-quantum = 64` and aligned `256`-frame default quantum (`config/pipewire-tycho.conf`, `config/wireplumber-tycho.conf`).
- Enable Bluetooth headset codecs (`ldac`, `aptx_hd`, `aptx`, `aac`, `sbc_xq`, `sbc`), `mSBC`, native HFP/HSP backend, and hardware volume via `libspa-0.2-bluetooth` (`config/wireplumber-bluetooth-tycho.conf`).
- Provide PulseAudio and ALSA compatibility bridges (`pipewire-pulse`, `pipewire-alsa`) for legacy and cross-toolkit applications.
- Expose the versioned `tycho-audio-ctl` v1 JSON volume, mute, and sink/source control CLI consumed by `osd`, `bar`, `power-session`, and `tycho-control`, plus PipeWire stream routing for the XDG screencast portal and `screenshot-capture`.

## DSP Policy (`D9`)

- **Opt-In Heavy DSP:** Base `audio-media` keeps the PipeWire graph minimal for deterministic low-latency gaming audio. Heavy DSP chains (filter-chain equalizers, spatializers, EasyEffects) are intentionally not enabled by default and remain strictly user opt-in.

## Out of Scope

- **Zero Media Codecs Inside `tycho-compositor`:** Audio/video pipelines, encoding, and media routing live strictly outside `tycho-compositor` (which also maintains zero animations).
- **No UI Rendering:** Volume pop-ups and mixer UIs belong to `osd`, `bar`, `tycho-control`, or optional `tui-suite` slots.

## Configuration Drop-Ins & Install Paths

All configuration drop-ins use PipeWire 1.x / WirePlumber 0.5 SPA-JSON syntax (zero legacy WirePlumber 0.4 `.lua` or `node.rules` syntax):

| Repository File | System Install Target | User Install Target | Purpose |
|---|---|---|---|
| `config/pipewire-tycho.conf` | `/etc/pipewire/pipewire.conf.d/50-tycho-gaming.conf` | `~/.config/pipewire/pipewire.conf.d/50-tycho-gaming.conf` | Dynamic clock rates (`44100`, `48000`, `88200`, `96000` Hz), `quantum = 256`, `min-quantum = 64`, `max-quantum = 2048` |
| `config/pipewire-client-tycho.conf` | `/etc/pipewire/client.conf.d/50-tycho.conf` | `~/.config/pipewire/client.conf.d/50-tycho.conf` | Keeps PipeWire video sources and screencast capture streams active without pausing on idle |
| `config/wireplumber-tycho.conf` | `/etc/wireplumber/wireplumber.conf.d/50-tycho.conf` | `~/.config/wireplumber/wireplumber.conf.d/50-tycho.conf` | Default target/stream restoration, aligned ALSA `node.latency = "256/48000"`, V4L2/libcamera keepalive, screencast `stream.rules` |
| `config/wireplumber-bluetooth-tycho.conf` | `/etc/wireplumber/wireplumber.conf.d/51-tycho-bluetooth.conf` | `~/.config/wireplumber/wireplumber.conf.d/51-tycho-bluetooth.conf` | `libspa-0.2-bluetooth` codecs (`ldac`, `aptx_hd`, `aptx`, `aac`, `sbc_xq`, `sbc`), `mSBC`, native HFP/HSP, `bluez_card.*` auto-connect & hw-volume |

## CLI & Verification

- **`tycho-audio-ctl` (v1 JSON contract):** Standalone Rust CLI in `src/` wrapping `wpctl` to query and adjust default sink/source volume (capped at 150%) and mute state, emitting versioned `AudioStatus` JSON (`version: 1`) for `power-session`, `osd`, `bar`, and `tycho-control`.
- **Offline SPA-JSON Verifier:** Run `components/audio-media/bin/tycho-audio-verify.sh --self-test` to validate file presence, balanced `{}` / `[]` SPA-JSON delimiters across all 4 drop-ins, D9 dynamic clock rates and `min-quantum = 64`, aligned `"256/48000"` ALSA latency, WirePlumber 0.5 Bluetooth codec sections, and absence of legacy `node.rules`.

## Protocol & IPC Interfaces

- PipeWire user socket (`XDG_RUNTIME_DIR/pipewire-0`)
- D-Bus session bus integration
- XDG screencast portal media stream handoff (`portals-polkit`, `screenshot-capture`)
- Volume/sink control interface (`tycho-audio-ctl` v1 JSON / `wpctl` contract for `osd`, `bar`, `power-session`, and `tycho-control`)

## Dependencies

- **System:** `pipewire`, `wireplumber`, `pipewire-pulse`, `pipewire-alsa`, `libspa-0.2-bluetooth`, `bluez`
- **Packages / Crates:** `tycho-audio-ctl` (Rust CLI over `wpctl` v1 JSON contract)
