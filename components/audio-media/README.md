# `audio-media`

User-session audio and media routing component integrating `PipeWire` and `WirePlumber` for Project-Tycho.

- **Target Phase:** Phase 3 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/audio-media/` (zero root Cargo workspace, zero cross-component path dependencies).

## Responsibilities

- Manage user-session audio and media graph routing via `PipeWire` and `WirePlumber`.
- Provide PulseAudio and ALSA compatibility bridges (`pipewire-pulse`, `pipewire-alsa`) for legacy and cross-toolkit applications.
- Expose a clean volume, mute, and sink/source control contract consumed by `osd`, `bar`, and `tycho-control`, plus PipeWire stream routing for the XDG screencast portal and `screenshot-capture`.

## Out of Scope

- **Zero Media Codecs Inside `tycho-compositor`:** Audio/video pipelines, encoding, and media routing live strictly outside `tycho-compositor` (which also maintains zero animations).
- **No UI Rendering:** Volume pop-ups and mixer UIs belong to `osd`, `bar`, `tycho-control`, or optional `tui-suite` slots.

## Protocol & IPC Interfaces

- PipeWire user socket (`XDG_RUNTIME_DIR/pipewire-0`)
- D-Bus session bus integration
- XDG screencast portal media stream handoff (`portals-polkit`, `screenshot-capture`)
- Volume/sink control interface (`wpctl` / PipeWire client contract for `osd` and `tycho-control`)

## Dependencies

- **System:** `pipewire`, `wireplumber`, `pipewire-pulse`, `pipewire-alsa`
- **Packages / Crates:** `pipewire` / `wpctl` CLI or D-Bus/PipeWire client libraries (when custom Rust bindings are needed)
