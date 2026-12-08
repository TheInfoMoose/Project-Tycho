# `sharing` — Local & Remote Sharing

Replaceable local and remote sharing backend for Project-Tycho (`D8`, `docs/DE_ARCHITECTURE.md`).

- **Target Phase:** Phase 4A (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/sharing/` (zero root Cargo workspace; owns an independent `Cargo.toml` and `Cargo.lock` once implemented; interacts with `tycho-compositor`, `portals-polkit`, and `tycho-control` strictly via Wayland capture/virtual-input protocols, D-Bus, systemd units, and Polkit helper contracts).

## Responsibilities

- Provide LAN discoverability via `systemd-resolved` mDNS and `wsdd`.
- Integrate native VNC remote desktop (`wayvnc`) over `tycho-compositor` screencopy and virtual input behind a pluggable remote-desktop slot.
- Manage SSH/SFTP (`sshd.service` / `internal-sftp`, with an optional pluggable FTP/FTPS slot) and SMB/Samba (`smbd.service`) enablement with declarative folder share and permission lists.
- Gate `ufw` firewall updates on explicit user confirmation and Polkit authorization via `portals-polkit`.

## Out of Scope

- **No Compositor-Embedded Streaming:** Video encoding, VNC/RDP/WebRTC servers, and SSH tunnels never run inside `tycho-compositor`.
- **Out-of-Band QUIC Transports:** Third-party QUIC remote-access tools (such as `Perigee`) remain out-of-band and outside this component's core scope.
- **No Unconfirmed Firewall Mutations:** Firewall rules must never be modified silently without explicit user confirmation and Polkit approval.
