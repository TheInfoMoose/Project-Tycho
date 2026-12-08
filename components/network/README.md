# `network` — Networking & Bluetooth

Replaceable networking, VPN, and Bluetooth backend for Project-Tycho (`D7`, `docs/DE_ARCHITECTURE.md`).

- **Target Phase:** Phase 4A (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone Rust crate inside `components/network/` (zero root Cargo workspace; owns an independent `Cargo.toml` and `Cargo.lock`; interacts with `tycho-control`, `bar`, and `portals-polkit` strictly via D-Bus, systemd units, versioned JSON CLI output, and Polkit helper contracts).

## Crate Binaries & Trait Boundary

- **`tycho-network` (`src/lib.rs`, `src/backend.rs`, `src/vpn.rs`):** Library exporting the swappable `NetworkBackend` trait, the default Debian `SystemdIwdBackend` (`networkctl` + `iwctl` + `bluetoothctl` + `bluetui` slot), and WireGuard/OpenVPN validation, rendering, and profile management helpers.
- **`tycho-network-ctl` (`src/main.rs`):** Unprivileged CLI emitting versioned JSON (`NETWORK_CONTRACT_VERSION = 1`) for `tycho-control` (`ratatui` Control Deck + GTK 4 settings app) and `bar`:
  - `status` — emits `NetworkSnapshot` (`version`, `backend`, `links`, `wifi_interface`, `active_ssid`, `bluetooth`).
  - `wifi scan <IFACE>`, `wifi connect <IFACE> <SSID> [--passphrase-stdin]`, `wifi disconnect <IFACE>`.
  - `bt status`, `bt power <on|off>`, `bt launch-cmd` (defaults to `bluetui`, overridable via `TYCHO_BLUETOOTH_TUI`).
  - `vpn list` (reads `/etc/wireguard` and `/etc/openvpn/client` directly when permitted and falls back to `pkexec /usr/libexec/tycho-network-helper list` on `0o700` directories, returning profile names only and never file contents), `vpn import-file <wireguard|openvpn> <PROFILE> <PATH>`, `vpn import-manual <wireguard|openvpn> <PROFILE> --json-stdin`, `vpn remove <wireguard|openvpn> <PROFILE>`, `vpn <up|down|enable|disable> <wireguard|openvpn> <PROFILE>`.
  - Supports `--dry-run` to validate inputs locally and emit planned commands as JSON without invoking `pkexec` or exposing private keys/passphrases.
- **`tycho-network-helper` (`src/bin/tycho-network-helper.rs`):** Minimal, least-privilege Rust Polkit helper invoked via `pkexec /usr/libexec/tycho-network-helper`:
  - `install <wireguard|openvpn> <PROFILE>` (reads config strictly from stdin; never accepts secrets in argv).
  - `remove <wireguard|openvpn> <PROFILE>` (best-effort stops/disables unit, then removes `<PROFILE>.conf`).
  - `service <wireguard|openvpn> <PROFILE> <up|down|enable|disable>` (controls `wg-quick@<PROFILE>.service` or `openvpn-client@<PROFILE>.service`).
  - `reload-networkd` (reloads `systemd-networkd.service`).
  - `list` (read-only; emits validated WireGuard and OpenVPN profile stems from hardcoded `/etc/wireguard` and `/etc/openvpn/client` as JSON without reading config file contents).

## WireGuard & OpenVPN Security Policy

Both structured manual entry (`WireGuardManualConfig`, `OpenVpnManualConfig`) and config-file upload ingestion enforce strict validation before privilege escalation and again inside `tycho-network-helper`:

- **Profile names:** Restricted to `1..=32` ASCII characters matching `^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$` with `..` forbidden anywhere (blocks path traversal, hidden dotfiles, leading `-`, `/`, `@`, whitespace, and shell metacharacters).
- **Size cap & encoding:** All uploaded or stdin-provided configs are capped at `64 KiB` (`MAX_VPN_CONFIG_BYTES`), must be valid UTF-8, and must not contain NUL bytes.
- **Blocked WireGuard hook directives & IPv6 endpoints:** `PreUp`, `PostUp`, `PreDown`, and `PostDown` (case-insensitive) are rejected to prevent arbitrary root command execution. Manual WireGuard endpoints (`validate_wireguard_endpoint`) accept `host:port`, IPv4 `addr:port`, and bracketed IPv6 `[addr]:port` (requiring `port > 0` and rejecting control characters, whitespace, or malformed brackets), while all other manual WireGuard fields continue to reject `[` and `]` to prevent INI section injection.
- **Blocked OpenVPN directives, obfuscation defense & inline blocks:** `script-security`, `up`, `down`, `route-up`, `route-pre-down`, `ipchange`, `client-connect`, `client-disconnect`, `learn-address`, `tls-verify`, `auth-user-pass-verify`, `plugin`, `config`, `tls-crypt-v2-verify`, `management` (and any `management-*` directive), `log`, `log-append`, `writepid`, `status`, `setenv`, `setenv-safe`, `cd`, `chroot`, and `tmp-dir` are rejected (case-insensitive, with or without leading `--`). Directive tokens containing quotes, backslash escapes, or characters outside ASCII `[A-Za-z0-9_-]` are rejected. Opaque inline blocks are restricted to the standard PEM/key/credential allowlist (`ca`, `cert`, `key`, `extra-certs`, `tls-auth`, `tls-crypt`, `tls-crypt-v2`, `crl-verify`, `dh`, `pkcs12`, `secret`, `http-proxy-user-pass`); unknown inline tags and stray closing tags are rejected, and `<connection>...</connection>` blocks are validated line-by-line as structured directives (recognizing `remote` inside `<connection>` and rejecting nested `<...>` tags).
- **Hardcoded `0o600` install targets & symlink defense:** `tycho-network-helper` hardcodes `/etc/wireguard/<PROFILE>.conf` and `/etc/openvpn/client/<PROFILE>.conf` (no CLI or environment overrides), refuses symlink targets, creates missing directories with `0o700`, and installs profiles atomically via `0o600` temporary files and rename.

Example manual WireGuard JSON payload (using RFC 5737 documentation addresses):

```json
{
  "address": "198.51.100.2/32",
  "private_key": "PLACEHOLDER_PRIVATE_KEY_BASE64",
  "dns": ["198.51.100.1"],
  "peer_public_key": "PLACEHOLDER_PUBLIC_KEY_BASE64",
  "endpoint": "203.0.113.10:51820",
  "allowed_ips": ["0.0.0.0/0"],
  "persistent_keepalive": 25
}
```

## Polkit & System Install Paths

| Repo File / Artifact | System Install Target |
|---|---|
| `target/release/tycho-network-ctl` | `/usr/bin/tycho-network-ctl` |
| `target/release/tycho-network-helper` | `/usr/libexec/tycho-network-helper` |
| `polkit/org.tycho.network.policy` | `/usr/share/polkit-1/actions/org.tycho.network.policy` |

`org.tycho.network.policy` defines action `org.tycho.network.manage` with `allow_any=no`, `allow_inactive=no`, `allow_active=auth_admin_keep`, and `org.freedesktop.policykit.exec.path=/usr/libexec/tycho-network-helper`.

## Verification

Run the offline Rust formatting, lint, and unit test gates from `components/network/`:

```bash
cd components/network
export CARGO_NET_OFFLINE=true
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Out of Scope

- **No Compositor Coupling:** Must not link against `tycho-compositor` or `tycho-tiler`.
- **No Printing / Scanning:** CUPS printing and SANE scanning remain explicitly out of base DE scope.
- **No Hardcoded Vendor Network Daemons:** Alternative backends (e.g., NetworkManager) remain swappable through the `NetworkBackend` boundary without changing UI consumers.
