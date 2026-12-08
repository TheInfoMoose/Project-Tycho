pub mod config;
pub mod firewall;

use std::process::Command;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use config::{
    load_sharing_config_file, load_sharing_config_from_str, render_resolved_mdns_conf,
    render_samba_shares_conf, validate_cidr, DiscoverabilityConfig, FtpSlotConfig,
    RemoteDesktopSlot, SharingConfig, SmbConfig, SmbShare, SshSftpConfig,
};
pub use firewall::{
    apply_firewall_plan, build_firewall_plan, control_sharing_service,
    install_resolved_mdns_conf_in_dir, install_samba_shares_conf_in_dir,
    read_sharing_config_reader_capped, validate_sharing_unit, FirewallAction, FirewallPlan,
    FirewallProto, UfwRuleSpec, ALLOWED_SHARING_UNITS, MAX_SHARING_CONFIG_BYTES,
};

pub const SHARING_CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum SharingError {
    #[error("validation error: {0}")]
    Validation(String),
    #[error("confirmation required: {0}")]
    ConfirmationRequired(String),
    #[error("parse error: {0}")]
    ParseError(String),
    #[error("failed to spawn command '{program}': {source}")]
    CommandSpawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("command '{command}' failed (code={code:?}): {stderr}")]
    CommandFailed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status_code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub trait CommandRunner {
    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, SharingError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, SharingError> {
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|source| SharingError::CommandSpawn {
                program: program.to_string(),
                source,
            })?;
        Ok(CommandOutput {
            status_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStatus {
    pub unit: String,
    pub active: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingSnapshot {
    pub version: u32,
    pub mdns_active: bool,
    pub wsdd: ServiceStatus,
    pub remote_desktop_slot: String,
    pub remote_desktop_active: bool,
    pub sshd: ServiceStatus,
    pub ftp: ServiceStatus,
    pub smbd: ServiceStatus,
}

pub fn build_remote_desktop_launch_argv(
    slot: &RemoteDesktopSlot,
) -> Result<Vec<String>, SharingError> {
    config::validate_remote_desktop_slot(slot)?;
    let is_wayvnc = slot.slot_command == "wayvnc" || slot.slot_command.ends_with("/wayvnc");
    let mut argv = Vec::new();
    argv.push(slot.slot_command.clone());
    if is_wayvnc {
        argv.push(slot.bind_address.clone());
        argv.push(slot.port.to_string());
    }
    argv.extend(slot.extra_args.iter().cloned());
    Ok(argv)
}

fn parse_resolvectl_mdns_active(output: &CommandOutput) -> bool {
    if output.status_code != 0 {
        return false;
    }
    output.stdout.lines().any(|line| {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("yes") {
            return true;
        }
        if let Some((_, rhs)) = trimmed.rsplit_once(':') {
            return rhs.trim().eq_ignore_ascii_case("yes");
        }
        false
    })
}

pub struct SharingManager<'a> {
    runner: &'a dyn CommandRunner,
}

impl<'a> SharingManager<'a> {
    pub fn new(runner: &'a dyn CommandRunner) -> Self {
        Self { runner }
    }

    fn query_system_service(&self, unit: &str) -> Result<ServiceStatus, SharingError> {
        let active_out = self.runner.run("systemctl", &["is-active", unit])?;
        let active = active_out.status_code == 0 && active_out.stdout.trim() == "active";

        let enabled_out = self.runner.run("systemctl", &["is-enabled", unit])?;
        let enabled = enabled_out.status_code == 0
            && matches!(enabled_out.stdout.trim(), "enabled" | "enabled-runtime");

        Ok(ServiceStatus {
            unit: unit.to_string(),
            active,
            enabled,
        })
    }

    fn query_user_service_active(&self, unit: &str) -> Result<bool, SharingError> {
        let active_out = self
            .runner
            .run("systemctl", &["--user", "is-active", unit])?;
        Ok(active_out.status_code == 0 && active_out.stdout.trim() == "active")
    }

    fn query_mdns_active(&self) -> Result<bool, SharingError> {
        let out = self.runner.run("resolvectl", &["mdns"])?;
        Ok(parse_resolvectl_mdns_active(&out))
    }

    pub fn snapshot(&self, cfg: &SharingConfig) -> Result<SharingSnapshot, SharingError> {
        cfg.validate()?;

        let mdns_active = self.query_mdns_active()?;
        let wsdd = self.query_system_service("wsdd.service")?;
        let remote_desktop_active = self.query_user_service_active("wayvnc.service")?;
        let sshd = self.query_system_service("sshd.service")?;
        let ftp = self.query_system_service(&cfg.ftp.service_unit)?;
        let smbd = self.query_system_service("smbd.service")?;

        Ok(SharingSnapshot {
            version: SHARING_CONTRACT_VERSION,
            mdns_active,
            wsdd,
            remote_desktop_slot: cfg.remote_desktop.slot_command.clone(),
            remote_desktop_active,
            sshd,
            ftp,
            smbd,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MockRunner {
        responses: HashMap<(String, Vec<String>), CommandOutput>,
    }

    impl MockRunner {
        fn new() -> Self {
            Self {
                responses: HashMap::new(),
            }
        }

        fn insert(&mut self, program: &str, args: &[&str], status_code: i32, stdout: &str) {
            self.responses.insert(
                (
                    program.to_string(),
                    args.iter().map(|s| (*s).to_string()).collect(),
                ),
                CommandOutput {
                    status_code,
                    stdout: stdout.to_string(),
                    stderr: String::new(),
                },
            );
        }
    }

    impl CommandRunner for MockRunner {
        fn run(&self, program: &str, args: &[&str]) -> Result<CommandOutput, SharingError> {
            let key = (
                program.to_string(),
                args.iter().map(|s| (*s).to_string()).collect(),
            );
            Ok(self.responses.get(&key).cloned().unwrap_or(CommandOutput {
                status_code: 3,
                stdout: "inactive\n".to_string(),
                stderr: String::new(),
            }))
        }
    }

    #[test]
    fn sharing_manager_snapshot_and_wayvnc_slot_argv() {
        let mut runner = MockRunner::new();
        runner.insert(
            "resolvectl",
            &["mdns"],
            0,
            "Global: yes\nLink 2 (eth0): yes\n",
        );
        runner.insert("systemctl", &["is-active", "wsdd.service"], 0, "active\n");
        runner.insert("systemctl", &["is-enabled", "wsdd.service"], 0, "enabled\n");
        runner.insert(
            "systemctl",
            &["--user", "is-active", "wayvnc.service"],
            0,
            "active\n",
        );
        runner.insert("systemctl", &["is-active", "sshd.service"], 0, "active\n");
        runner.insert(
            "systemctl",
            &["is-enabled", "sshd.service"],
            1,
            "disabled\n",
        );
        runner.insert(
            "systemctl",
            &["is-active", "vsftpd.service"],
            3,
            "inactive\n",
        );
        runner.insert(
            "systemctl",
            &["is-enabled", "vsftpd.service"],
            1,
            "disabled\n",
        );
        runner.insert("systemctl", &["is-active", "smbd.service"], 0, "active\n");
        runner.insert("systemctl", &["is-enabled", "smbd.service"], 0, "enabled\n");

        let cfg = SharingConfig::default();
        let manager = SharingManager::new(&runner);
        let snap = manager.snapshot(&cfg).expect("snapshot should succeed");

        assert_eq!(snap.version, 1);
        assert!(snap.mdns_active);
        assert_eq!(
            snap.wsdd,
            ServiceStatus {
                unit: "wsdd.service".to_string(),
                active: true,
                enabled: true,
            }
        );
        assert_eq!(snap.remote_desktop_slot, "wayvnc");
        assert!(snap.remote_desktop_active);
        assert_eq!(
            snap.sshd,
            ServiceStatus {
                unit: "sshd.service".to_string(),
                active: true,
                enabled: false,
            }
        );
        assert_eq!(
            snap.ftp,
            ServiceStatus {
                unit: "vsftpd.service".to_string(),
                active: false,
                enabled: false,
            }
        );
        assert_eq!(
            snap.smbd,
            ServiceStatus {
                unit: "smbd.service".to_string(),
                active: true,
                enabled: true,
            }
        );

        // Default wayvnc launch argv
        let default_argv =
            build_remote_desktop_launch_argv(&cfg.remote_desktop).expect("default wayvnc argv");
        assert_eq!(default_argv, vec!["wayvnc", "127.0.0.1", "5900"]);

        // Custom pluggable remote-desktop slot override
        let custom_slot = RemoteDesktopSlot {
            enabled: true,
            slot_command: "custom-rdp-slot".to_string(),
            bind_address: "192.0.2.10".to_string(),
            port: 3389,
            extra_args: vec!["--listen".to_string(), "192.0.2.10:3389".to_string()],
        };
        let custom_argv = build_remote_desktop_launch_argv(&custom_slot).expect("custom slot argv");
        assert_eq!(
            custom_argv,
            vec!["custom-rdp-slot", "--listen", "192.0.2.10:3389"]
        );
    }
}
