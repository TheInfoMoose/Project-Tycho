use std::env;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Serialize;
use tycho_network::{
    list_vpn_profiles_in_dir, read_vpn_file_capped, read_vpn_reader_capped,
    render_openvpn_manual_config, render_wireguard_manual_config, resolve_bluetooth_tui_command,
    validate_interface_name, validate_openvpn_conf, validate_passphrase, validate_ssid,
    validate_vpn_profile_name, validate_wireguard_conf, BluetoothStatus, CommandRunner,
    NetworkBackend, NetworkError, OpenVpnManualConfig, SystemCommandRunner, SystemdIwdBackend,
    VpnKind, VpnProfileList, VpnServiceAction, WifiNetwork, WireGuardManualConfig,
    NETWORK_CONTRACT_VERSION,
};

const BT_TUI_ENV_VAR: &str = "TYCHO_BLUETOOTH_TUI";
const POLKIT_HELPER_PATH: &str = "/usr/libexec/tycho-network-helper";
const WIREGUARD_DIR: &str = "/etc/wireguard";
const OPENVPN_CLIENT_DIR: &str = "/etc/openvpn/client";

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Status,
    WifiScan {
        iface: String,
    },
    WifiConnect {
        iface: String,
        ssid: String,
        passphrase_stdin: bool,
    },
    WifiDisconnect {
        iface: String,
    },
    BtStatus,
    BtPower {
        powered: bool,
    },
    BtLaunchCmd,
    VpnList,
    VpnImportFile {
        kind: VpnKind,
        profile: String,
        path: PathBuf,
    },
    VpnImportManual {
        kind: VpnKind,
        profile: String,
    },
    VpnRemove {
        kind: VpnKind,
        profile: String,
    },
    VpnService {
        kind: VpnKind,
        profile: String,
        action: VpnServiceAction,
    },
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    action: CliAction,
    dry_run: bool,
}

#[derive(Debug, Serialize)]
struct ErrorPayload {
    version: u32,
    error: String,
}

#[derive(Debug, Serialize)]
struct WifiScanPayload {
    version: u32,
    interface: String,
    networks: Vec<WifiNetwork>,
}

#[derive(Debug, Serialize)]
struct ActionStatusPayload<'a> {
    version: u32,
    action: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    interface: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ssid: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    powered: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vpn_kind: Option<VpnKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<&'a str>,
    status: &'a str,
}

#[derive(Debug, Serialize)]
struct BtStatusPayload {
    version: u32,
    bluetooth: BluetoothStatus,
}

#[derive(Debug, Serialize)]
struct BtLaunchPayload {
    version: u32,
    tui_command: String,
}

#[derive(Debug, Serialize)]
struct VpnListPayload {
    version: u32,
    wireguard: Vec<String>,
    openvpn: Vec<String>,
}

#[derive(Debug, Serialize)]
struct PlannedCommand {
    program: String,
    args: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stdin_redacted: Option<bool>,
}

#[derive(Debug, Serialize)]
struct DryRunPayload {
    version: u32,
    dry_run: bool,
    action: String,
    commands: Vec<PlannedCommand>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tui_command: Option<String>,
}

fn print_usage() {
    println!(
        "\
Usage: tycho-network-ctl [OPTIONS] <COMMAND>

Commands:
  status                                                  Print versioned JSON NetworkSnapshot.
  wifi scan <IFACE>                                       Scan and list visible Wi-Fi networks as JSON.
  wifi connect <IFACE> <SSID> [--passphrase-stdin]        Connect to a Wi-Fi network.
  wifi disconnect <IFACE>                                 Disconnect Wi-Fi interface.
  bt status                                               Print Bluetooth status and TUI slot command as JSON.
  bt power <on|off>                                       Power Bluetooth adapter on or off.
  bt launch-cmd                                           Print resolved Bluetooth TUI launcher command as JSON.
  vpn list                                                List installed WireGuard and OpenVPN profiles as JSON.
  vpn import-file <wireguard|openvpn> <PROFILE> <PATH>    Validate and install a VPN config file via Polkit.
  vpn import-manual <wireguard|openvpn> <PROFILE> --json-stdin
                                                          Render, validate, and install a manual VPN profile via Polkit.
  vpn remove <wireguard|openvpn> <PROFILE>                Stop, disable, and remove a VPN profile via Polkit.
  vpn <up|down|enable|disable> <wireguard|openvpn> <PROFILE>
                                                          Control a VPN systemd unit via Polkit.

Options:
  --dry-run      Validate inputs and print planned commands as JSON without executing them.
  -h, --help     Show this help text.

Environment:
  TYCHO_BLUETOOTH_TUI  Override the default Bluetooth TUI slot command (`bluetui`)."
    );
}

fn parse_args<I>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = String>,
{
    let mut dry_run = false;
    let mut passphrase_stdin = false;
    let mut json_stdin = false;
    let mut positionals: Vec<String> = Vec::new();

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(CliOptions {
                    action: CliAction::Help,
                    dry_run,
                });
            }
            "--dry-run" => dry_run = true,
            "--passphrase-stdin" => passphrase_stdin = true,
            "--json-stdin" => json_stdin = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}`"));
            }
            _ => positionals.push(arg),
        }
    }

    let mut pos = positionals.into_iter();
    let Some(cmd) = pos.next() else {
        return Err("missing command (run with --help for usage)".to_owned());
    };

    let action = match cmd.as_str() {
        "status" => {
            if passphrase_stdin {
                return Err("--passphrase-stdin is only valid with `wifi connect`".to_owned());
            }
            if json_stdin {
                return Err("--json-stdin is only valid with `vpn import-manual`".to_owned());
            }
            CliAction::Status
        }
        "wifi" => {
            if json_stdin {
                return Err("--json-stdin is only valid with `vpn import-manual`".to_owned());
            }
            let Some(sub) = pos.next() else {
                return Err("missing wifi subcommand (scan|connect|disconnect)".to_owned());
            };
            match sub.as_str() {
                "scan" => {
                    if passphrase_stdin {
                        return Err(
                            "--passphrase-stdin is only valid with `wifi connect`".to_owned()
                        );
                    }
                    let iface = pos
                        .next()
                        .ok_or_else(|| "wifi scan requires <IFACE>".to_owned())?;
                    CliAction::WifiScan { iface }
                }
                "connect" => {
                    let iface = pos
                        .next()
                        .ok_or_else(|| "wifi connect requires <IFACE> <SSID>".to_owned())?;
                    let ssid = pos
                        .next()
                        .ok_or_else(|| "wifi connect requires <IFACE> <SSID>".to_owned())?;
                    CliAction::WifiConnect {
                        iface,
                        ssid,
                        passphrase_stdin,
                    }
                }
                "disconnect" => {
                    if passphrase_stdin {
                        return Err(
                            "--passphrase-stdin is only valid with `wifi connect`".to_owned()
                        );
                    }
                    let iface = pos
                        .next()
                        .ok_or_else(|| "wifi disconnect requires <IFACE>".to_owned())?;
                    CliAction::WifiDisconnect { iface }
                }
                other => return Err(format!("unknown wifi subcommand `{other}`")),
            }
        }
        "bt" => {
            if passphrase_stdin {
                return Err("--passphrase-stdin is only valid with `wifi connect`".to_owned());
            }
            if json_stdin {
                return Err("--json-stdin is only valid with `vpn import-manual`".to_owned());
            }
            let Some(sub) = pos.next() else {
                return Err("missing bt subcommand (status|power|launch-cmd)".to_owned());
            };
            match sub.as_str() {
                "status" => CliAction::BtStatus,
                "power" => {
                    let state = pos
                        .next()
                        .ok_or_else(|| "bt power requires <on|off>".to_owned())?;
                    let powered = match state.as_str() {
                        "on" => true,
                        "off" => false,
                        other => {
                            return Err(format!("bt power expects `on` or `off`, got `{other}`"));
                        }
                    };
                    CliAction::BtPower { powered }
                }
                "launch-cmd" => CliAction::BtLaunchCmd,
                other => return Err(format!("unknown bt subcommand `{other}`")),
            }
        }
        "vpn" => {
            if passphrase_stdin {
                return Err("--passphrase-stdin is only valid with `wifi connect`".to_owned());
            }
            let Some(sub) = pos.next() else {
                return Err(
                    "missing vpn subcommand (list|import-file|import-manual|remove|up|down|enable|disable)"
                        .to_owned(),
                );
            };
            match sub.as_str() {
                "list" => {
                    if json_stdin {
                        return Err(
                            "--json-stdin is only valid with `vpn import-manual`".to_owned()
                        );
                    }
                    CliAction::VpnList
                }
                "import-file" => {
                    if json_stdin {
                        return Err(
                            "--json-stdin is only valid with `vpn import-manual`".to_owned()
                        );
                    }
                    let kind_raw = pos.next().ok_or_else(|| {
                        "vpn import-file requires <wireguard|openvpn> <PROFILE> <PATH>".to_owned()
                    })?;
                    let kind = VpnKind::parse(&kind_raw).map_err(|e| e.to_string())?;
                    let profile = pos.next().ok_or_else(|| {
                        "vpn import-file requires <wireguard|openvpn> <PROFILE> <PATH>".to_owned()
                    })?;
                    let path = pos.next().ok_or_else(|| {
                        "vpn import-file requires <wireguard|openvpn> <PROFILE> <PATH>".to_owned()
                    })?;
                    CliAction::VpnImportFile {
                        kind,
                        profile,
                        path: PathBuf::from(path),
                    }
                }
                "import-manual" => {
                    if !json_stdin {
                        return Err("vpn import-manual requires `--json-stdin`".to_owned());
                    }
                    let kind_raw = pos.next().ok_or_else(|| {
                        "vpn import-manual requires <wireguard|openvpn> <PROFILE> --json-stdin"
                            .to_owned()
                    })?;
                    let kind = VpnKind::parse(&kind_raw).map_err(|e| e.to_string())?;
                    let profile = pos.next().ok_or_else(|| {
                        "vpn import-manual requires <wireguard|openvpn> <PROFILE> --json-stdin"
                            .to_owned()
                    })?;
                    CliAction::VpnImportManual { kind, profile }
                }
                "remove" => {
                    if json_stdin {
                        return Err(
                            "--json-stdin is only valid with `vpn import-manual`".to_owned()
                        );
                    }
                    let kind_raw = pos.next().ok_or_else(|| {
                        "vpn remove requires <wireguard|openvpn> <PROFILE>".to_owned()
                    })?;
                    let kind = VpnKind::parse(&kind_raw).map_err(|e| e.to_string())?;
                    let profile = pos.next().ok_or_else(|| {
                        "vpn remove requires <wireguard|openvpn> <PROFILE>".to_owned()
                    })?;
                    CliAction::VpnRemove { kind, profile }
                }
                "up" | "down" | "enable" | "disable" => {
                    if json_stdin {
                        return Err(
                            "--json-stdin is only valid with `vpn import-manual`".to_owned()
                        );
                    }
                    let svc_action =
                        VpnServiceAction::parse_control(&sub).map_err(|e| e.to_string())?;
                    let kind_raw = pos.next().ok_or_else(|| {
                        format!("vpn {sub} requires <wireguard|openvpn> <PROFILE>")
                    })?;
                    let kind = VpnKind::parse(&kind_raw).map_err(|e| e.to_string())?;
                    let profile = pos.next().ok_or_else(|| {
                        format!("vpn {sub} requires <wireguard|openvpn> <PROFILE>")
                    })?;
                    CliAction::VpnService {
                        kind,
                        profile,
                        action: svc_action,
                    }
                }
                other => return Err(format!("unknown vpn subcommand `{other}`")),
            }
        }
        other => return Err(format!("unknown command `{other}`")),
    };

    if let Some(extra) = pos.next() {
        return Err(format!("unexpected extra argument `{extra}`"));
    }

    Ok(CliOptions { action, dry_run })
}

fn read_passphrase_from_stdin() -> Result<String, NetworkError> {
    let mut buf = String::new();
    io::stdin().read_to_string(&mut buf)?;
    let trimmed = buf
        .strip_suffix("\r\n")
        .or_else(|| buf.strip_suffix('\n'))
        .unwrap_or(&buf);
    validate_passphrase(trimmed)?;
    Ok(trimmed.to_owned())
}

fn read_bt_tui_override() -> Result<Option<String>, NetworkError> {
    match env::var(BT_TUI_ENV_VAR) {
        Ok(val) => Ok(Some(val)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(NetworkError::Validation(format!(
            "{BT_TUI_ENV_VAR} must be valid UTF-8"
        ))),
    }
}

fn prepare_vpn_file_config(kind: VpnKind, path: &Path) -> Result<String, NetworkError> {
    let raw = read_vpn_file_capped(path)?;
    match kind {
        VpnKind::WireGuard => validate_wireguard_conf(&raw)?,
        VpnKind::OpenVpn => validate_openvpn_conf(&raw)?,
    }
    Ok(raw)
}

fn prepare_vpn_manual_config<R: Read>(kind: VpnKind, reader: R) -> Result<String, NetworkError> {
    let raw_json = read_vpn_reader_capped(reader)?;
    match kind {
        VpnKind::WireGuard => {
            let cfg: WireGuardManualConfig = serde_json::from_str(&raw_json).map_err(|err| {
                NetworkError::ParseError(format!("invalid WireGuard manual JSON: {err}"))
            })?;
            render_wireguard_manual_config(&cfg)
        }
        VpnKind::OpenVpn => {
            let cfg: OpenVpnManualConfig = serde_json::from_str(&raw_json).map_err(|err| {
                NetworkError::ParseError(format!("invalid OpenVPN manual JSON: {err}"))
            })?;
            render_openvpn_manual_config(&cfg)
        }
    }
}

fn run_polkit_helper_stdout(
    runner: &dyn CommandRunner,
    helper_args: &[&str],
    stdin: Option<&[u8]>,
) -> Result<String, NetworkError> {
    let mut args = Vec::with_capacity(helper_args.len() + 1);
    args.push(POLKIT_HELPER_PATH);
    args.extend_from_slice(helper_args);

    let output = runner.run("pkexec", &args, stdin)?;
    if output.status_code != 0 {
        return Err(NetworkError::CommandFailed {
            command: format!("pkexec {}", args.join(" ")),
            code: Some(output.status_code),
            stderr: output.stderr.trim().to_owned(),
        });
    }
    Ok(output.stdout)
}

fn run_polkit_helper(
    runner: &dyn CommandRunner,
    helper_args: &[&str],
    stdin: Option<&[u8]>,
) -> Result<(), NetworkError> {
    let _ = run_polkit_helper_stdout(runner, helper_args, stdin)?;
    Ok(())
}

fn is_permission_denied(err: &NetworkError) -> bool {
    matches!(err, NetworkError::Io(io_err) if io_err.kind() == io::ErrorKind::PermissionDenied)
}

fn parse_and_validate_helper_vpn_list(raw_json: &str) -> Result<VpnProfileList, NetworkError> {
    let mut list: VpnProfileList = serde_json::from_str(raw_json).map_err(|err| {
        NetworkError::ParseError(format!("invalid VPN list JSON from helper: {err}"))
    })?;
    for name in &list.wireguard {
        validate_vpn_profile_name(name)?;
    }
    for name in &list.openvpn {
        validate_vpn_profile_name(name)?;
    }
    list.wireguard.sort();
    list.openvpn.sort();
    Ok(list)
}

fn resolve_vpn_list_with<F>(
    runner: &dyn CommandRunner,
    wg_dir: &Path,
    ovpn_dir: &Path,
    mut list_dir: F,
) -> Result<VpnProfileList, NetworkError>
where
    F: FnMut(&Path, VpnKind) -> Result<Vec<String>, NetworkError>,
{
    let wg_res = list_dir(wg_dir, VpnKind::WireGuard);
    let ovpn_res = list_dir(ovpn_dir, VpnKind::OpenVpn);

    match (wg_res, ovpn_res) {
        (Ok(wireguard), Ok(openvpn)) => Ok(VpnProfileList { wireguard, openvpn }),
        (Err(err), _) | (_, Err(err)) if is_permission_denied(&err) => {
            let stdout = run_polkit_helper_stdout(runner, &["list"], None)?;
            parse_and_validate_helper_vpn_list(&stdout)
        }
        (Err(err), _) | (_, Err(err)) => Err(err),
    }
}

fn resolve_vpn_list(
    runner: &dyn CommandRunner,
    wg_dir: &Path,
    ovpn_dir: &Path,
) -> Result<VpnProfileList, NetworkError> {
    resolve_vpn_list_with(runner, wg_dir, ovpn_dir, list_vpn_profiles_in_dir)
}

fn build_dry_run_payload(
    action: &CliAction,
    bt_override: Option<&str>,
    passphrase_supplied: bool,
) -> Result<DryRunPayload, NetworkError> {
    match action {
        CliAction::Status => {
            let tui_command = resolve_bluetooth_tui_command(bt_override)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "status".to_owned(),
                commands: vec![
                    PlannedCommand {
                        program: "networkctl".to_owned(),
                        args: vec![
                            "list".to_owned(),
                            "--no-legend".to_owned(),
                            "--no-pager".to_owned(),
                        ],
                        stdin_redacted: None,
                    },
                    PlannedCommand {
                        program: "bluetoothctl".to_owned(),
                        args: vec!["show".to_owned()],
                        stdin_redacted: None,
                    },
                    PlannedCommand {
                        program: "bluetoothctl".to_owned(),
                        args: vec!["devices".to_owned(), "Connected".to_owned()],
                        stdin_redacted: None,
                    },
                ],
                tui_command: Some(tui_command),
            })
        }
        CliAction::WifiScan { iface } => {
            validate_interface_name(iface)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "wifi_scan".to_owned(),
                commands: vec![
                    PlannedCommand {
                        program: "iwctl".to_owned(),
                        args: vec!["station".to_owned(), iface.clone(), "scan".to_owned()],
                        stdin_redacted: None,
                    },
                    PlannedCommand {
                        program: "iwctl".to_owned(),
                        args: vec![
                            "station".to_owned(),
                            iface.clone(),
                            "get-networks".to_owned(),
                        ],
                        stdin_redacted: None,
                    },
                ],
                tui_command: None,
            })
        }
        CliAction::WifiConnect { iface, ssid, .. } => {
            validate_interface_name(iface)?;
            validate_ssid(ssid)?;
            let mut args = Vec::new();
            if passphrase_supplied {
                args.push("--passphrase".to_owned());
                args.push("<redacted>".to_owned());
            }
            args.extend([
                "station".to_owned(),
                iface.clone(),
                "connect".to_owned(),
                ssid.clone(),
            ]);
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "wifi_connect".to_owned(),
                commands: vec![PlannedCommand {
                    program: "iwctl".to_owned(),
                    args,
                    stdin_redacted: None,
                }],
                tui_command: None,
            })
        }
        CliAction::WifiDisconnect { iface } => {
            validate_interface_name(iface)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "wifi_disconnect".to_owned(),
                commands: vec![PlannedCommand {
                    program: "iwctl".to_owned(),
                    args: vec!["station".to_owned(), iface.clone(), "disconnect".to_owned()],
                    stdin_redacted: None,
                }],
                tui_command: None,
            })
        }
        CliAction::BtStatus => {
            let tui_command = resolve_bluetooth_tui_command(bt_override)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "bt_status".to_owned(),
                commands: vec![
                    PlannedCommand {
                        program: "bluetoothctl".to_owned(),
                        args: vec!["show".to_owned()],
                        stdin_redacted: None,
                    },
                    PlannedCommand {
                        program: "bluetoothctl".to_owned(),
                        args: vec!["devices".to_owned(), "Connected".to_owned()],
                        stdin_redacted: None,
                    },
                ],
                tui_command: Some(tui_command),
            })
        }
        CliAction::BtPower { powered } => Ok(DryRunPayload {
            version: NETWORK_CONTRACT_VERSION,
            dry_run: true,
            action: "bt_power".to_owned(),
            commands: vec![PlannedCommand {
                program: "bluetoothctl".to_owned(),
                args: vec![
                    "power".to_owned(),
                    if *powered { "on" } else { "off" }.to_owned(),
                ],
                stdin_redacted: None,
            }],
            tui_command: None,
        }),
        CliAction::BtLaunchCmd => {
            let tui_command = resolve_bluetooth_tui_command(bt_override)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "bt_launch_cmd".to_owned(),
                commands: Vec::new(),
                tui_command: Some(tui_command),
            })
        }
        CliAction::VpnList => Ok(DryRunPayload {
            version: NETWORK_CONTRACT_VERSION,
            dry_run: true,
            action: "vpn_list".to_owned(),
            commands: vec![PlannedCommand {
                program: "pkexec".to_owned(),
                args: vec![POLKIT_HELPER_PATH.to_owned(), "list".to_owned()],
                stdin_redacted: None,
            }],
            tui_command: None,
        }),
        CliAction::VpnImportFile { kind, profile, .. } => {
            validate_vpn_profile_name(profile)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "vpn_import_file".to_owned(),
                commands: vec![PlannedCommand {
                    program: "pkexec".to_owned(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_owned(),
                        "install".to_owned(),
                        kind.as_str().to_owned(),
                        profile.clone(),
                    ],
                    stdin_redacted: Some(true),
                }],
                tui_command: None,
            })
        }
        CliAction::VpnImportManual { kind, profile } => {
            validate_vpn_profile_name(profile)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "vpn_import_manual".to_owned(),
                commands: vec![PlannedCommand {
                    program: "pkexec".to_owned(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_owned(),
                        "install".to_owned(),
                        kind.as_str().to_owned(),
                        profile.clone(),
                    ],
                    stdin_redacted: Some(true),
                }],
                tui_command: None,
            })
        }
        CliAction::VpnRemove { kind, profile } => {
            validate_vpn_profile_name(profile)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: "vpn_remove".to_owned(),
                commands: vec![PlannedCommand {
                    program: "pkexec".to_owned(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_owned(),
                        "remove".to_owned(),
                        kind.as_str().to_owned(),
                        profile.clone(),
                    ],
                    stdin_redacted: None,
                }],
                tui_command: None,
            })
        }
        CliAction::VpnService {
            kind,
            profile,
            action: svc_action,
        } => {
            validate_vpn_profile_name(profile)?;
            Ok(DryRunPayload {
                version: NETWORK_CONTRACT_VERSION,
                dry_run: true,
                action: format!("vpn_{}", svc_action.as_str()),
                commands: vec![PlannedCommand {
                    program: "pkexec".to_owned(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_owned(),
                        "service".to_owned(),
                        kind.as_str().to_owned(),
                        profile.clone(),
                        svc_action.as_str().to_owned(),
                    ],
                    stdin_redacted: None,
                }],
                tui_command: None,
            })
        }
        CliAction::Help => unreachable!(),
    }
}

fn emit_json<T: Serialize>(payload: &T) -> ExitCode {
    match serde_json::to_string(payload) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(err) => emit_error(&format!("failed to serialize JSON output: {err}")),
    }
}

fn emit_error(message: &str) -> ExitCode {
    let payload = ErrorPayload {
        version: NETWORK_CONTRACT_VERSION,
        error: message.to_owned(),
    };
    match serde_json::to_string(&payload) {
        Ok(json) => eprintln!("{json}"),
        Err(_) => eprintln!("{message}"),
    }
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let opts = match parse_args(env::args().skip(1)) {
        Ok(opts) => opts,
        Err(msg) => return emit_error(&msg),
    };

    if opts.action == CliAction::Help {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let bt_override = match read_bt_tui_override() {
        Ok(val) => val,
        Err(err) => return emit_error(&err.to_string()),
    };

    let passphrase = match &opts.action {
        CliAction::WifiConnect {
            passphrase_stdin: true,
            ..
        } => match read_passphrase_from_stdin() {
            Ok(pass) => Some(pass),
            Err(err) => return emit_error(&err.to_string()),
        },
        _ => None,
    };

    let validated_vpn_config = match &opts.action {
        CliAction::VpnImportFile {
            kind,
            profile,
            path,
        } => {
            if let Err(err) = validate_vpn_profile_name(profile) {
                return emit_error(&err.to_string());
            }
            match prepare_vpn_file_config(*kind, path) {
                Ok(raw) => Some(raw),
                Err(err) => return emit_error(&err.to_string()),
            }
        }
        CliAction::VpnImportManual { kind, profile } => {
            if let Err(err) = validate_vpn_profile_name(profile) {
                return emit_error(&err.to_string());
            }
            match prepare_vpn_manual_config(*kind, io::stdin()) {
                Ok(rendered) => Some(rendered),
                Err(err) => return emit_error(&err.to_string()),
            }
        }
        _ => None,
    };

    if opts.dry_run {
        return match build_dry_run_payload(
            &opts.action,
            bt_override.as_deref(),
            passphrase.is_some(),
        ) {
            Ok(payload) => emit_json(&payload),
            Err(err) => emit_error(&err.to_string()),
        };
    }

    let runner = SystemCommandRunner;
    let backend = SystemdIwdBackend::with_bluetooth_tui_override(&runner, bt_override.clone());

    match opts.action {
        CliAction::Status => match backend.snapshot() {
            Ok(snapshot) => emit_json(&snapshot),
            Err(err) => emit_error(&err.to_string()),
        },
        CliAction::WifiScan { iface } => match backend.scan_wifi(&iface) {
            Ok(networks) => emit_json(&WifiScanPayload {
                version: NETWORK_CONTRACT_VERSION,
                interface: iface,
                networks,
            }),
            Err(err) => emit_error(&err.to_string()),
        },
        CliAction::WifiConnect { iface, ssid, .. } => {
            match backend.connect_wifi(&iface, &ssid, passphrase.as_deref()) {
                Ok(()) => emit_json(&ActionStatusPayload {
                    version: NETWORK_CONTRACT_VERSION,
                    action: "wifi_connect",
                    interface: Some(&iface),
                    ssid: Some(&ssid),
                    powered: None,
                    vpn_kind: None,
                    profile: None,
                    status: "ok",
                }),
                Err(err) => emit_error(&err.to_string()),
            }
        }
        CliAction::WifiDisconnect { iface } => match backend.disconnect_wifi(&iface) {
            Ok(()) => emit_json(&ActionStatusPayload {
                version: NETWORK_CONTRACT_VERSION,
                action: "wifi_disconnect",
                interface: Some(&iface),
                ssid: None,
                powered: None,
                vpn_kind: None,
                profile: None,
                status: "ok",
            }),
            Err(err) => emit_error(&err.to_string()),
        },
        CliAction::BtStatus => match backend.bluetooth_status() {
            Ok(bluetooth) => emit_json(&BtStatusPayload {
                version: NETWORK_CONTRACT_VERSION,
                bluetooth,
            }),
            Err(err) => emit_error(&err.to_string()),
        },
        CliAction::BtPower { powered } => match backend.set_bluetooth_power(powered) {
            Ok(()) => emit_json(&ActionStatusPayload {
                version: NETWORK_CONTRACT_VERSION,
                action: "bt_power",
                interface: None,
                ssid: None,
                powered: Some(powered),
                vpn_kind: None,
                profile: None,
                status: "ok",
            }),
            Err(err) => emit_error(&err.to_string()),
        },
        CliAction::BtLaunchCmd => match resolve_bluetooth_tui_command(bt_override.as_deref()) {
            Ok(tui_command) => emit_json(&BtLaunchPayload {
                version: NETWORK_CONTRACT_VERSION,
                tui_command,
            }),
            Err(err) => emit_error(&err.to_string()),
        },
        CliAction::VpnList => {
            match resolve_vpn_list(
                &runner,
                Path::new(WIREGUARD_DIR),
                Path::new(OPENVPN_CLIENT_DIR),
            ) {
                Ok(list) => emit_json(&VpnListPayload {
                    version: NETWORK_CONTRACT_VERSION,
                    wireguard: list.wireguard,
                    openvpn: list.openvpn,
                }),
                Err(err) => emit_error(&err.to_string()),
            }
        }
        CliAction::VpnImportFile { kind, profile, .. } => {
            let Some(raw) = validated_vpn_config else {
                return emit_error("internal error: missing validated VPN config");
            };
            match run_polkit_helper(
                &runner,
                &["install", kind.as_str(), &profile],
                Some(raw.as_bytes()),
            ) {
                Ok(()) => emit_json(&ActionStatusPayload {
                    version: NETWORK_CONTRACT_VERSION,
                    action: "vpn_import_file",
                    interface: None,
                    ssid: None,
                    powered: None,
                    vpn_kind: Some(kind),
                    profile: Some(&profile),
                    status: "ok",
                }),
                Err(err) => emit_error(&err.to_string()),
            }
        }
        CliAction::VpnImportManual { kind, profile } => {
            let Some(rendered) = validated_vpn_config else {
                return emit_error("internal error: missing rendered VPN config");
            };
            match run_polkit_helper(
                &runner,
                &["install", kind.as_str(), &profile],
                Some(rendered.as_bytes()),
            ) {
                Ok(()) => emit_json(&ActionStatusPayload {
                    version: NETWORK_CONTRACT_VERSION,
                    action: "vpn_import_manual",
                    interface: None,
                    ssid: None,
                    powered: None,
                    vpn_kind: Some(kind),
                    profile: Some(&profile),
                    status: "ok",
                }),
                Err(err) => emit_error(&err.to_string()),
            }
        }
        CliAction::VpnRemove { kind, profile } => {
            if let Err(err) = validate_vpn_profile_name(&profile) {
                return emit_error(&err.to_string());
            }
            match run_polkit_helper(&runner, &["remove", kind.as_str(), &profile], None) {
                Ok(()) => emit_json(&ActionStatusPayload {
                    version: NETWORK_CONTRACT_VERSION,
                    action: "vpn_remove",
                    interface: None,
                    ssid: None,
                    powered: None,
                    vpn_kind: Some(kind),
                    profile: Some(&profile),
                    status: "ok",
                }),
                Err(err) => emit_error(&err.to_string()),
            }
        }
        CliAction::VpnService {
            kind,
            profile,
            action: svc_action,
        } => {
            if let Err(err) = validate_vpn_profile_name(&profile) {
                return emit_error(&err.to_string());
            }
            match run_polkit_helper(
                &runner,
                &["service", kind.as_str(), &profile, svc_action.as_str()],
                None,
            ) {
                Ok(()) => {
                    let action_name = format!("vpn_{}", svc_action.as_str());
                    emit_json(&ActionStatusPayload {
                        version: NETWORK_CONTRACT_VERSION,
                        action: &action_name,
                        interface: None,
                        ssid: None,
                        powered: None,
                        vpn_kind: Some(kind),
                        profile: Some(&profile),
                        status: "ok",
                    })
                }
                Err(err) => emit_error(&err.to_string()),
            }
        }
        CliAction::Help => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn parses_cli_subcommands_and_flags() {
        assert_eq!(
            parse_args(s(&["status"])).unwrap(),
            CliOptions {
                action: CliAction::Status,
                dry_run: false,
            }
        );
        assert_eq!(
            parse_args(s(&["--dry-run", "wifi", "scan", "wlan0"])).unwrap(),
            CliOptions {
                action: CliAction::WifiScan {
                    iface: "wlan0".to_owned(),
                },
                dry_run: true,
            }
        );
        assert_eq!(
            parse_args(s(&[
                "wifi",
                "connect",
                "wlan0",
                "Office Guest Net",
                "--passphrase-stdin",
                "--dry-run",
            ]))
            .unwrap(),
            CliOptions {
                action: CliAction::WifiConnect {
                    iface: "wlan0".to_owned(),
                    ssid: "Office Guest Net".to_owned(),
                    passphrase_stdin: true,
                },
                dry_run: true,
            }
        );
        assert_eq!(
            parse_args(s(&["bt", "power", "on"])).unwrap(),
            CliOptions {
                action: CliAction::BtPower { powered: true },
                dry_run: false,
            }
        );
        assert_eq!(
            parse_args(s(&["bt", "launch-cmd"])).unwrap(),
            CliOptions {
                action: CliAction::BtLaunchCmd,
                dry_run: false,
            }
        );
        assert_eq!(
            parse_args(s(&["vpn", "list"])).unwrap(),
            CliOptions {
                action: CliAction::VpnList,
                dry_run: false,
            }
        );
        assert_eq!(
            parse_args(s(&[
                "vpn",
                "import-file",
                "wireguard",
                "office",
                "/tmp/office.conf",
                "--dry-run",
            ]))
            .unwrap(),
            CliOptions {
                action: CliAction::VpnImportFile {
                    kind: VpnKind::WireGuard,
                    profile: "office".to_owned(),
                    path: PathBuf::from("/tmp/office.conf"),
                },
                dry_run: true,
            }
        );
        assert_eq!(
            parse_args(s(&[
                "vpn",
                "import-manual",
                "openvpn",
                "corp",
                "--json-stdin",
            ]))
            .unwrap(),
            CliOptions {
                action: CliAction::VpnImportManual {
                    kind: VpnKind::OpenVpn,
                    profile: "corp".to_owned(),
                },
                dry_run: false,
            }
        );
        assert_eq!(
            parse_args(s(&["vpn", "up", "wireguard", "office"])).unwrap(),
            CliOptions {
                action: CliAction::VpnService {
                    kind: VpnKind::WireGuard,
                    profile: "office".to_owned(),
                    action: VpnServiceAction::Up,
                },
                dry_run: false,
            }
        );
        assert_eq!(
            parse_args(s(&["vpn", "remove", "openvpn", "corp"])).unwrap(),
            CliOptions {
                action: CliAction::VpnRemove {
                    kind: VpnKind::OpenVpn,
                    profile: "corp".to_owned(),
                },
                dry_run: false,
            }
        );
        assert!(parse_args(s(&["vpn", "import-manual", "wireguard", "office"])).is_err());
    }

    #[test]
    fn dry_run_validates_and_redacts_passphrase() {
        let plan = build_dry_run_payload(
            &CliAction::WifiConnect {
                iface: "wlan0".to_owned(),
                ssid: "example-wifi".to_owned(),
                passphrase_stdin: true,
            },
            None,
            true,
        )
        .expect("valid dry-run plan");
        let serialized = serde_json::to_string(&plan).unwrap();
        assert!(serialized.contains("<redacted>"));
        assert!(serialized.contains("example-wifi"));

        let bad_iface = build_dry_run_payload(
            &CliAction::WifiScan {
                iface: "../eth0".to_owned(),
            },
            None,
            false,
        );
        assert!(bad_iface.is_err());

        let vpn_plan = build_dry_run_payload(
            &CliAction::VpnImportManual {
                kind: VpnKind::WireGuard,
                profile: "office".to_owned(),
            },
            None,
            false,
        )
        .expect("valid vpn dry-run plan");
        let vpn_json = serde_json::to_string(&vpn_plan).unwrap();
        assert!(vpn_json.contains(POLKIT_HELPER_PATH));
        assert!(vpn_json.contains("\"stdin_redacted\":true"));

        let bad_profile = build_dry_run_payload(
            &CliAction::VpnRemove {
                kind: VpnKind::WireGuard,
                profile: "../escape".to_owned(),
            },
            None,
            false,
        );
        assert!(bad_profile.is_err());
    }

    #[test]
    fn vpn_list_falls_back_to_polkit_helper_on_permission_denied() {
        use std::cell::RefCell;
        use tycho_network::CommandOutput;

        #[derive(Default)]
        struct RecordingRunner {
            calls: RefCell<Vec<(String, Vec<String>)>>,
            stdout: String,
            status_code: i32,
        }

        impl CommandRunner for RecordingRunner {
            fn run(
                &self,
                program: &str,
                args: &[&str],
                _stdin: Option<&[u8]>,
            ) -> Result<CommandOutput, NetworkError> {
                self.calls.borrow_mut().push((
                    program.to_owned(),
                    args.iter().map(|arg| (*arg).to_owned()).collect(),
                ));
                Ok(CommandOutput {
                    status_code: self.status_code,
                    stdout: self.stdout.clone(),
                    stderr: String::new(),
                })
            }
        }

        let base = env::temp_dir().join(format!(
            "tycho-vpn-list-fallback-test-{}",
            std::process::id()
        ));
        let wg_dir = base.join("wireguard");
        let ovpn_dir = base.join("openvpn");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&wg_dir).unwrap();
        std::fs::create_dir_all(&ovpn_dir).unwrap();
        std::fs::write(wg_dir.join("office.conf"), "[Interface]\n").unwrap();
        std::fs::write(ovpn_dir.join("corp.conf"), "remote example.com 1194\n").unwrap();

        // (a) Readable directories succeed directly with zero CommandRunner calls.
        let direct_runner = RecordingRunner::default();
        let direct_list = resolve_vpn_list(&direct_runner, &wg_dir, &ovpn_dir).unwrap();
        assert_eq!(
            direct_list,
            VpnProfileList {
                wireguard: vec!["office".to_owned()],
                openvpn: vec!["corp".to_owned()],
            }
        );
        assert!(direct_runner.calls.borrow().is_empty());

        // Nonexistent directories also return empty lists with zero CommandRunner calls.
        let missing_list = resolve_vpn_list(
            &direct_runner,
            &base.join("missing-wg"),
            &base.join("missing-ovpn"),
        )
        .unwrap();
        assert_eq!(
            missing_list,
            VpnProfileList {
                wireguard: Vec::new(),
                openvpn: Vec::new(),
            }
        );
        assert!(direct_runner.calls.borrow().is_empty());

        // (b1) Real 0o000 directory test when running non-root (restore 0o700 before cleanup).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked_dir = base.join("locked-wg");
            std::fs::create_dir_all(&locked_dir).unwrap();
            std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o000)).unwrap();

            let is_unprivileged = matches!(
                std::fs::read_dir(&locked_dir),
                Err(err) if err.kind() == io::ErrorKind::PermissionDenied
            );
            if is_unprivileged {
                let runner = RecordingRunner {
                    calls: RefCell::new(Vec::new()),
                    stdout: r#"{"wireguard":["zeta","alpha"],"openvpn":["corp"]}"#.to_owned(),
                    status_code: 0,
                };
                let listed = resolve_vpn_list(&runner, &locked_dir, &ovpn_dir).unwrap();
                assert_eq!(
                    listed,
                    VpnProfileList {
                        wireguard: vec!["alpha".to_owned(), "zeta".to_owned()],
                        openvpn: vec!["corp".to_owned()],
                    }
                );
                let calls = runner.calls.borrow();
                assert_eq!(calls.len(), 1);
                assert_eq!(calls[0].0, "pkexec");
                assert_eq!(
                    calls[0].1,
                    vec![POLKIT_HELPER_PATH.to_owned(), "list".to_owned()]
                );
            }

            std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }

        // (b2) Deterministic injected PermissionDenied test (works under root containers too).
        let injected_runner = RecordingRunner {
            calls: RefCell::new(Vec::new()),
            stdout: r#"{"wireguard":["beta","alpha"],"openvpn":["branch","corp"]}"#.to_owned(),
            status_code: 0,
        };
        let injected_list = resolve_vpn_list_with(
            &injected_runner,
            &wg_dir,
            &ovpn_dir,
            |_dir, kind| match kind {
                VpnKind::WireGuard => Err(NetworkError::Io(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "permission denied",
                ))),
                VpnKind::OpenVpn => Ok(vec!["corp".to_owned()]),
            },
        )
        .unwrap();
        assert_eq!(
            injected_list,
            VpnProfileList {
                wireguard: vec!["alpha".to_owned(), "beta".to_owned()],
                openvpn: vec!["branch".to_owned(), "corp".to_owned()],
            }
        );
        {
            let calls = injected_runner.calls.borrow();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].0, "pkexec");
            assert_eq!(
                calls[0].1,
                vec![POLKIT_HELPER_PATH.to_owned(), "list".to_owned()]
            );
        }

        // Non-PermissionDenied errors propagate directly without invoking pkexec.
        let non_perm_runner = RecordingRunner::default();
        let non_perm_err = resolve_vpn_list_with(&non_perm_runner, &wg_dir, &ovpn_dir, |_, _| {
            Err(NetworkError::Io(io::Error::other("i/o fault")))
        });
        assert!(matches!(non_perm_err, Err(NetworkError::Io(_))));
        assert!(non_perm_runner.calls.borrow().is_empty());

        // (c) Malformed helper JSON returns ParseError.
        let bad_json_runner = RecordingRunner {
            calls: RefCell::new(Vec::new()),
            stdout: "{not-json".to_owned(),
            status_code: 0,
        };
        let bad_json_err = resolve_vpn_list_with(&bad_json_runner, &wg_dir, &ovpn_dir, |_, _| {
            Err(NetworkError::Io(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "permission denied",
            )))
        });
        assert!(matches!(bad_json_err, Err(NetworkError::ParseError(_))));

        // (c) Invalid profile stem from helper stdout returns Validation error.
        let bad_stem_runner = RecordingRunner {
            calls: RefCell::new(Vec::new()),
            stdout: r#"{"wireguard":["../evil"],"openvpn":[]}"#.to_owned(),
            status_code: 0,
        };
        let bad_stem_err = resolve_vpn_list_with(&bad_stem_runner, &wg_dir, &ovpn_dir, |_, _| {
            Err(NetworkError::Io(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "permission denied",
            )))
        });
        assert!(matches!(bad_stem_err, Err(NetworkError::Validation(_))));

        // (d) `vpn list --dry-run` includes the planned pkexec helper command.
        let dry_run = build_dry_run_payload(&CliAction::VpnList, None, false).unwrap();
        assert_eq!(dry_run.action, "vpn_list");
        assert_eq!(dry_run.commands.len(), 1);
        assert_eq!(dry_run.commands[0].program, "pkexec");
        assert_eq!(
            dry_run.commands[0].args,
            vec![POLKIT_HELPER_PATH.to_owned(), "list".to_owned()]
        );
        assert_eq!(dry_run.commands[0].stdin_redacted, None);

        let _ = std::fs::remove_dir_all(&base);
    }
}
