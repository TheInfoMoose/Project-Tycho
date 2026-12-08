use std::collections::HashSet;
use std::fs;
use std::net::IpAddr;
use std::path::{Component, Path};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::SharingError;

const ALLOWED_FTP_UNITS: &[&str] = &["vsftpd.service", "proftpd.service"];
const RESERVED_SAMBA_SECTIONS: &[&str] = &["global", "homes", "printers", "print$"];
const SENSITIVE_SYSTEM_DIRS: &[&str] = &[
    "/etc", "/proc", "/sys", "/dev", "/boot", "/root", "/usr", "/var/lib", "/bin", "/sbin", "/lib",
    "/lib64", "/run",
];

fn default_true() -> bool {
    true
}

fn default_slot_command() -> String {
    "wayvnc".to_string()
}

fn default_bind_address() -> String {
    "127.0.0.1".to_string()
}

fn default_vnc_port() -> u16 {
    5900
}

fn default_ssh_port() -> u16 {
    22
}

fn default_ftp_unit() -> String {
    "vsftpd.service".to_string()
}

fn default_ftp_port() -> u16 {
    21
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiscoverabilityConfig {
    pub mdns_enabled: bool,
    pub wsdd_enabled: bool,
    pub lan_cidr: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RemoteDesktopSlot {
    pub enabled: bool,
    #[serde(default = "default_slot_command")]
    pub slot_command: String,
    #[serde(default = "default_bind_address")]
    pub bind_address: String,
    #[serde(default = "default_vnc_port")]
    pub port: u16,
    pub extra_args: Vec<String>,
}

impl Default for RemoteDesktopSlot {
    fn default() -> Self {
        Self {
            enabled: false,
            slot_command: default_slot_command(),
            bind_address: default_bind_address(),
            port: default_vnc_port(),
            extra_args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SshSftpConfig {
    pub enabled: bool,
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    #[serde(default = "default_true")]
    pub sftp_enabled: bool,
}

impl Default for SshSftpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: default_ssh_port(),
            sftp_enabled: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FtpSlotConfig {
    pub enabled: bool,
    #[serde(default = "default_ftp_unit")]
    pub service_unit: String,
    #[serde(default = "default_ftp_port")]
    pub port: u16,
    #[serde(default = "default_true")]
    pub require_tls: bool,
}

impl Default for FtpSlotConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            service_unit: default_ftp_unit(),
            port: default_ftp_port(),
            require_tls: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmbShare {
    pub name: String,
    pub path: String,
    #[serde(default = "default_true")]
    pub read_only: bool,
    #[serde(default = "default_true")]
    pub browseable: bool,
    #[serde(default)]
    pub guest_ok: bool,
    #[serde(default)]
    pub valid_users: Vec<String>,
    #[serde(default)]
    pub comment: Option<String>,
}

impl Default for SmbShare {
    fn default() -> Self {
        Self {
            name: String::new(),
            path: String::new(),
            read_only: true,
            browseable: true,
            guest_ok: false,
            valid_users: Vec::new(),
            comment: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SmbConfig {
    pub enabled: bool,
    pub shares: Vec<SmbShare>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SharingConfig {
    pub discoverability: DiscoverabilityConfig,
    pub remote_desktop: RemoteDesktopSlot,
    pub ssh_sftp: SshSftpConfig,
    pub ftp: FtpSlotConfig,
    pub smb: SmbConfig,
}

pub fn validate_cidr(cidr: &str) -> Result<(), SharingError> {
    let mut parts = cidr.split('/');
    let ip_str = parts.next().unwrap_or("");
    let prefix_str = parts
        .next()
        .ok_or_else(|| SharingError::Validation(format!("CIDR missing '/prefix': {cidr}")))?;
    if parts.next().is_some() {
        return Err(SharingError::Validation(format!(
            "CIDR has multiple '/' separators: {cidr}"
        )));
    }
    if ip_str.is_empty() || prefix_str.is_empty() || !prefix_str.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(SharingError::Validation(format!(
            "CIDR has invalid address or prefix format: {cidr}"
        )));
    }
    let ip = IpAddr::from_str(ip_str)
        .map_err(|_| SharingError::Validation(format!("CIDR has invalid IP address: {cidr}")))?;
    let prefix = prefix_str
        .parse::<u8>()
        .map_err(|_| SharingError::Validation(format!("CIDR prefix out of range: {cidr}")))?;
    let max_prefix = match ip {
        IpAddr::V4(_) => 32,
        IpAddr::V6(_) => 128,
    };
    if prefix > max_prefix {
        return Err(SharingError::Validation(format!(
            "CIDR prefix /{prefix} exceeds maximum /{max_prefix}: {cidr}"
        )));
    }
    Ok(())
}

pub(crate) fn validate_remote_desktop_slot(slot: &RemoteDesktopSlot) -> Result<(), SharingError> {
    if slot.port == 0 {
        return Err(SharingError::Validation(
            "remote_desktop.port must be non-zero".to_string(),
        ));
    }
    if slot.slot_command.is_empty()
        || slot
            .slot_command
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(SharingError::Validation(format!(
            "remote_desktop.slot_command must be non-empty without whitespace or control chars: {:?}",
            slot.slot_command
        )));
    }
    if slot.bind_address.is_empty()
        || slot
            .bind_address
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(SharingError::Validation(format!(
            "remote_desktop.bind_address must be a valid IP address without whitespace or control chars: {:?}",
            slot.bind_address
        )));
    }
    IpAddr::from_str(&slot.bind_address).map_err(|_| {
        SharingError::Validation(format!(
            "remote_desktop.bind_address is not a valid IP address: {:?}",
            slot.bind_address
        ))
    })?;
    for arg in &slot.extra_args {
        if arg.chars().any(char::is_control) {
            return Err(SharingError::Validation(format!(
                "remote_desktop.extra_args entry contains control characters: {:?}",
                arg
            )));
        }
    }
    Ok(())
}

fn is_valid_share_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    if !bytes[0].is_ascii_alphanumeric() {
        return false;
    }
    if name.ends_with(' ') {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'.' | b'-'))
}

fn is_valid_unix_user(user: &str) -> bool {
    let bytes = user.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    if !(bytes[0].is_ascii_lowercase() || bytes[0] == b'_') {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

fn normalize_absolute_path(path: &str) -> String {
    let mut parts = Vec::new();
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        parts.push(segment);
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

fn validate_smb_share(share: &SmbShare) -> Result<(), SharingError> {
    if !is_valid_share_name(&share.name) {
        return Err(SharingError::Validation(format!(
            "invalid SMB share name {:?}: must match ^[A-Za-z0-9][A-Za-z0-9 _.-]{{0,31}}$ without trailing spaces",
            share.name
        )));
    }
    let lowered = share.name.trim().to_ascii_lowercase();
    if RESERVED_SAMBA_SECTIONS.contains(&lowered.as_str()) {
        return Err(SharingError::Validation(format!(
            "SMB share name {:?} is a reserved Samba section",
            share.name
        )));
    }

    if !share.path.starts_with('/') {
        return Err(SharingError::Validation(format!(
            "SMB share {:?} path must be absolute: {:?}",
            share.name, share.path
        )));
    }
    if share.path.chars().any(char::is_control) {
        return Err(SharingError::Validation(format!(
            "SMB share {:?} path must not contain control characters",
            share.name
        )));
    }
    if share.path.contains('\\') {
        return Err(SharingError::Validation(format!(
            "SMB share {:?} path must not contain backslashes: {:?}",
            share.name, share.path
        )));
    }
    if Path::new(&share.path)
        .components()
        .any(|c| matches!(c, Component::ParentDir))
        || share.path.split('/').any(|seg| seg == "..")
    {
        return Err(SharingError::Validation(format!(
            "SMB share {:?} path must not contain '..' traversal: {:?}",
            share.name, share.path
        )));
    }
    let normalized = normalize_absolute_path(&share.path);
    if normalized == "/" {
        return Err(SharingError::Validation(format!(
            "SMB share {:?} path cannot target '/'",
            share.name
        )));
    }
    for sensitive in SENSITIVE_SYSTEM_DIRS {
        if normalized == *sensitive
            || normalized
                .strip_prefix(sensitive)
                .is_some_and(|rest| rest.starts_with('/'))
        {
            return Err(SharingError::Validation(format!(
                "SMB share {:?} path targets sensitive system directory {sensitive}: {:?}",
                share.name, share.path
            )));
        }
    }

    for user in &share.valid_users {
        if !is_valid_unix_user(user) {
            return Err(SharingError::Validation(format!(
                "SMB share {:?} has invalid user {:?}: must match ^[a-z_][a-z0-9_-]{{0,31}}$",
                share.name, user
            )));
        }
    }
    if !share.guest_ok && share.valid_users.is_empty() {
        return Err(SharingError::Validation(format!(
            "SMB share {:?} must specify non-empty valid_users when guest_ok is false",
            share.name
        )));
    }

    if let Some(comment) = &share.comment {
        if comment.chars().any(char::is_control) {
            return Err(SharingError::Validation(format!(
                "SMB share {:?} comment must not contain control characters",
                share.name
            )));
        }
        if comment.trim_end().ends_with('\\') {
            return Err(SharingError::Validation(format!(
                "SMB share {:?} comment must not end with a trailing backslash",
                share.name
            )));
        }
    }

    Ok(())
}

pub(crate) fn validate_smb_config(smb: &SmbConfig) -> Result<(), SharingError> {
    let mut seen_names = HashSet::new();
    for share in &smb.shares {
        validate_smb_share(share)?;
        let key = share.name.trim().to_ascii_lowercase();
        if !seen_names.insert(key) {
            return Err(SharingError::Validation(format!(
                "duplicate SMB share name (case-insensitive): {:?}",
                share.name
            )));
        }
    }
    Ok(())
}

impl SharingConfig {
    pub fn validate(&self) -> Result<(), SharingError> {
        if let Some(cidr) = &self.discoverability.lan_cidr {
            validate_cidr(cidr)?;
        }
        validate_remote_desktop_slot(&self.remote_desktop)?;
        if self.ssh_sftp.port == 0 {
            return Err(SharingError::Validation(
                "ssh_sftp.port must be non-zero".to_string(),
            ));
        }
        if self.ftp.port == 0 {
            return Err(SharingError::Validation(
                "ftp.port must be non-zero".to_string(),
            ));
        }
        if !ALLOWED_FTP_UNITS.contains(&self.ftp.service_unit.as_str()) {
            return Err(SharingError::Validation(format!(
                "ftp.service_unit {:?} is not allowed; expected one of {:?}",
                self.ftp.service_unit, ALLOWED_FTP_UNITS
            )));
        }
        validate_smb_config(&self.smb)?;
        Ok(())
    }
}

pub fn load_sharing_config_from_str(raw: &str) -> Result<SharingConfig, SharingError> {
    let cfg: SharingConfig =
        toml::from_str(raw).map_err(|err| SharingError::ParseError(err.to_string()))?;
    cfg.validate()?;
    Ok(cfg)
}

pub fn load_sharing_config_file(path: &Path) -> Result<SharingConfig, SharingError> {
    let raw = fs::read_to_string(path)?;
    load_sharing_config_from_str(&raw)
}

pub fn render_samba_shares_conf(smb: &SmbConfig) -> Result<String, SharingError> {
    validate_smb_config(smb)?;
    let mut out = String::from("# Managed by tycho-sharing (/etc/samba/tycho-shares.conf)\n");
    for share in &smb.shares {
        out.push('\n');
        out.push('[');
        out.push_str(&share.name);
        out.push_str("]\n");
        out.push_str("    path = ");
        out.push_str(&share.path);
        out.push('\n');
        out.push_str("    read only = ");
        out.push_str(if share.read_only { "yes" } else { "no" });
        out.push('\n');
        out.push_str("    browseable = ");
        out.push_str(if share.browseable { "yes" } else { "no" });
        out.push('\n');
        out.push_str("    guest ok = ");
        out.push_str(if share.guest_ok { "yes" } else { "no" });
        out.push('\n');
        if !share.valid_users.is_empty() {
            out.push_str("    valid users = ");
            out.push_str(&share.valid_users.join(" "));
            out.push('\n');
        }
        if let Some(comment) = &share.comment {
            out.push_str("    comment = ");
            out.push_str(comment);
            out.push('\n');
        }
    }
    Ok(out)
}

pub fn render_resolved_mdns_conf(enabled: bool) -> String {
    let value = if enabled { "yes" } else { "no" };
    format!("[Resolve]\nMulticastDNS={value}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sharing_config_validates_shares_and_rejects_unsafe_paths_and_reserved_names() {
        let valid_toml = r#"
[discoverability]
mdns_enabled = true
wsdd_enabled = true
lan_cidr = "192.0.2.0/24"

[remote_desktop]
enabled = false
slot_command = "wayvnc"
bind_address = "127.0.0.1"
port = 5900
extra_args = []

[ssh_sftp]
enabled = true
port = 22
sftp_enabled = true

[ftp]
enabled = false
service_unit = "vsftpd.service"
port = 21
require_tls = true

[smb]
enabled = true

[[smb.shares]]
name = "Public"
path = "/srv/public"
read_only = true
browseable = true
guest_ok = false
valid_users = ["testuser"]
comment = "Shared files"
"#;

        let cfg = load_sharing_config_from_str(valid_toml).expect("valid config should parse");
        assert_eq!(
            cfg.discoverability.lan_cidr.as_deref(),
            Some("192.0.2.0/24")
        );
        assert_eq!(cfg.remote_desktop.slot_command, "wayvnc");
        assert_eq!(cfg.ftp.service_unit, "vsftpd.service");
        assert_eq!(cfg.smb.shares.len(), 1);
        assert_eq!(cfg.smb.shares[0].path, "/srv/public");
        assert_eq!(cfg.smb.shares[0].valid_users, vec!["testuser"]);

        // Reserved share names: global, homes
        for reserved in ["global", "Global", "homes", "HOMES", "printers", "print$"] {
            let mut bad = cfg.clone();
            bad.smb.shares[0].name = reserved.to_string();
            assert!(
                bad.validate().is_err(),
                "reserved share name {reserved} must be rejected"
            );
        }

        // Duplicate case-insensitive share names
        {
            let mut dup = cfg.clone();
            let mut second = dup.smb.shares[0].clone();
            second.name = "public".to_string();
            dup.smb.shares.push(second);
            assert!(dup.validate().is_err(), "duplicate names must be rejected");
        }

        // Traversal path (..)
        {
            let mut bad = cfg.clone();
            bad.smb.shares[0].path = "/srv/public/../secret".to_string();
            assert!(
                bad.validate().is_err(),
                "path with '..' traversal must be rejected"
            );
        }

        // Sensitive /etc path
        for unsafe_path in ["/", "/etc", "/etc/samba", "/proc/self", "/root/files"] {
            let mut bad = cfg.clone();
            bad.smb.shares[0].path = unsafe_path.to_string();
            assert!(
                bad.validate().is_err(),
                "sensitive path {unsafe_path} must be rejected"
            );
        }

        // Empty valid_users when guest_ok = false
        {
            let mut bad = cfg.clone();
            bad.smb.shares[0].guest_ok = false;
            bad.smb.shares[0].valid_users.clear();
            assert!(
                bad.validate().is_err(),
                "empty valid_users with guest_ok = false must be rejected"
            );
        }

        // Invalid CIDR
        for bad_cidr in [
            "192.0.2.0/33",
            "not-an-ip/24",
            "192.0.2.0",
            "2001:db8::/129",
        ] {
            let mut bad = cfg.clone();
            bad.discoverability.lan_cidr = Some(bad_cidr.to_string());
            assert!(
                bad.validate().is_err(),
                "invalid CIDR {bad_cidr} must be rejected"
            );
        }

        // Unwhitelisted FTP service unit
        {
            let mut bad = cfg.clone();
            bad.ftp.service_unit = "pure-ftpd.service".to_string();
            assert!(
                bad.validate().is_err(),
                "unwhitelisted FTP unit must be rejected"
            );
        }
    }

    #[test]
    fn render_samba_shares_conf_emits_deterministic_stanzas() {
        let smb = SmbConfig {
            enabled: true,
            shares: vec![
                SmbShare {
                    name: "Public".to_string(),
                    path: "/srv/public".to_string(),
                    read_only: true,
                    browseable: true,
                    guest_ok: false,
                    valid_users: vec!["testuser".to_string()],
                    comment: None,
                },
                SmbShare {
                    name: "TeamDrop".to_string(),
                    path: "/srv/drop".to_string(),
                    read_only: false,
                    browseable: false,
                    guest_ok: false,
                    valid_users: vec!["testuser".to_string(), "guest_rw".to_string()],
                    comment: Some("Writable drop folder".to_string()),
                },
            ],
        };

        let rendered = render_samba_shares_conf(&smb).expect("render should succeed");
        let expected = "\
# Managed by tycho-sharing (/etc/samba/tycho-shares.conf)

[Public]
    path = /srv/public
    read only = yes
    browseable = yes
    guest ok = no
    valid users = testuser

[TeamDrop]
    path = /srv/drop
    read only = no
    browseable = no
    guest ok = no
    valid users = testuser guest_rw
    comment = Writable drop folder
";
        assert_eq!(rendered, expected);

        assert_eq!(
            render_resolved_mdns_conf(true),
            "[Resolve]\nMulticastDNS=yes\n"
        );
        assert_eq!(
            render_resolved_mdns_conf(false),
            "[Resolve]\nMulticastDNS=no\n"
        );
    }

    #[test]
    fn smb_validation_rejects_merged_usr_run_backslash_and_trailing_space() {
        let base_share = SmbShare {
            name: "Public".to_string(),
            path: "/srv/public".to_string(),
            read_only: true,
            browseable: true,
            guest_ok: false,
            valid_users: vec!["testuser".to_string()],
            comment: Some("Shared files".to_string()),
        };

        let make_cfg = |shares: Vec<SmbShare>| SharingConfig {
            smb: SmbConfig {
                enabled: true,
                shares,
            },
            ..SharingConfig::default()
        };

        // (a) Merged-usr system directories and /run
        for unsafe_path in [
            "/bin",
            "/bin/sh",
            "/sbin",
            "/lib",
            "/lib/systemd",
            "/lib64",
            "/run",
            "/run/dbus",
        ] {
            let mut share = base_share.clone();
            share.path = unsafe_path.to_string();
            let err = make_cfg(vec![share])
                .validate()
                .expect_err("merged-usr or /run path must be rejected");
            assert!(
                matches!(err, SharingError::Validation(_)),
                "expected Validation error for {unsafe_path}, got {err:?}"
            );
        }

        // (b) Backslash line-continuation in path and comment
        for bad_path in ["/srv/public\\", "/srv/public\\ "] {
            let mut share = base_share.clone();
            share.path = bad_path.to_string();
            let err = make_cfg(vec![share])
                .validate()
                .expect_err("path with backslash must be rejected");
            assert!(
                matches!(err, SharingError::Validation(_)),
                "expected Validation error for {bad_path:?}, got {err:?}"
            );
        }

        for bad_comment in ["Shared \\", "Shared \\   "] {
            let mut share = base_share.clone();
            share.comment = Some(bad_comment.to_string());
            let err = make_cfg(vec![share])
                .validate()
                .expect_err("comment ending with backslash must be rejected");
            assert!(
                matches!(err, SharingError::Validation(_)),
                "expected Validation error for {bad_comment:?}, got {err:?}"
            );
        }

        // (c) Trailing whitespace in share names and duplicate with trailing space
        for bad_name in ["Public ", "global "] {
            let mut share = base_share.clone();
            share.name = bad_name.to_string();
            let err = make_cfg(vec![share])
                .validate()
                .expect_err("share name with trailing space must be rejected");
            assert!(
                matches!(err, SharingError::Validation(_)),
                "expected Validation error for {bad_name:?}, got {err:?}"
            );
        }

        {
            let mut dup = base_share.clone();
            dup.name = "Public ".to_string();
            let err = make_cfg(vec![base_share.clone(), dup])
                .validate()
                .expect_err("duplicate share name with trailing space must be rejected");
            assert!(
                matches!(err, SharingError::Validation(_)),
                "expected Validation error for duplicate with trailing space, got {err:?}"
            );
        }

        // Valid share with internal space, normal path, and normal prose comment
        let valid_share = SmbShare {
            name: "Team Share".to_string(),
            path: "/srv/team".to_string(),
            read_only: true,
            browseable: true,
            guest_ok: false,
            valid_users: vec!["testuser".to_string()],
            comment: Some("Team files".to_string()),
        };
        make_cfg(vec![valid_share])
            .validate()
            .expect("valid share with internal space should be accepted");
    }
}
