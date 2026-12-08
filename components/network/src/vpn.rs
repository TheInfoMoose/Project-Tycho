use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

use serde::{Deserialize, Serialize};

use crate::{CommandRunner, NetworkError};

/// Maximum accepted VPN configuration size in bytes (64 KiB).
pub const MAX_VPN_CONFIG_BYTES: usize = 64 * 1024;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Supported VPN backend kinds (`D7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VpnKind {
    #[serde(rename = "wireguard")]
    WireGuard,
    #[serde(rename = "openvpn")]
    OpenVpn,
}

impl VpnKind {
    /// Returns the canonical lowercase CLI/contract identifier.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::WireGuard => "wireguard",
            Self::OpenVpn => "openvpn",
        }
    }

    /// Parses `"wireguard"` or `"openvpn"`.
    pub fn parse(raw: &str) -> Result<Self, NetworkError> {
        match raw {
            "wireguard" => Ok(Self::WireGuard),
            "openvpn" => Ok(Self::OpenVpn),
            other => Err(NetworkError::Validation(format!(
                "unsupported VPN kind `{other}` (expected `wireguard` or `openvpn`)"
            ))),
        }
    }

    /// Returns the systemd template unit name for a validated VPN profile.
    pub fn systemd_unit(&self, profile: &str) -> Result<String, NetworkError> {
        validate_vpn_profile_name(profile)?;
        match self {
            Self::WireGuard => Ok(format!("wg-quick@{profile}.service")),
            Self::OpenVpn => Ok(format!("openvpn-client@{profile}.service")),
        }
    }
}

/// Lifecycle actions supported on VPN systemd units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VpnServiceAction {
    Up,
    Down,
    Enable,
    Disable,
    Status,
}

impl VpnServiceAction {
    /// Returns the canonical kebab-case action name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Enable => "enable",
            Self::Disable => "disable",
            Self::Status => "status",
        }
    }

    /// Returns the corresponding `systemctl` verb.
    pub fn systemctl_verb(&self) -> &'static str {
        match self {
            Self::Up => "start",
            Self::Down => "stop",
            Self::Enable => "enable",
            Self::Disable => "disable",
            Self::Status => "is-active",
        }
    }

    /// Parses a mutating service action (`up|down|enable|disable`).
    pub fn parse_control(raw: &str) -> Result<Self, NetworkError> {
        match raw {
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            "enable" => Ok(Self::Enable),
            "disable" => Ok(Self::Disable),
            other => Err(NetworkError::Validation(format!(
                "unsupported VPN service action `{other}` (expected `up`, `down`, `enable`, or `disable`)"
            ))),
        }
    }
}

/// Validates a VPN profile name (`1..=32` ASCII chars matching `^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$`
/// with `".."` forbidden anywhere).
pub fn validate_vpn_profile_name(name: &str) -> Result<(), NetworkError> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return Err(NetworkError::Validation(format!(
            "VPN profile name `{name}` must be 1..=32 ASCII characters"
        )));
    }
    if !bytes[0].is_ascii_alphanumeric() {
        return Err(NetworkError::Validation(format!(
            "VPN profile name `{name}` must start with an ASCII letter or digit"
        )));
    }
    if !bytes[1..]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(NetworkError::Validation(format!(
            "VPN profile name `{name}` contains invalid characters"
        )));
    }
    if name.contains("..") {
        return Err(NetworkError::Validation(format!(
            "VPN profile name `{name}` must not contain `..`"
        )));
    }
    Ok(())
}

/// Structured manual-entry input for generating a WireGuard `.conf` profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireGuardManualConfig {
    pub address: String,
    pub private_key: String,
    #[serde(default)]
    pub dns: Vec<String>,
    pub peer_public_key: String,
    #[serde(default)]
    pub preshared_key: Option<String>,
    pub endpoint: String,
    pub allowed_ips: Vec<String>,
    #[serde(default)]
    pub persistent_keepalive: Option<u16>,
}

fn validate_wireguard_field<'a>(field: &str, value: &'a str) -> Result<&'a str, NetworkError> {
    if value
        .bytes()
        .any(|b| matches!(b, b'\r' | b'\n' | b'\0' | b'[' | b']'))
    {
        return Err(NetworkError::Validation(format!(
            "WireGuard `{field}` contains forbidden control or bracket characters"
        )));
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(NetworkError::Validation(format!(
            "WireGuard `{field}` must not be empty"
        )));
    }
    Ok(trimmed)
}

/// Validates a WireGuard `Endpoint` value (`host:port`, `ipv4:port`, or `[ipv6]:port`).
pub fn validate_wireguard_endpoint(value: &str) -> Result<&str, NetworkError> {
    if value.chars().any(char::is_control) {
        return Err(NetworkError::Validation(
            "WireGuard `endpoint` contains forbidden control characters".to_owned(),
        ));
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(NetworkError::Validation(
            "WireGuard `endpoint` must not be empty".to_owned(),
        ));
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(NetworkError::Validation(
            "WireGuard `endpoint` must not contain whitespace".to_owned(),
        ));
    }

    if let Ok(addr) = trimmed.parse::<SocketAddr>() {
        if addr.port() == 0 {
            return Err(NetworkError::Validation(
                "WireGuard `endpoint` port must be greater than 0".to_owned(),
            ));
        }
        return Ok(trimmed);
    }

    if trimmed.contains(['[', ']']) {
        return Err(NetworkError::Validation(format!(
            "WireGuard `endpoint` `{trimmed}` is not a valid bracketed IPv6 `SocketAddr`"
        )));
    }

    let Some((host, port_str)) = trimmed.rsplit_once(':') else {
        return Err(NetworkError::Validation(format!(
            "WireGuard `endpoint` `{trimmed}` must be in `host:port` form"
        )));
    };
    if host.is_empty()
        || host.contains(':')
        || host.starts_with(['.', '-'])
        || host.ends_with(['.', '-'])
        || host.contains("..")
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        return Err(NetworkError::Validation(format!(
            "WireGuard `endpoint` host `{host}` is invalid"
        )));
    }

    let port: u16 = port_str.parse().map_err(|_| {
        NetworkError::Validation(format!(
            "WireGuard `endpoint` port `{port_str}` is not a valid TCP/UDP port"
        ))
    })?;
    if port == 0 {
        return Err(NetworkError::Validation(
            "WireGuard `endpoint` port must be greater than 0".to_owned(),
        ));
    }

    Ok(trimmed)
}

/// Renders a validated `[Interface]` + `[Peer]` WireGuard `.conf` from manual entry fields.
pub fn render_wireguard_manual_config(cfg: &WireGuardManualConfig) -> Result<String, NetworkError> {
    let address = validate_wireguard_field("address", &cfg.address)?;
    let private_key = validate_wireguard_field("private_key", &cfg.private_key)?;
    let peer_public_key = validate_wireguard_field("peer_public_key", &cfg.peer_public_key)?;
    let endpoint = validate_wireguard_endpoint(&cfg.endpoint)?;

    if cfg.allowed_ips.is_empty() {
        return Err(NetworkError::Validation(
            "WireGuard `allowed_ips` must contain at least one CIDR entry".to_owned(),
        ));
    }
    let mut allowed_ips = Vec::with_capacity(cfg.allowed_ips.len());
    for entry in &cfg.allowed_ips {
        allowed_ips.push(validate_wireguard_field("allowed_ips", entry)?);
    }

    let mut dns_entries = Vec::with_capacity(cfg.dns.len());
    for entry in &cfg.dns {
        dns_entries.push(validate_wireguard_field("dns", entry)?);
    }

    let preshared_key = match cfg.preshared_key.as_deref() {
        Some(raw) => Some(validate_wireguard_field("preshared_key", raw)?),
        None => None,
    };

    let mut out = String::new();
    out.push_str("[Interface]\n");
    out.push_str("Address = ");
    out.push_str(address);
    out.push('\n');
    out.push_str("PrivateKey = ");
    out.push_str(private_key);
    out.push('\n');
    if !dns_entries.is_empty() {
        out.push_str("DNS = ");
        out.push_str(&dns_entries.join(", "));
        out.push('\n');
    }
    out.push('\n');
    out.push_str("[Peer]\n");
    out.push_str("PublicKey = ");
    out.push_str(peer_public_key);
    out.push('\n');
    if let Some(psk) = preshared_key {
        out.push_str("PresharedKey = ");
        out.push_str(psk);
        out.push('\n');
    }
    out.push_str("Endpoint = ");
    out.push_str(endpoint);
    out.push('\n');
    out.push_str("AllowedIPs = ");
    out.push_str(&allowed_ips.join(", "));
    out.push('\n');
    if let Some(keepalive) = cfg.persistent_keepalive {
        out.push_str(&format!("PersistentKeepalive = {keepalive}\n"));
    }

    validate_wireguard_conf(&out)?;
    Ok(out)
}

/// Structured manual-entry input for generating an OpenVPN `.ovpn` profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenVpnManualConfig {
    pub remote_host: String,
    pub remote_port: u16,
    pub proto: String,
    #[serde(default)]
    pub cipher: Option<String>,
    pub ca_cert_pem: String,
    #[serde(default)]
    pub client_cert_pem: Option<String>,
    #[serde(default)]
    pub client_key_pem: Option<String>,
    #[serde(default)]
    pub tls_auth_key: Option<String>,
}

fn validate_openvpn_single_line<'a>(field: &str, value: &'a str) -> Result<&'a str, NetworkError> {
    if value
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(NetworkError::Validation(format!(
            "OpenVPN `{field}` must not contain control characters or whitespace"
        )));
    }
    if value.is_empty() {
        return Err(NetworkError::Validation(format!(
            "OpenVPN `{field}` must not be empty"
        )));
    }
    Ok(value)
}

fn validate_openvpn_pem_block<'a>(field: &str, value: &'a str) -> Result<&'a str, NetworkError> {
    if value.as_bytes().contains(&0) {
        return Err(NetworkError::Validation(format!(
            "OpenVPN `{field}` must not contain NUL bytes"
        )));
    }
    if value.contains('<') || value.contains('>') {
        return Err(NetworkError::Validation(format!(
            "OpenVPN `{field}` must not contain angle brackets or inline tags"
        )));
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(NetworkError::Validation(format!(
            "OpenVPN `{field}` must not be empty"
        )));
    }
    Ok(trimmed)
}

/// Renders a validated OpenVPN `.ovpn` profile from manual entry fields.
pub fn render_openvpn_manual_config(cfg: &OpenVpnManualConfig) -> Result<String, NetworkError> {
    if cfg.remote_port == 0 {
        return Err(NetworkError::Validation(
            "OpenVPN `remote_port` must be greater than 0".to_owned(),
        ));
    }

    let remote_host = validate_openvpn_single_line("remote_host", &cfg.remote_host)?;
    let proto = validate_openvpn_single_line("proto", &cfg.proto)?;
    if !matches!(proto, "udp" | "tcp" | "udp4" | "udp6" | "tcp-client") {
        return Err(NetworkError::Validation(format!(
            "OpenVPN `proto` `{proto}` must be one of udp, tcp, udp4, udp6, tcp-client"
        )));
    }

    let cipher = match cfg.cipher.as_deref() {
        Some(raw) => Some(validate_openvpn_single_line("cipher", raw)?),
        None => None,
    };

    let ca_cert = validate_openvpn_pem_block("ca_cert_pem", &cfg.ca_cert_pem)?;
    let client_cert = match cfg.client_cert_pem.as_deref() {
        Some(raw) => Some(validate_openvpn_pem_block("client_cert_pem", raw)?),
        None => None,
    };
    let client_key = match cfg.client_key_pem.as_deref() {
        Some(raw) => Some(validate_openvpn_pem_block("client_key_pem", raw)?),
        None => None,
    };
    let tls_auth = match cfg.tls_auth_key.as_deref() {
        Some(raw) => Some(validate_openvpn_pem_block("tls_auth_key", raw)?),
        None => None,
    };

    let mut out = String::new();
    out.push_str("client\n");
    out.push_str("dev tun\n");
    out.push_str("proto ");
    out.push_str(proto);
    out.push('\n');
    out.push_str(&format!("remote {remote_host} {}\n", cfg.remote_port));
    if let Some(cipher_name) = cipher {
        out.push_str("cipher ");
        out.push_str(cipher_name);
        out.push('\n');
    }
    out.push_str("<ca>\n");
    out.push_str(ca_cert);
    out.push_str("\n</ca>\n");
    if let Some(cert) = client_cert {
        out.push_str("<cert>\n");
        out.push_str(cert);
        out.push_str("\n</cert>\n");
    }
    if let Some(key) = client_key {
        out.push_str("<key>\n");
        out.push_str(key);
        out.push_str("\n</key>\n");
    }
    if let Some(ta) = tls_auth {
        out.push_str("<tls-auth>\n");
        out.push_str(ta);
        out.push_str("\n</tls-auth>\n");
    }

    validate_openvpn_conf(&out)?;
    Ok(out)
}

/// Validates a raw WireGuard `.conf` profile, rejecting shell-hook directives.
pub fn validate_wireguard_conf(raw: &str) -> Result<(), NetworkError> {
    if raw.is_empty() || raw.len() > MAX_VPN_CONFIG_BYTES {
        return Err(NetworkError::Validation(format!(
            "WireGuard config must be between 1 and {MAX_VPN_CONFIG_BYTES} bytes"
        )));
    }
    if raw.as_bytes().contains(&0) {
        return Err(NetworkError::Validation(
            "WireGuard config must not contain NUL bytes".to_owned(),
        ));
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Section {
        None,
        Interface,
        Peer,
        Other,
    }

    let mut current = Section::None;
    let mut has_interface = false;
    let mut has_peer = false;
    let mut has_private_key = false;
    let mut has_public_key = false;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section_name = &line[1..line.len() - 1];
            if section_name.eq_ignore_ascii_case("interface") {
                current = Section::Interface;
                has_interface = true;
            } else if section_name.eq_ignore_ascii_case("peer") {
                current = Section::Peer;
                has_peer = true;
            } else {
                current = Section::Other;
            }
            continue;
        }

        if let Some((raw_key, raw_val)) = line.split_once('=') {
            let key = raw_key.trim();
            let val = raw_val.trim();
            if key.eq_ignore_ascii_case("preup")
                || key.eq_ignore_ascii_case("postup")
                || key.eq_ignore_ascii_case("predown")
                || key.eq_ignore_ascii_case("postdown")
            {
                return Err(NetworkError::Validation(format!(
                    "WireGuard hook directive `{key}` is forbidden for security reasons"
                )));
            }
            if current == Section::Interface
                && key.eq_ignore_ascii_case("privatekey")
                && !val.is_empty()
            {
                has_private_key = true;
            }
            if current == Section::Peer && key.eq_ignore_ascii_case("publickey") && !val.is_empty()
            {
                has_public_key = true;
            }
        }
    }

    if !has_interface {
        return Err(NetworkError::Validation(
            "WireGuard config is missing `[Interface]` section".to_owned(),
        ));
    }
    if !has_peer {
        return Err(NetworkError::Validation(
            "WireGuard config is missing `[Peer]` section".to_owned(),
        ));
    }
    if !has_private_key {
        return Err(NetworkError::Validation(
            "WireGuard config is missing `PrivateKey` under `[Interface]`".to_owned(),
        ));
    }
    if !has_public_key {
        return Err(NetworkError::Validation(
            "WireGuard config is missing `PublicKey` under `[Peer]`".to_owned(),
        ));
    }

    Ok(())
}

const BLOCKED_OPENVPN_DIRECTIVES: &[&str] = &[
    "script-security",
    "up",
    "down",
    "route-up",
    "route-pre-down",
    "ipchange",
    "client-connect",
    "client-disconnect",
    "learn-address",
    "tls-verify",
    "auth-user-pass-verify",
    "plugin",
    "config",
    "tls-crypt-v2-verify",
    "management",
    "log",
    "log-append",
    "writepid",
    "status",
    "setenv",
    "setenv-safe",
    "cd",
    "chroot",
    "tmp-dir",
    "genkey",
    "memstats",
    "ifconfig-pool-persist",
];

const ALLOWED_OPENVPN_OPAQUE_TAGS: &[&str] = &[
    "ca",
    "cert",
    "key",
    "extra-certs",
    "tls-auth",
    "tls-crypt",
    "tls-crypt-v2",
    "crl-verify",
    "dh",
    "pkcs12",
    "secret",
    "http-proxy-user-pass",
];

fn validate_openvpn_directive_line(line: &str) -> Result<bool, NetworkError> {
    let mut parts = line.split([' ', '\t']).filter(|part| !part.is_empty());
    let Some(first) = parts.next() else {
        return Ok(false);
    };
    let stripped = first.strip_prefix("--").unwrap_or(first);
    if stripped.is_empty()
        || !stripped
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(NetworkError::Validation(format!(
            "OpenVPN directive token `{first}` contains forbidden quoting, escaping, or invalid characters"
        )));
    }
    let normalized = stripped.to_ascii_lowercase();

    if BLOCKED_OPENVPN_DIRECTIVES.contains(&normalized.as_str())
        || normalized.starts_with("management-")
    {
        return Err(NetworkError::Validation(format!(
            "OpenVPN directive `{first}` is forbidden for security reasons"
        )));
    }

    let is_remote = normalized == "remote"
        && parts
            .next()
            .is_some_and(|arg| !arg.starts_with('#') && !arg.starts_with(';'));
    Ok(is_remote)
}

/// Validates a raw OpenVPN `.ovpn` profile, rejecting dangerous directives, obfuscated tokens,
/// and unknown inline tags while validating `<connection>` blocks.
pub fn validate_openvpn_conf(raw: &str) -> Result<(), NetworkError> {
    if raw.is_empty() || raw.len() > MAX_VPN_CONFIG_BYTES {
        return Err(NetworkError::Validation(format!(
            "OpenVPN config must be between 1 and {MAX_VPN_CONFIG_BYTES} bytes"
        )));
    }
    if let Some(byte) = raw
        .bytes()
        .find(|&b| (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 0x7f)
    {
        return Err(NetworkError::Validation(format!(
            "OpenVPN config must not contain ASCII control byte 0x{byte:02x}"
        )));
    }

    let mut in_opaque_tag: Option<&str> = None;
    let mut in_connection = false;
    let mut has_remote = false;

    for raw_line in raw.lines() {
        let line = raw_line.trim_matches([' ', '\t', '\r']);
        if let Some(tag) = in_opaque_tag {
            if line == format!("</{tag}>") {
                in_opaque_tag = None;
            } else if line.starts_with('<') {
                return Err(NetworkError::Validation(format!(
                    "OpenVPN config contains nested or mismatched inline tag `{line}` inside `<{tag}>`"
                )));
            }
            continue;
        }

        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }

        if line.starts_with("</") && line.ends_with('>') {
            if in_connection && line == "</connection>" {
                in_connection = false;
                continue;
            }
            return Err(NetworkError::Validation(format!(
                "OpenVPN config contains stray closing tag `{line}`"
            )));
        }

        if line.starts_with('<') && line.ends_with('>') && line.len() > 2 {
            if in_connection {
                return Err(NetworkError::Validation(format!(
                    "OpenVPN config does not allow nested inline tag `{line}` inside `<connection>`"
                )));
            }
            if line == "<connection>" {
                in_connection = true;
                continue;
            }
            let tag_name = &line[1..line.len() - 1];
            if ALLOWED_OPENVPN_OPAQUE_TAGS.contains(&tag_name) {
                in_opaque_tag = Some(tag_name);
                continue;
            }
            return Err(NetworkError::Validation(format!(
                "OpenVPN config contains unknown inline tag `{line}`"
            )));
        }

        if validate_openvpn_directive_line(line)? {
            has_remote = true;
        }
    }

    if let Some(tag) = in_opaque_tag {
        return Err(NetworkError::Validation(format!(
            "OpenVPN config has unclosed inline `<{tag}>` block"
        )));
    }
    if in_connection {
        return Err(NetworkError::Validation(
            "OpenVPN config has unclosed `<connection>` block".to_owned(),
        ));
    }
    if !has_remote {
        return Err(NetworkError::Validation(
            "OpenVPN config is missing a `remote` directive".to_owned(),
        ));
    }

    Ok(())
}

/// Reads UTF-8 VPN configuration data from any reader, rejecting empty or >64 KiB inputs.
pub fn read_vpn_reader_capped<R: Read>(reader: R) -> Result<String, NetworkError> {
    let mut buf = Vec::new();
    reader
        .take((MAX_VPN_CONFIG_BYTES + 1) as u64)
        .read_to_end(&mut buf)?;
    if buf.is_empty() {
        return Err(NetworkError::Validation(
            "VPN configuration input is empty".to_owned(),
        ));
    }
    if buf.len() > MAX_VPN_CONFIG_BYTES {
        return Err(NetworkError::Validation(format!(
            "VPN configuration exceeds maximum size of {MAX_VPN_CONFIG_BYTES} bytes"
        )));
    }
    String::from_utf8(buf).map_err(|_| {
        NetworkError::Validation("VPN configuration must be valid UTF-8 text".to_owned())
    })
}

/// Reads a VPN configuration file capped at `MAX_VPN_CONFIG_BYTES`.
pub fn read_vpn_file_capped(path: &Path) -> Result<String, NetworkError> {
    let file = File::open(path)?;
    read_vpn_reader_capped(file)
}

/// Validates and atomically installs a VPN profile into `dir/<profile>.conf` with `0o600` mode.
pub fn install_vpn_profile_in_dir(
    dir: &Path,
    kind: VpnKind,
    profile: &str,
    raw_config: &str,
) -> Result<PathBuf, NetworkError> {
    validate_vpn_profile_name(profile)?;
    match kind {
        VpnKind::WireGuard => validate_wireguard_conf(raw_config)?,
        VpnKind::OpenVpn => validate_openvpn_conf(raw_config)?,
    }

    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err(NetworkError::Validation(format!(
                    "VPN target directory `{}` must be a real directory",
                    dir.display()
                )));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir)?;
            #[cfg(unix)]
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        Err(err) => return Err(NetworkError::Io(err)),
    }

    let target = dir.join(format!("{profile}.conf"));
    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(NetworkError::Validation(format!(
                    "refusing to overwrite symlink target `{}`",
                    target.display()
                )));
            }
            if !meta.file_type().is_file() {
                return Err(NetworkError::Validation(format!(
                    "refusing to overwrite non-regular file `{}`",
                    target.display()
                )));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(NetworkError::Io(err)),
    }

    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".{profile}.tmp.{}.{seq}", std::process::id());
    let tmp_path = dir.join(tmp_name);

    let mut open_opts = OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    open_opts.mode(0o600);

    let write_res = (|| -> io::Result<()> {
        let mut file = open_opts.open(&tmp_path)?;
        file.write_all(raw_config.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(NetworkError::Io(err));
    }

    #[cfg(unix)]
    if let Err(err) = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600)) {
        let _ = fs::remove_file(&tmp_path);
        return Err(NetworkError::Io(err));
    }

    if let Err(err) = fs::rename(&tmp_path, &target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(NetworkError::Io(err));
    }

    Ok(target)
}

/// Removes `dir/<profile>.conf` if present, refusing symlink targets.
pub fn remove_vpn_profile_in_dir(dir: &Path, profile: &str) -> Result<bool, NetworkError> {
    validate_vpn_profile_name(profile)?;
    let target = dir.join(format!("{profile}.conf"));
    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(NetworkError::Validation(format!(
                    "refusing to remove symlink target `{}`",
                    target.display()
                )));
            }
            if !meta.file_type().is_file() {
                return Err(NetworkError::Validation(format!(
                    "refusing to remove non-regular file `{}`",
                    target.display()
                )));
            }
            fs::remove_file(&target)?;
            Ok(true)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(NetworkError::Io(err)),
    }
}

/// Sorted, validated VPN profile stems grouped by backend kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpnProfileList {
    pub wireguard: Vec<String>,
    pub openvpn: Vec<String>,
}

/// Lists sorted valid `<profile>` stems for regular `.conf` files in `dir`.
pub fn list_vpn_profiles_in_dir(dir: &Path, _kind: VpnKind) -> Result<Vec<String>, NetworkError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(NetworkError::Io(err)),
    };

    let mut profiles = Vec::new();
    for entry_res in entries {
        let entry = entry_res?;
        let file_type = entry.file_type()?;
        if !file_type.is_file() {
            continue;
        }
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        let Some(stem) = name_str.strip_suffix(".conf") else {
            continue;
        };
        if validate_vpn_profile_name(stem).is_ok() {
            profiles.push(stem.to_owned());
        }
    }

    profiles.sort();
    Ok(profiles)
}

/// Lists sorted, validated WireGuard and OpenVPN profile stems from the given directories.
pub fn list_vpn_profiles_from_dirs(
    wg_dir: &Path,
    ovpn_dir: &Path,
) -> Result<VpnProfileList, NetworkError> {
    let wireguard = list_vpn_profiles_in_dir(wg_dir, VpnKind::WireGuard)?;
    let openvpn = list_vpn_profiles_in_dir(ovpn_dir, VpnKind::OpenVpn)?;
    Ok(VpnProfileList { wireguard, openvpn })
}

/// Invokes `systemctl <start|stop|enable|disable|is-active> <unit>` for a VPN profile.
pub fn control_vpn_service(
    runner: &dyn CommandRunner,
    kind: VpnKind,
    profile: &str,
    action: VpnServiceAction,
) -> Result<(), NetworkError> {
    let unit = kind.systemd_unit(profile)?;
    let verb = action.systemctl_verb();
    let output = runner.run("systemctl", &[verb, &unit], None)?;
    if output.status_code != 0 {
        return Err(NetworkError::CommandFailed {
            command: format!("systemctl {verb} {unit}"),
            code: Some(output.status_code),
            stderr: output.stderr.trim().to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use crate::CommandOutput;

    use super::*;

    struct TestTempDir {
        path: PathBuf,
    }

    impl TestTempDir {
        fn new(label: &str) -> Self {
            let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "tycho-network-test-{label}-{}-{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create test temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestTempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[derive(Default)]
    struct MockRunner {
        calls: RefCell<Vec<(String, Vec<String>)>>,
    }

    impl CommandRunner for MockRunner {
        fn run(
            &self,
            program: &str,
            args: &[&str],
            _stdin: Option<&[u8]>,
        ) -> Result<CommandOutput, NetworkError> {
            self.calls.borrow_mut().push((
                program.to_owned(),
                args.iter().map(|s| (*s).to_owned()).collect(),
            ));
            Ok(CommandOutput {
                status_code: 0,
                stdout: String::new(),
                stderr: String::new(),
            })
        }
    }

    const SAMPLE_CA_PEM: &str =
        "-----BEGIN CERTIFICATE-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8A\n-----END CERTIFICATE-----";

    #[test]
    fn wireguard_and_openvpn_manual_and_upload_validation_blocks_hooks() {
        let wg_manual = WireGuardManualConfig {
            address: "198.51.100.2/32".to_owned(),
            private_key: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned(),
            dns: vec!["198.51.100.1".to_owned()],
            peer_public_key: "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=".to_owned(),
            preshared_key: None,
            endpoint: "203.0.113.10:51820".to_owned(),
            allowed_ips: vec!["0.0.0.0/0".to_owned()],
            persistent_keepalive: Some(25),
        };
        let rendered_wg =
            render_wireguard_manual_config(&wg_manual).expect("valid manual wireguard config");
        assert!(rendered_wg.contains("Address = 198.51.100.2/32"));
        assert!(rendered_wg.contains("Endpoint = 203.0.113.10:51820"));
        validate_wireguard_conf(&rendered_wg).expect("rendered wireguard config validates");

        let wg_post_up = format!("{rendered_wg}\nPostUp = /bin/sh -c id\n");
        assert!(validate_wireguard_conf(&wg_post_up).is_err());

        let wg_pre_down = format!("{rendered_wg}\npredown = /bin/sh -c id\n");
        assert!(validate_wireguard_conf(&wg_pre_down).is_err());

        let ovpn_manual = OpenVpnManualConfig {
            remote_host: "vpn.example.com".to_owned(),
            remote_port: 1194,
            proto: "udp".to_owned(),
            cipher: Some("AES-256-GCM".to_owned()),
            ca_cert_pem: SAMPLE_CA_PEM.to_owned(),
            client_cert_pem: None,
            client_key_pem: None,
            tls_auth_key: None,
        };
        let rendered_ovpn =
            render_openvpn_manual_config(&ovpn_manual).expect("valid manual openvpn config");
        assert!(rendered_ovpn.contains("remote vpn.example.com 1194"));
        assert!(rendered_ovpn.contains("proto udp"));
        validate_openvpn_conf(&rendered_ovpn).expect("rendered openvpn config validates");

        let ovpn_script_sec = format!("{rendered_ovpn}\nscript-security 2\n");
        assert!(validate_openvpn_conf(&ovpn_script_sec).is_err());

        let ovpn_up = format!("{rendered_ovpn}\nup /bin/sh\n");
        assert!(validate_openvpn_conf(&ovpn_up).is_err());

        let ovpn_plugin = format!("{rendered_ovpn}\nplugin /tmp/evil.so\n");
        assert!(validate_openvpn_conf(&ovpn_plugin).is_err());
    }

    #[test]
    fn openvpn_validator_blocks_config_quoted_directives_file_writes_and_accepts_connection_blocks()
    {
        let base =
            format!("client\ndev tun\nremote vpn.example.com 1194\n<ca>\n{SAMPLE_CA_PEM}\n</ca>\n");
        validate_openvpn_conf(&base).expect("base openvpn config validates");

        // (a) `config` include directive
        assert!(validate_openvpn_conf(&format!("{base}config /tmp/evil.ovpn\n")).is_err());

        // (b) quoted / backslash-escaped / double-dash quoted directive names
        for obfuscated in [
            "\"script-security\" 2",
            "'up' /tmp/pwn.sh",
            "u\\p /tmp/pwn.sh",
            "--\"plugin\" /tmp/evil.so",
        ] {
            assert!(
                validate_openvpn_conf(&format!("{base}{obfuscated}\n")).is_err(),
                "expected obfuscated directive `{obfuscated}` to be rejected"
            );
        }

        // (c) privileged file-write, management, chroot, env, and verification directives
        for blocked in [
            "tls-crypt-v2-verify /tmp/verify.sh",
            "management 127.0.0.1 7505",
            "management-up-down",
            "log /etc/cron.d/pwn",
            "log-append /etc/cron.d/pwn",
            "writepid /tmp/ovpn.pid",
            "status /tmp/ovpn.status",
            "setenv FOO bar",
            "setenv-safe FOO bar",
            "cd /etc",
            "chroot /tmp/jail",
            "tmp-dir /tmp",
        ] {
            assert!(
                validate_openvpn_conf(&format!("{base}{blocked}\n")).is_err(),
                "expected blocked directive `{blocked}` to be rejected"
            );
        }

        // (d) unknown inline tag and blocked directive inside `<connection>`
        let unknown_tag = format!("{base}<evil>\nremote ignored.example.com 1194\n</evil>\n");
        assert!(validate_openvpn_conf(&unknown_tag).is_err());

        let blocked_in_conn = format!(
            "client\ndev tun\n<connection>\nremote vpn.example.com 1194\nup /tmp/pwn.sh\n</connection>\n<ca>\n{SAMPLE_CA_PEM}\n</ca>\n"
        );
        assert!(validate_openvpn_conf(&blocked_in_conn).is_err());

        let nested_in_conn = format!(
            "client\ndev tun\n<connection>\nremote vpn.example.com 1194\n<ca>\n{SAMPLE_CA_PEM}\n</ca>\n</connection>\n"
        );
        assert!(validate_openvpn_conf(&nested_in_conn).is_err());

        let unclosed_conn = "client\ndev tun\n<connection>\nremote vpn.example.com 1194\n";
        assert!(validate_openvpn_conf(unclosed_conn).is_err());

        let stray_close = format!("{base}</connection>\n");
        assert!(validate_openvpn_conf(&stray_close).is_err());

        // (e) valid `.ovpn` profile whose only `remote` is inside `<connection>` alongside `<ca>`
        let valid_conn = format!(
            "client\ndev tun\n<connection>\nremote vpn.example.com 1194 udp\n</connection>\n<ca>\n{SAMPLE_CA_PEM}\n</ca>\n"
        );
        validate_openvpn_conf(&valid_conn).expect("valid <connection> block profile validates");
    }

    #[test]
    fn openvpn_validator_rejects_spaced_unicode_tags_nested_opaque_tags_and_file_write_directives()
    {
        // (a) spaced inline tag bypass attempt with `ignore-unknown-option <`
        let spaced_tag = concat!(
            "ignore-unknown-option <\n",
            "< ca >\n",
            "script-security 2\n",
            "up /bin/id\n",
            "<ca>\n",
            "CERT\n",
            "</ca>\n",
            "remote 192.0.2.1 1194\n",
        );
        assert!(matches!(
            validate_openvpn_conf(spaced_tag),
            Err(NetworkError::Validation(_))
        ));

        // (b) non-ASCII whitespace prefixed inline tag
        let unicode_ws_tag = "\u{00A0}<ca>\nscript-security 2\n</ca>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(unicode_ws_tag),
            Err(NetworkError::Validation(_))
        ));

        // (c) uppercase inline tags and mismatched closing tag
        let uppercase_tag = "<CA>\nCERT\n</CA>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(uppercase_tag),
            Err(NetworkError::Validation(_))
        ));
        let mismatched_close = "<ca>\nCERT\n</CA>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(mismatched_close),
            Err(NetworkError::Validation(_))
        ));

        // (d) nested `<` tag inside opaque block
        let nested_opaque = "<ca>\n<cert>\n</ca>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(nested_opaque),
            Err(NetworkError::Validation(_))
        ));

        // (e) arbitrary file-writing directives
        for directive in [
            "genkey secret /tmp/out",
            "--genkey secret /tmp/out",
            "memstats /tmp/out",
            "ifconfig-pool-persist /tmp/out",
        ] {
            let cfg = format!("remote 192.0.2.1 1194\n{directive}\n");
            assert!(
                matches!(
                    validate_openvpn_conf(&cfg),
                    Err(NetworkError::Validation(_))
                ),
                "expected directive `{directive}` to be rejected"
            );
        }

        // Valid profile with `ignore-unknown-option block-outside-dns`, `<connection>`, and `<ca>`
        let valid = concat!(
            "ignore-unknown-option block-outside-dns\n",
            "<connection>\n",
            "remote 192.0.2.1 1194\n",
            "</connection>\n",
            "<ca>\n",
            "-----BEGIN CERTIFICATE-----\n",
            "AAAA\n",
            "-----END CERTIFICATE-----\n",
            "</ca>\n",
        );
        assert!(validate_openvpn_conf(valid).is_ok());
    }

    #[test]
    fn openvpn_validator_rejects_vt_ff_and_control_char_opaque_tag_bypass() {
        let vt_opaque_bypass =
            "<ca>\n\x0b</ca>\nscript-security 2\nup /bin/id\n</ca>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(vt_opaque_bypass),
            Err(NetworkError::Validation(_))
        ));

        let ff_opaque_bypass =
            "<ca>\n\x0c</ca>\nscript-security 2\nup /bin/id\n</ca>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(ff_opaque_bypass),
            Err(NetworkError::Validation(_))
        ));

        for directive_prefixed in [
            "\x0bremote 192.0.2.1 1194\n",
            "\x0cremote 192.0.2.1 1194\n",
            "remote 192.0.2.1 1194\n\x0bclient\n",
            "remote 192.0.2.1 1194\n\x0cclient\n",
        ] {
            assert!(
                matches!(
                    validate_openvpn_conf(directive_prefixed),
                    Err(NetworkError::Validation(_))
                ),
                "expected control-prefixed directive to be rejected"
            );
        }

        let esc_in_ca = "<ca>\nCERT\x1bDATA\n</ca>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(esc_in_ca),
            Err(NetworkError::Validation(_))
        ));

        let del_in_ca = "<ca>\nCERT\x7fDATA\n</ca>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(del_in_ca),
            Err(NetworkError::Validation(_))
        ));

        let nul_in_ca = "<ca>\nCERT\x00DATA\n</ca>\nremote 192.0.2.1 1194\n";
        assert!(matches!(
            validate_openvpn_conf(nul_in_ca),
            Err(NetworkError::Validation(_))
        ));

        let valid_tab_crlf = concat!(
            "\tclient\r\n",
            "\tremote 192.0.2.1 1194\r\n",
            "<ca>\r\n",
            "-----BEGIN CERTIFICATE-----\r\n",
            "\tAAAA\r\n",
            "-----END CERTIFICATE-----\r\n",
            "</ca>\r\n",
        );
        assert!(validate_openvpn_conf(valid_tab_crlf).is_ok());
    }

    #[test]
    fn wireguard_manual_config_accepts_ipv6_endpoints_and_rejects_malformed_brackets() {
        let base_cfg = |endpoint: &str| WireGuardManualConfig {
            address: "198.51.100.2/32".to_owned(),
            private_key: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned(),
            dns: vec!["198.51.100.1".to_owned()],
            peer_public_key: "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=".to_owned(),
            preshared_key: None,
            endpoint: endpoint.to_owned(),
            allowed_ips: vec!["0.0.0.0/0".to_owned()],
            persistent_keepalive: Some(25),
        };

        for valid_endpoint in [
            "[2001:db8::1]:51820",
            "203.0.113.10:51820",
            "vpn.example.com:51820",
        ] {
            let rendered = render_wireguard_manual_config(&base_cfg(valid_endpoint))
                .expect("valid endpoint renders");
            assert!(
                rendered.contains(&format!("Endpoint = {valid_endpoint}")),
                "rendered config missing endpoint `{valid_endpoint}`"
            );
            validate_wireguard_conf(&rendered).expect("rendered config validates");
        }

        for invalid_endpoint in [
            "[2001:db8::1]:0",
            "[2001:db8::1]",
            "[not-an-ip]:51820",
            "2001:db8::1:51820",
            "[Peer]\nPostUp = id",
        ] {
            assert!(
                render_wireguard_manual_config(&base_cfg(invalid_endpoint)).is_err(),
                "expected invalid endpoint `{invalid_endpoint}` to be rejected"
            );
        }

        let mut bad_address = base_cfg("[2001:db8::1]:51820");
        bad_address.address = "198.51.100.2/32[Peer]".to_owned();
        assert!(render_wireguard_manual_config(&bad_address).is_err());

        let mut bad_key = base_cfg("[2001:db8::1]:51820");
        bad_key.private_key = "[bad]key".to_owned();
        assert!(render_wireguard_manual_config(&bad_key).is_err());
    }

    #[test]
    fn vpn_profile_install_enforces_0600_and_rejects_traversal_and_symlinks() {
        let tmp = TestTempDir::new("install");
        let vpn_dir = tmp.path().join("wireguard");

        let wg_conf = render_wireguard_manual_config(&WireGuardManualConfig {
            address: "198.51.100.2/32".to_owned(),
            private_key: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned(),
            dns: Vec::new(),
            peer_public_key: "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=".to_owned(),
            preshared_key: None,
            endpoint: "203.0.113.10:51820".to_owned(),
            allowed_ips: vec!["198.51.100.0/24".to_owned()],
            persistent_keepalive: None,
        })
        .expect("valid wg conf");

        let installed =
            install_vpn_profile_in_dir(&vpn_dir, VpnKind::WireGuard, "office", &wg_conf)
                .expect("install profile");
        assert_eq!(installed, vpn_dir.join("office.conf"));

        #[cfg(unix)]
        {
            let mode = fs::metadata(&installed)
                .expect("stat installed profile")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        let listed = list_vpn_profiles_in_dir(&vpn_dir, VpnKind::WireGuard).expect("list profiles");
        assert_eq!(listed, vec!["office".to_owned()]);

        let removed =
            remove_vpn_profile_in_dir(&vpn_dir, "office").expect("remove existing profile");
        assert!(removed);
        assert!(list_vpn_profiles_in_dir(&vpn_dir, VpnKind::WireGuard)
            .expect("list empty")
            .is_empty());

        for invalid in ["../escape", ".hidden", "-flag", "a@b", "foo..bar", ""] {
            assert!(
                validate_vpn_profile_name(invalid).is_err(),
                "expected invalid profile name `{invalid}` to fail"
            );
            assert!(
                install_vpn_profile_in_dir(&vpn_dir, VpnKind::WireGuard, invalid, &wg_conf)
                    .is_err()
            );
        }

        let oversized = format!("{wg_conf}\n# {}\n", "x".repeat(MAX_VPN_CONFIG_BYTES));
        assert!(oversized.len() > MAX_VPN_CONFIG_BYTES);
        assert!(
            install_vpn_profile_in_dir(&vpn_dir, VpnKind::WireGuard, "oversize", &oversized)
                .is_err()
        );
        let oversized_path = tmp.path().join("oversize.conf");
        fs::write(&oversized_path, &oversized).expect("write oversized file");
        assert!(read_vpn_file_capped(&oversized_path).is_err());

        #[cfg(unix)]
        {
            let outside_target = tmp.path().join("outside.txt");
            fs::write(&outside_target, "untouched").expect("write outside target");
            let symlink_path = vpn_dir.join("linked.conf");
            std::os::unix::fs::symlink(&outside_target, &symlink_path).expect("create symlink");

            assert!(
                install_vpn_profile_in_dir(&vpn_dir, VpnKind::WireGuard, "linked", &wg_conf)
                    .is_err()
            );
            assert_eq!(
                fs::read_to_string(&outside_target).expect("read outside target"),
                "untouched"
            );
            assert!(remove_vpn_profile_in_dir(&vpn_dir, "linked").is_err());
        }
    }

    #[test]
    fn vpn_service_control_invokes_exact_systemd_units() {
        let runner = MockRunner::default();

        control_vpn_service(&runner, VpnKind::WireGuard, "office", VpnServiceAction::Up)
            .expect("wg up");
        control_vpn_service(
            &runner,
            VpnKind::WireGuard,
            "office",
            VpnServiceAction::Down,
        )
        .expect("wg down");
        control_vpn_service(&runner, VpnKind::OpenVpn, "corp", VpnServiceAction::Enable)
            .expect("ovpn enable");
        control_vpn_service(&runner, VpnKind::OpenVpn, "corp", VpnServiceAction::Disable)
            .expect("ovpn disable");

        let calls = runner.calls.borrow();
        assert_eq!(
            *calls,
            vec![
                (
                    "systemctl".to_owned(),
                    vec!["start".to_owned(), "wg-quick@office.service".to_owned()],
                ),
                (
                    "systemctl".to_owned(),
                    vec!["stop".to_owned(), "wg-quick@office.service".to_owned()],
                ),
                (
                    "systemctl".to_owned(),
                    vec![
                        "enable".to_owned(),
                        "openvpn-client@corp.service".to_owned(),
                    ],
                ),
                (
                    "systemctl".to_owned(),
                    vec![
                        "disable".to_owned(),
                        "openvpn-client@corp.service".to_owned(),
                    ],
                ),
            ]
        );
    }
}
