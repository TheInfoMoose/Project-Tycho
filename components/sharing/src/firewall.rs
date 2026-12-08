use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::{
    load_sharing_config_from_str, render_resolved_mdns_conf, render_samba_shares_conf,
    validate_cidr, CommandRunner, SharingConfig, SharingError, SmbConfig,
};

pub const MAX_SHARING_CONFIG_BYTES: usize = 64 * 1024;

pub const ALLOWED_SHARING_UNITS: &[&str] = &[
    "systemd-resolved.service",
    "wsdd.service",
    "ssh.service",
    "sshd.service",
    "smbd.service",
    "vsftpd.service",
    "proftpd.service",
];

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FirewallProto {
    Tcp,
    Udp,
}

impl FirewallProto {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FirewallAction {
    Allow,
    DeleteAllow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UfwRuleSpec {
    pub service: String,
    pub port: u16,
    pub proto: FirewallProto,
    pub from_cidr: Option<String>,
    pub action: FirewallAction,
}

impl UfwRuleSpec {
    pub fn to_ufw_args(&self) -> Result<Vec<String>, SharingError> {
        if self.port == 0 {
            return Err(SharingError::Validation(format!(
                "firewall rule for service {:?} has invalid port 0",
                self.service
            )));
        }
        if let Some(cidr) = &self.from_cidr {
            validate_cidr(cidr)?;
        }

        let mut args = Vec::new();
        if self.action == FirewallAction::DeleteAllow {
            args.push("--force".to_string());
            args.push("delete".to_string());
        }

        let proto = self.proto.as_str();
        match &self.from_cidr {
            Some(cidr) => {
                args.push("allow".to_string());
                args.push("proto".to_string());
                args.push(proto.to_string());
                args.push("from".to_string());
                args.push(cidr.clone());
                args.push("to".to_string());
                args.push("any".to_string());
                args.push("port".to_string());
                args.push(self.port.to_string());
            }
            None => {
                args.push("allow".to_string());
                args.push(format!("{}/{proto}", self.port));
            }
        }

        Ok(args)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallPlan {
    pub rules: Vec<UfwRuleSpec>,
    pub requires_confirmation: bool,
    pub summary_lines: Vec<String>,
}

pub fn build_firewall_plan(cfg: &SharingConfig) -> Result<FirewallPlan, SharingError> {
    cfg.validate()?;

    let from_cidr = cfg.discoverability.lan_cidr.clone();
    let mut rules = Vec::new();

    if cfg.discoverability.mdns_enabled {
        rules.push(UfwRuleSpec {
            service: "mdns".to_string(),
            port: 5353,
            proto: FirewallProto::Udp,
            from_cidr: from_cidr.clone(),
            action: FirewallAction::Allow,
        });
    }

    if cfg.discoverability.wsdd_enabled {
        rules.push(UfwRuleSpec {
            service: "wsdd".to_string(),
            port: 3702,
            proto: FirewallProto::Udp,
            from_cidr: from_cidr.clone(),
            action: FirewallAction::Allow,
        });
        rules.push(UfwRuleSpec {
            service: "wsdd".to_string(),
            port: 5357,
            proto: FirewallProto::Tcp,
            from_cidr: from_cidr.clone(),
            action: FirewallAction::Allow,
        });
    }

    if cfg.remote_desktop.enabled {
        let bind_ip = IpAddr::from_str(&cfg.remote_desktop.bind_address).map_err(|_| {
            SharingError::Validation(format!(
                "remote_desktop.bind_address is not a valid IP address: {:?}",
                cfg.remote_desktop.bind_address
            ))
        })?;
        if !bind_ip.is_loopback() {
            rules.push(UfwRuleSpec {
                service: "remote-desktop".to_string(),
                port: cfg.remote_desktop.port,
                proto: FirewallProto::Tcp,
                from_cidr: from_cidr.clone(),
                action: FirewallAction::Allow,
            });
        }
    }

    if cfg.ssh_sftp.enabled {
        rules.push(UfwRuleSpec {
            service: "ssh".to_string(),
            port: cfg.ssh_sftp.port,
            proto: FirewallProto::Tcp,
            from_cidr: from_cidr.clone(),
            action: FirewallAction::Allow,
        });
    }

    if cfg.ftp.enabled {
        rules.push(UfwRuleSpec {
            service: "ftp".to_string(),
            port: cfg.ftp.port,
            proto: FirewallProto::Tcp,
            from_cidr: from_cidr.clone(),
            action: FirewallAction::Allow,
        });
    }

    if cfg.smb.enabled {
        rules.push(UfwRuleSpec {
            service: "smb".to_string(),
            port: 445,
            proto: FirewallProto::Tcp,
            from_cidr: from_cidr.clone(),
            action: FirewallAction::Allow,
        });
        rules.push(UfwRuleSpec {
            service: "smb".to_string(),
            port: 139,
            proto: FirewallProto::Tcp,
            from_cidr,
            action: FirewallAction::Allow,
        });
    }

    let mut summary_lines = Vec::with_capacity(rules.len());
    for rule in &rules {
        let args = rule.to_ufw_args()?;
        summary_lines.push(format!("{}: ufw {}", rule.service, args.join(" ")));
    }

    let requires_confirmation = !rules.is_empty();
    Ok(FirewallPlan {
        rules,
        requires_confirmation,
        summary_lines,
    })
}

pub fn apply_firewall_plan(
    runner: &dyn CommandRunner,
    plan: &FirewallPlan,
    confirmed: bool,
) -> Result<Vec<Vec<String>>, SharingError> {
    if !plan.rules.is_empty() && !confirmed {
        return Err(SharingError::ConfirmationRequired(
            "explicit user confirmation is required before applying ufw firewall rules".to_string(),
        ));
    }

    let mut executed = Vec::with_capacity(plan.rules.len());
    for rule in &plan.rules {
        let args = rule.to_ufw_args()?;
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = runner.run("ufw", &arg_refs)?;
        if out.status_code != 0 {
            return Err(SharingError::CommandFailed {
                command: format!("ufw {}", args.join(" ")),
                code: Some(out.status_code),
                stderr: out.stderr.trim().to_string(),
            });
        }
        executed.push(args);
    }

    Ok(executed)
}

pub fn read_sharing_config_reader_capped<R: Read>(
    reader: R,
) -> Result<SharingConfig, SharingError> {
    let mut buf = Vec::new();
    let limit = (MAX_SHARING_CONFIG_BYTES + 1) as u64;
    reader.take(limit).read_to_end(&mut buf)?;
    if buf.len() > MAX_SHARING_CONFIG_BYTES {
        return Err(SharingError::Validation(format!(
            "sharing config input exceeds maximum allowed size of {MAX_SHARING_CONFIG_BYTES} bytes"
        )));
    }
    let raw = String::from_utf8(buf).map_err(|err| {
        SharingError::ParseError(format!("sharing config input is not valid UTF-8: {err}"))
    })?;
    load_sharing_config_from_str(&raw)
}

fn ensure_not_symlink(path: &Path) -> Result<(), SharingError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(SharingError::Validation(format!(
                    "refusing to operate on symlink path: {}",
                    path.display()
                )));
            }
            Ok(())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(SharingError::Io(err)),
    }
}

fn atomic_write_file_0644(
    dir: &Path,
    filename: &str,
    contents: &str,
) -> Result<PathBuf, SharingError> {
    ensure_not_symlink(dir)?;
    fs::create_dir_all(dir)?;

    let target = dir.join(filename);
    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(SharingError::Validation(format!(
                    "refusing to write through symlink target: {}",
                    target.display()
                )));
            }
            if meta.is_dir() {
                return Err(SharingError::Validation(format!(
                    "refusing to overwrite directory target: {}",
                    target.display()
                )));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(SharingError::Io(err)),
    }

    let pid = std::process::id();
    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = dir.join(format!(".{filename}.tmp.{pid}.{seq}"));

    let write_result = (|| -> Result<(), SharingError> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&tmp_path)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o644))?;
        fs::rename(&tmp_path, &target)?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(target)
}

pub fn install_samba_shares_conf_in_dir(
    dir: &Path,
    smb: &SmbConfig,
) -> Result<PathBuf, SharingError> {
    let rendered = render_samba_shares_conf(smb)?;
    atomic_write_file_0644(dir, "tycho-shares.conf", &rendered)
}

pub fn install_resolved_mdns_conf_in_dir(
    dir: &Path,
    enabled: bool,
) -> Result<PathBuf, SharingError> {
    let rendered = render_resolved_mdns_conf(enabled);
    atomic_write_file_0644(dir, "60-tycho-mdns.conf", &rendered)
}

pub fn canonicalize_sharing_unit(unit: &str) -> Result<&'static str, SharingError> {
    match unit {
        "sshd.service" => Ok("ssh.service"),
        _ => ALLOWED_SHARING_UNITS
            .iter()
            .copied()
            .find(|&allowed| allowed == unit)
            .ok_or_else(|| {
                SharingError::Validation(format!(
                    "systemd unit {:?} is not in the sharing whitelist ({:?})",
                    unit, ALLOWED_SHARING_UNITS
                ))
            }),
    }
}

pub fn validate_sharing_unit(unit: &str) -> Result<(), SharingError> {
    canonicalize_sharing_unit(unit).map(|_| ())
}

pub fn control_sharing_service(
    runner: &dyn CommandRunner,
    unit: &str,
    enable: bool,
) -> Result<(), SharingError> {
    let canonical = canonicalize_sharing_unit(unit)?;
    let action = if enable { "enable" } else { "disable" };
    let out = runner.run("systemctl", &[action, "--now", canonical])?;
    if out.status_code != 0 {
        return Err(SharingError::CommandFailed {
            command: format!("systemctl {action} --now {canonical}"),
            code: Some(out.status_code),
            stderr: out.stderr.trim().to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CommandOutput, SmbShare};
    use std::cell::RefCell;
    use std::os::unix::fs::symlink;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct RecordingRunner {
        calls: RefCell<Vec<(String, Vec<String>)>>,
    }

    impl RecordingRunner {
        fn new() -> Self {
            Self {
                calls: RefCell::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<(String, Vec<String>)> {
            self.calls.borrow().clone()
        }
    }

    impl CommandRunner for RecordingRunner {
        fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, SharingError> {
            self.calls.borrow_mut().push((
                program.to_string(),
                args.iter().map(|s| (*s).to_string()).collect(),
            ));
            Ok(CommandOutput {
                status_code: 0,
                stdout: String::new(),
                stderr: String::new(),
            })
        }
    }

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let pid = std::process::id();
        let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("tycho-sharing-{label}-{pid}-{nanos}-{seq}"))
    }

    #[test]
    fn firewall_plan_derives_only_enabled_services_and_skips_loopback_vnc() {
        // (a) All-disabled config -> 0 rules & requires_confirmation == false
        let disabled_cfg = SharingConfig::default();
        let disabled_plan =
            build_firewall_plan(&disabled_cfg).expect("disabled config plan should succeed");
        assert!(disabled_plan.rules.is_empty());
        assert!(!disabled_plan.requires_confirmation);
        assert!(disabled_plan.summary_lines.is_empty());

        // (b) wayvnc bound to 127.0.0.1 -> no VNC firewall rule emitted
        let mut loopback_vnc_cfg = SharingConfig::default();
        loopback_vnc_cfg.remote_desktop.enabled = true;
        loopback_vnc_cfg.remote_desktop.bind_address = "127.0.0.1".to_string();
        loopback_vnc_cfg.remote_desktop.port = 5900;
        let loopback_plan =
            build_firewall_plan(&loopback_vnc_cfg).expect("loopback vnc plan should succeed");
        assert!(loopback_plan.rules.is_empty());
        assert!(!loopback_plan.requires_confirmation);

        // (c) mDNS + wsdd + non-loopback wayvnc (0.0.0.0) + SSH + SMB with lan_cidr = "192.0.2.0/24"
        let mut enabled_cfg = SharingConfig::default();
        enabled_cfg.discoverability.mdns_enabled = true;
        enabled_cfg.discoverability.wsdd_enabled = true;
        enabled_cfg.discoverability.lan_cidr = Some("192.0.2.0/24".to_string());
        enabled_cfg.remote_desktop.enabled = true;
        enabled_cfg.remote_desktop.bind_address = "0.0.0.0".to_string();
        enabled_cfg.remote_desktop.port = 5900;
        enabled_cfg.ssh_sftp.enabled = true;
        enabled_cfg.ssh_sftp.port = 22;
        enabled_cfg.smb.enabled = true;

        let plan = build_firewall_plan(&enabled_cfg).expect("enabled plan should succeed");
        assert!(plan.requires_confirmation);
        assert_eq!(plan.rules.len(), 7);
        assert_eq!(plan.summary_lines.len(), 7);

        let expected: Vec<(&str, u16, FirewallProto)> = vec![
            ("mdns", 5353, FirewallProto::Udp),
            ("wsdd", 3702, FirewallProto::Udp),
            ("wsdd", 5357, FirewallProto::Tcp),
            ("remote-desktop", 5900, FirewallProto::Tcp),
            ("ssh", 22, FirewallProto::Tcp),
            ("smb", 445, FirewallProto::Tcp),
            ("smb", 139, FirewallProto::Tcp),
        ];

        for (rule, (service, port, proto)) in plan.rules.iter().zip(expected) {
            assert_eq!(rule.service, service);
            assert_eq!(rule.port, port);
            assert_eq!(rule.proto, proto);
            assert_eq!(rule.from_cidr.as_deref(), Some("192.0.2.0/24"));
            assert_eq!(rule.action, FirewallAction::Allow);
            let args = rule.to_ufw_args().expect("to_ufw_args should succeed");
            assert_eq!(
                args,
                vec![
                    "allow",
                    "proto",
                    proto.as_str(),
                    "from",
                    "192.0.2.0/24",
                    "to",
                    "any",
                    "port",
                    &port.to_string(),
                ]
            );
        }

        // Verify DeleteAllow unscoped formatting as well
        let delete_rule = UfwRuleSpec {
            service: "ssh".to_string(),
            port: 22,
            proto: FirewallProto::Tcp,
            from_cidr: None,
            action: FirewallAction::DeleteAllow,
        };
        assert_eq!(
            delete_rule
                .to_ufw_args()
                .expect("delete rule args should succeed"),
            vec!["--force", "delete", "allow", "22/tcp"]
        );
    }

    #[test]
    fn apply_firewall_plan_refuses_without_explicit_confirmation() {
        let mut cfg = SharingConfig::default();
        cfg.ssh_sftp.enabled = true;
        cfg.ssh_sftp.port = 22;
        cfg.discoverability.lan_cidr = Some("192.0.2.0/24".to_string());

        let plan = build_firewall_plan(&cfg).expect("plan should build");
        assert!(plan.requires_confirmation);

        let runner = RecordingRunner::new();
        let err = apply_firewall_plan(&runner, &plan, false)
            .expect_err("unconfirmed apply must be rejected");
        assert!(
            matches!(err, SharingError::ConfirmationRequired(_)),
            "expected ConfirmationRequired, got {err:?}"
        );
        assert!(
            runner.calls().is_empty(),
            "runner must not be invoked when confirmation is false"
        );

        let executed =
            apply_firewall_plan(&runner, &plan, true).expect("confirmed apply should succeed");
        let expected_args = vec![
            "allow".to_string(),
            "proto".to_string(),
            "tcp".to_string(),
            "from".to_string(),
            "192.0.2.0/24".to_string(),
            "to".to_string(),
            "any".to_string(),
            "port".to_string(),
            "22".to_string(),
        ];
        assert_eq!(executed, vec![expected_args.clone()]);
        assert_eq!(runner.calls(), vec![("ufw".to_string(), expected_args)]);
    }

    #[test]
    fn sharing_helper_writers_reject_symlinks_and_unwhitelisted_units() {
        let root = unique_temp_dir("writers");
        fs::create_dir_all(&root).expect("create temp root");

        let smb_dir = root.join("samba");
        let resolved_dir = root.join("resolved");
        let smb = SmbConfig {
            enabled: true,
            shares: vec![SmbShare {
                name: "Public".to_string(),
                path: "/srv/public".to_string(),
                read_only: true,
                browseable: true,
                guest_ok: false,
                valid_users: vec!["testuser".to_string()],
                comment: Some("Shared folder".to_string()),
            }],
        };

        let smb_path = install_samba_shares_conf_in_dir(&smb_dir, &smb)
            .expect("atomic samba conf write should succeed");
        assert_eq!(smb_path, smb_dir.join("tycho-shares.conf"));
        let smb_content = fs::read_to_string(&smb_path).expect("read written samba conf");
        assert!(smb_content.contains("[Public]"));
        assert!(smb_content.contains("path = /srv/public"));

        let mdns_path = install_resolved_mdns_conf_in_dir(&resolved_dir, true)
            .expect("atomic mdns conf write should succeed");
        assert_eq!(mdns_path, resolved_dir.join("60-tycho-mdns.conf"));
        assert_eq!(
            fs::read_to_string(&mdns_path).expect("read written mdns conf"),
            "[Resolve]\nMulticastDNS=yes\n"
        );

        // Symlink refusal checks without touching destination files
        let decoy_smb = root.join("decoy-smb.conf");
        fs::write(&decoy_smb, "untouched-smb\n").expect("write decoy smb");
        let sym_smb_dir = root.join("samba-symlink");
        fs::create_dir_all(&sym_smb_dir).expect("create sym smb dir");
        symlink(&decoy_smb, sym_smb_dir.join("tycho-shares.conf")).expect("create smb symlink");
        let smb_err = install_samba_shares_conf_in_dir(&sym_smb_dir, &smb)
            .expect_err("symlink target for samba conf must be rejected");
        assert!(matches!(smb_err, SharingError::Validation(_)));
        assert_eq!(
            fs::read_to_string(&decoy_smb).expect("read decoy smb"),
            "untouched-smb\n"
        );

        let decoy_mdns = root.join("decoy-mdns.conf");
        fs::write(&decoy_mdns, "untouched-mdns\n").expect("write decoy mdns");
        let sym_resolved_dir = root.join("resolved-symlink");
        fs::create_dir_all(&sym_resolved_dir).expect("create sym resolved dir");
        symlink(&decoy_mdns, sym_resolved_dir.join("60-tycho-mdns.conf"))
            .expect("create mdns symlink");
        let mdns_err = install_resolved_mdns_conf_in_dir(&sym_resolved_dir, false)
            .expect_err("symlink target for mdns conf must be rejected");
        assert!(matches!(mdns_err, SharingError::Validation(_)));
        assert_eq!(
            fs::read_to_string(&decoy_mdns).expect("read decoy mdns"),
            "untouched-mdns\n"
        );

        // Whitelisted vs unwhitelisted units
        let runner = RecordingRunner::new();
        control_sharing_service(&runner, "smbd.service", true)
            .expect("smbd.service should be accepted");
        control_sharing_service(&runner, "wsdd.service", false)
            .expect("wsdd.service should be accepted");
        let bad_unit = control_sharing_service(&runner, "arbitrary.service", true)
            .expect_err("arbitrary.service must be rejected");
        assert!(matches!(bad_unit, SharingError::Validation(_)));
        assert_eq!(
            runner.calls(),
            vec![
                (
                    "systemctl".to_string(),
                    vec![
                        "enable".to_string(),
                        "--now".to_string(),
                        "smbd.service".to_string(),
                    ],
                ),
                (
                    "systemctl".to_string(),
                    vec![
                        "disable".to_string(),
                        "--now".to_string(),
                        "wsdd.service".to_string(),
                    ],
                ),
            ]
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ssh_service_canonicalization_maps_sshd_alias_to_debian_ssh_unit() {
        assert_eq!(
            canonicalize_sharing_unit("ssh.service").expect("ssh.service should be accepted"),
            "ssh.service"
        );
        assert_eq!(
            canonicalize_sharing_unit("sshd.service")
                .expect("sshd.service alias should map to ssh.service"),
            "ssh.service"
        );
        assert!(canonicalize_sharing_unit("arbitrary.service").is_err());

        let runner = RecordingRunner::new();
        control_sharing_service(&runner, "sshd.service", true)
            .expect("sshd.service enable should canonicalize to ssh.service");
        assert_eq!(
            runner.calls(),
            vec![(
                "systemctl".to_string(),
                vec![
                    "enable".to_string(),
                    "--now".to_string(),
                    "ssh.service".to_string(),
                ],
            )]
        );
    }
}
