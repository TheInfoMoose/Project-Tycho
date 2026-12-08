use std::env;
use std::io;
use std::path::Path;
use std::process::ExitCode;

use tycho_network::{
    control_vpn_service, install_vpn_profile_in_dir, read_vpn_reader_capped,
    remove_vpn_profile_in_dir, validate_vpn_profile_name, CommandRunner, NetworkError,
    SystemCommandRunner, VpnKind, VpnServiceAction,
};

const WIREGUARD_DIR: &str = "/etc/wireguard";
const OPENVPN_CLIENT_DIR: &str = "/etc/openvpn/client";

#[derive(Debug, Clone, PartialEq, Eq)]
enum HelperCommand {
    Install {
        kind: VpnKind,
        profile: String,
    },
    Remove {
        kind: VpnKind,
        profile: String,
    },
    Service {
        kind: VpnKind,
        profile: String,
        action: VpnServiceAction,
    },
    ReloadNetworkd,
}

fn target_dir_for_kind(kind: VpnKind) -> &'static Path {
    match kind {
        VpnKind::WireGuard => Path::new(WIREGUARD_DIR),
        VpnKind::OpenVpn => Path::new(OPENVPN_CLIENT_DIR),
    }
}

fn parse_helper_args<I>(args: I) -> Result<HelperCommand, NetworkError>
where
    I: IntoIterator<Item = String>,
{
    let raw: Vec<String> = args.into_iter().collect();
    if raw.is_empty() {
        return Err(NetworkError::Validation(
            "missing helper subcommand (install|remove|service|reload-networkd)".to_owned(),
        ));
    }

    match raw[0].as_str() {
        "install" => {
            if raw.len() != 3 {
                return Err(NetworkError::Validation(
                    "usage: tycho-network-helper install <wireguard|openvpn> <PROFILE>".to_owned(),
                ));
            }
            let kind = VpnKind::parse(&raw[1])?;
            validate_vpn_profile_name(&raw[2])?;
            Ok(HelperCommand::Install {
                kind,
                profile: raw[2].clone(),
            })
        }
        "remove" => {
            if raw.len() != 3 {
                return Err(NetworkError::Validation(
                    "usage: tycho-network-helper remove <wireguard|openvpn> <PROFILE>".to_owned(),
                ));
            }
            let kind = VpnKind::parse(&raw[1])?;
            validate_vpn_profile_name(&raw[2])?;
            Ok(HelperCommand::Remove {
                kind,
                profile: raw[2].clone(),
            })
        }
        "service" => {
            if raw.len() != 4 {
                return Err(NetworkError::Validation(
                    "usage: tycho-network-helper service <wireguard|openvpn> <PROFILE> <up|down|enable|disable>"
                        .to_owned(),
                ));
            }
            let kind = VpnKind::parse(&raw[1])?;
            validate_vpn_profile_name(&raw[2])?;
            let action = VpnServiceAction::parse_control(&raw[3])?;
            Ok(HelperCommand::Service {
                kind,
                profile: raw[2].clone(),
                action,
            })
        }
        "reload-networkd" => {
            if raw.len() != 1 {
                return Err(NetworkError::Validation(
                    "usage: tycho-network-helper reload-networkd".to_owned(),
                ));
            }
            Ok(HelperCommand::ReloadNetworkd)
        }
        other => Err(NetworkError::Validation(format!(
            "unknown helper subcommand `{other}`"
        ))),
    }
}

fn execute_command(cmd: HelperCommand, runner: &dyn CommandRunner) -> Result<(), NetworkError> {
    match cmd {
        HelperCommand::Install { kind, profile } => {
            let raw_config = read_vpn_reader_capped(io::stdin())?;
            let dir = target_dir_for_kind(kind);
            install_vpn_profile_in_dir(dir, kind, &profile, &raw_config)?;
            Ok(())
        }
        HelperCommand::Remove { kind, profile } => {
            let _ = control_vpn_service(runner, kind, &profile, VpnServiceAction::Down);
            let _ = control_vpn_service(runner, kind, &profile, VpnServiceAction::Disable);
            let dir = target_dir_for_kind(kind);
            let _ = remove_vpn_profile_in_dir(dir, &profile)?;
            Ok(())
        }
        HelperCommand::Service {
            kind,
            profile,
            action,
        } => control_vpn_service(runner, kind, &profile, action),
        HelperCommand::ReloadNetworkd => {
            let output = runner.run("systemctl", &["reload", "systemd-networkd.service"], None)?;
            if output.status_code != 0 {
                return Err(NetworkError::CommandFailed {
                    command: "systemctl reload systemd-networkd.service".to_owned(),
                    code: Some(output.status_code),
                    stderr: output.stderr.trim().to_owned(),
                });
            }
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let cmd = match parse_helper_args(env::args().skip(1)) {
        Ok(cmd) => cmd,
        Err(err) => {
            eprintln!("tycho-network-helper: {err}");
            return ExitCode::FAILURE;
        }
    };

    let runner = SystemCommandRunner;
    match execute_command(cmd, &runner) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tycho-network-helper: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn parses_valid_helper_subcommands_and_rejects_malformed_args() {
        assert_eq!(
            parse_helper_args(s(&["install", "wireguard", "office"])).unwrap(),
            HelperCommand::Install {
                kind: VpnKind::WireGuard,
                profile: "office".to_owned(),
            }
        );
        assert_eq!(
            parse_helper_args(s(&["remove", "openvpn", "corp"])).unwrap(),
            HelperCommand::Remove {
                kind: VpnKind::OpenVpn,
                profile: "corp".to_owned(),
            }
        );
        assert_eq!(
            parse_helper_args(s(&["service", "wireguard", "office", "up"])).unwrap(),
            HelperCommand::Service {
                kind: VpnKind::WireGuard,
                profile: "office".to_owned(),
                action: VpnServiceAction::Up,
            }
        );
        assert_eq!(
            parse_helper_args(s(&["reload-networkd"])).unwrap(),
            HelperCommand::ReloadNetworkd
        );

        assert!(parse_helper_args(s(&[])).is_err());
        assert!(parse_helper_args(s(&["install", "wireguard", "../evil"])).is_err());
        assert!(
            parse_helper_args(s(&["install", "wireguard", "office", "--dir", "/tmp"])).is_err()
        );
        assert!(parse_helper_args(s(&["service", "openvpn", "corp", "status"])).is_err());
        assert!(parse_helper_args(s(&["reload-networkd", "extra"])).is_err());
        assert!(parse_helper_args(s(&["unknown"])).is_err());
    }
}
