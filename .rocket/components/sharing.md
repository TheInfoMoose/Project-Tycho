# Local & Remote Sharing (`sharing`)

## Scope
Replaceable local and remote sharing component (`components/sharing`, D8, D11) providing LAN discoverability (`systemd-resolved` mDNS + `wsdd`), native VNC remote desktop (`wayvnc` over `tycho-compositor` screencopy + virtual input behind a pluggable slot), SSH/SFTP (`sshd.service` / `internal-sftp` + optional FTP/FTPS slot), declarative SMB/Samba (`smbd.service`) folder shares/permissions, and `ufw` firewall updates gated on explicit user confirmation + Polkit. Ships `tycho-sharing-ctl`, `tycho-sharing-helper`, `config/sharing.toml`, and `polkit/org.tycho.sharing.policy`.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `portals-polkit` (`polkit-helper`), `tycho-compositor` (`wayvnc-capture`)
- **Configured by:** `tycho-control` (`sharing-settings`)
