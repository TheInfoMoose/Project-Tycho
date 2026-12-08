use std::env;
use std::io;
use std::path::Path;
use std::process::ExitCode;

use tycho_sharing::{
    apply_firewall_plan, build_firewall_plan, control_sharing_service,
    install_resolved_mdns_conf_in_dir, install_samba_shares_conf_in_dir,
    read_sharing_config_reader_capped, validate_sharing_unit, CommandRunner, SharingError,
    SystemCommandRunner,
};

const SAMBA_CONF_DIR: &str = "/etc/samba";
const RESOLVED_CONF_D_DIR: &str = "/etc/systemd/resolved.conf.d";

#[derive(Debug, Clone, PartialEq, Eq)]
enum HelperCommand {
    InstallSmbConf,
    SetMdns { enabled: bool },
    Service { unit: String, enable: bool },
    ApplyFirewall { confirmed: bool },
}

fn parse_helper_args<I>(args: I) -> Result<HelperCommand, SharingError>
where
    I: IntoIterator<Item = String>,
{
    let raw: Vec<String> = args.into_iter().collect();
    if raw.is_empty() {
        return Err(SharingError::Validation(
            "missing helper subcommand (install-smb-conf|set-mdns|service|apply-firewall)"
                .to_string(),
        ));
    }

    match raw[0].as_str() {
        "install-smb-conf" => {
            if raw.len() != 1 {
                return Err(SharingError::Validation(
                    "usage: tycho-sharing-helper install-smb-conf".to_string(),
                ));
            }
            Ok(HelperCommand::InstallSmbConf)
        }
        "set-mdns" => {
            if raw.len() != 2 {
                return Err(SharingError::Validation(
                    "usage: tycho-sharing-helper set-mdns <on|off>".to_string(),
                ));
            }
            let enabled = match raw[1].as_str() {
                "on" => true,
                "off" => false,
                other => {
                    return Err(SharingError::Validation(format!(
                        "invalid set-mdns state {other:?}; expected 'on' or 'off'"
                    )))
                }
            };
            Ok(HelperCommand::SetMdns { enabled })
        }
        "service" => {
            if raw.len() != 3 {
                return Err(SharingError::Validation(
                    "usage: tycho-sharing-helper service <UNIT> <enable|disable>".to_string(),
                ));
            }
            validate_sharing_unit(&raw[1])?;
            let enable = match raw[2].as_str() {
                "enable" => true,
                "disable" => false,
                other => {
                    return Err(SharingError::Validation(format!(
                        "invalid service action {other:?}; expected 'enable' or 'disable'"
                    )))
                }
            };
            Ok(HelperCommand::Service {
                unit: raw[1].clone(),
                enable,
            })
        }
        "apply-firewall" => {
            if raw.len() != 2 || raw[1] != "--confirm-firewall" {
                return Err(SharingError::ConfirmationRequired(
                    "apply-firewall requires explicit '--confirm-firewall' flag".to_string(),
                ));
            }
            Ok(HelperCommand::ApplyFirewall { confirmed: true })
        }
        other => Err(SharingError::Validation(format!(
            "unknown helper subcommand {other:?}"
        ))),
    }
}

fn execute_command(cmd: HelperCommand, runner: &dyn CommandRunner) -> Result<(), SharingError> {
    match cmd {
        HelperCommand::InstallSmbConf => {
            let cfg = read_sharing_config_reader_capped(io::stdin())?;
            install_samba_shares_conf_in_dir(Path::new(SAMBA_CONF_DIR), &cfg.smb)?;
            Ok(())
        }
        HelperCommand::SetMdns { enabled } => {
            install_resolved_mdns_conf_in_dir(Path::new(RESOLVED_CONF_D_DIR), enabled)?;
            let out = runner.run("systemctl", &["restart", "systemd-resolved.service"])?;
            if out.status_code != 0 {
                return Err(SharingError::CommandFailed {
                    command: "systemctl restart systemd-resolved.service".to_string(),
                    code: Some(out.status_code),
                    stderr: out.stderr.trim().to_string(),
                });
            }
            Ok(())
        }
        HelperCommand::Service { unit, enable } => control_sharing_service(runner, &unit, enable),
        HelperCommand::ApplyFirewall { confirmed } => {
            let cfg = read_sharing_config_reader_capped(io::stdin())?;
            let plan = build_firewall_plan(&cfg)?;
            let _ = apply_firewall_plan(runner, &plan, confirmed)?;
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let cmd = match parse_helper_args(env::args().skip(1)) {
        Ok(cmd) => cmd,
        Err(err) => {
            eprintln!("tycho-sharing-helper: {err}");
            return ExitCode::FAILURE;
        }
    };

    let runner = SystemCommandRunner;
    match execute_command(cmd, &runner) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tycho-sharing-helper: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn helper_arg_parser_enforces_strict_subcommands_and_confirm_flag() {
        assert_eq!(
            parse_helper_args(s(&["install-smb-conf"])).expect("install-smb-conf"),
            HelperCommand::InstallSmbConf
        );
        assert_eq!(
            parse_helper_args(s(&["set-mdns", "on"])).expect("set-mdns on"),
            HelperCommand::SetMdns { enabled: true }
        );
        assert_eq!(
            parse_helper_args(s(&["set-mdns", "off"])).expect("set-mdns off"),
            HelperCommand::SetMdns { enabled: false }
        );
        assert_eq!(
            parse_helper_args(s(&["service", "smbd.service", "enable"])).expect("service enable"),
            HelperCommand::Service {
                unit: "smbd.service".to_string(),
                enable: true,
            }
        );
        assert_eq!(
            parse_helper_args(s(&["apply-firewall", "--confirm-firewall"]))
                .expect("apply-firewall confirmed"),
            HelperCommand::ApplyFirewall { confirmed: true }
        );

        assert!(parse_helper_args(s(&[])).is_err());
        assert!(parse_helper_args(s(&["install-smb-conf", "--dir", "/tmp"])).is_err());
        assert!(parse_helper_args(s(&["set-mdns", "maybe"])).is_err());
        assert!(parse_helper_args(s(&["service", "arbitrary.service", "enable"])).is_err());
        assert!(matches!(
            parse_helper_args(s(&["apply-firewall"])),
            Err(SharingError::ConfirmationRequired(_))
        ));
        assert!(matches!(
            parse_helper_args(s(&["apply-firewall", "--yes"])),
            Err(SharingError::ConfirmationRequired(_))
        ));
    }
}
