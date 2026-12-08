# `sharing` — Local & Remote Sharing

Replaceable local and remote sharing backend for Project-Tycho (`D8`, `docs/DE_ARCHITECTURE.md`).

- **Target Phase:** Phase 4A (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone Rust crate inside `components/sharing/` (zero root Cargo workspace; owns an independent `Cargo.toml` and `Cargo.lock`; interacts with `tycho-compositor`, `portals-polkit`, and `tycho-control` strictly via Wayland capture/virtual-input protocols, D-Bus, systemd units, and Polkit helper contracts).

## Binaries

- **`tycho-sharing-ctl`**: Unprivileged CLI and JSON contract backend consumed by `tycho-control` and operators.
  - `status [--config <PATH>]`: Reports a versioned JSON `SharingSnapshot` (`mdns_active`, `wsdd`, `wayvnc`, `sshd` querying Debian `ssh.service`, FTP slot, `smbd`).
  - `validate-config <PATH>`: Parses and validates `sharing.toml` (`deny_unknown_fields`, CIDR syntax, reserved/duplicate Samba share names, path traversal/sensitive directory rejection, non-empty `valid_users` when `guest_ok = false`).
  - `render-smb <PATH>`: Renders deterministic `/etc/samba/tycho-shares.conf` stanzas to stdout.
  - `apply-smb --config <PATH>`: Validates locally and delegates to `pkexec /usr/libexec/tycho-sharing-helper install-smb-conf` (honors `--dry-run`).
  - `set-mdns <on|off>`: Delegates to `pkexec /usr/libexec/tycho-sharing-helper set-mdns <on|off>` to toggle `systemd-resolved` mDNS (honors `--dry-run`).
  - `service <UNIT> <enable|disable>`: Validates and canonicalizes against the unit whitelist (`sshd.service` aliases to Debian `ssh.service`) and delegates to `pkexec /usr/libexec/tycho-sharing-helper service <UNIT> <enable|disable>` (honors `--dry-run`).
  - `vnc launch-cmd [--config <PATH>]`: Emits the resolved remote-desktop launch argv as JSON (`wayvnc` default or custom pluggable slot).
  - `firewall plan --config <PATH>`: Prints a read-only JSON `FirewallPlan` derived from enabled services without touching `ufw`.
  - `firewall apply --config <PATH> [--confirm]`: Refuses with exit code `2` unless `--confirm` is explicitly passed; honors `--dry-run`; otherwise delegates to `pkexec /usr/libexec/tycho-sharing-helper apply-firewall --confirm-firewall`.
- **`tycho-sharing-helper`**: Hardened privileged Rust Polkit helper installed at `/usr/libexec/tycho-sharing-helper`.
  - Hardcodes `/etc/samba` and `/etc/systemd/resolved.conf.d` (no directory overrides via CLI or env).
  - Refuses symlink targets and writes config files atomically (`0644` via temp file + rename).
  - Caps stdin TOML config payloads at `64 KiB` (`MAX_SHARING_CONFIG_BYTES`).
  - Whitelists systemd units (`systemd-resolved.service`, `wsdd.service`, `ssh.service` with `sshd.service` accepted as a compatibility alias, `smbd.service`, `vsftpd.service`, `proftpd.service`).
  - Requires literal `--confirm-firewall` on `apply-firewall`.

## Declarative Configuration (`config/sharing.toml`)

`config/sharing.toml` provides a safe-off default template (all services disabled, `remote_desktop.bind_address = "127.0.0.1"`):

- `[discoverability]`: `mdns_enabled`, `wsdd_enabled`, optional `lan_cidr` (e.g. `"192.0.2.0/24"`).
- `[remote_desktop]`: Pluggable remote-desktop slot (`slot_command = "wayvnc"`, `bind_address = "127.0.0.1"`, `port = 5900`, `extra_args = []`). Loopback binds never generate `ufw` allow rules.
- `[ssh_sftp]`: OpenSSH/SFTP (`enabled`, `port = 22`, `sftp_enabled = true`).
- `[ftp]`: Optional pluggable FTP/FTPS slot (`service_unit` whitelisted to `vsftpd.service` or `proftpd.service`, `port = 21`, `require_tls = true`).
- `[smb]` / `[[smb.shares]]`: Declarative Samba share definitions (`name`, `path`, `read_only`, `browseable`, `guest_ok`, `valid_users`, optional `comment`).

## User-Confirmed `ufw` & Polkit Flow

1. `tycho-control` or the user previews planned rules with `tycho-sharing-ctl firewall plan --config /etc/tycho/sharing.toml`.
2. After explicit user confirmation, `tycho-sharing-ctl firewall apply --config /etc/tycho/sharing.toml --confirm` invokes `pkexec /usr/libexec/tycho-sharing-helper apply-firewall --confirm-firewall`.
3. Polkit evaluates `/usr/share/polkit-1/actions/org.tycho.sharing.policy` (`org.tycho.sharing.manage`, `allow_active=auth_admin_keep`, `allow_any=no`, `allow_inactive=no`), prompting via `portals-polkit`.
4. `tycho-sharing-helper` re-validates the capped stdin config, rebuilds the `FirewallPlan`, and executes `ufw` with direct argv arrays (zero shell interpolation).

## Install Paths

| Repo File / Artifact | System Install Target |
|---|---|
| `target/release/tycho-sharing-ctl` | `/usr/bin/tycho-sharing-ctl` |
| `target/release/tycho-sharing-helper` | `/usr/libexec/tycho-sharing-helper` |
| `polkit/org.tycho.sharing.policy` | `/usr/share/polkit-1/actions/org.tycho.sharing.policy` |
| `config/sharing.toml` | `/etc/tycho/sharing.toml` |
| Generated Samba shares | `/etc/samba/tycho-shares.conf` |
| Generated mDNS drop-in | `/etc/systemd/resolved.conf.d/60-tycho-mdns.conf` |

## Verification

```bash
cd components/sharing
export CARGO_NET_OFFLINE=true
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --quiet --bin tycho-sharing-ctl -- validate-config config/sharing.toml
```

## Out of Scope

- **No Compositor-Embedded Streaming:** Video encoding, VNC/RDP/WebRTC servers, and SSH tunnels never run inside `tycho-compositor`.
- **Out-of-Band QUIC Transports:** Third-party QUIC remote-access tools (such as `Perigee`) remain out-of-band and outside this component's core scope.
- **No Unconfirmed Firewall Mutations:** Firewall rules must never be modified silently without explicit user confirmation and Polkit approval.
