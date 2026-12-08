use std::env;
use std::io::{self, Read};
use std::process::ExitCode;

use serde::Serialize;
use tycho_network::{
    resolve_bluetooth_tui_command, validate_interface_name, validate_passphrase, validate_ssid,
    BluetoothStatus, NetworkBackend, NetworkError, SystemCommandRunner, SystemdIwdBackend,
    WifiNetwork, NETWORK_CONTRACT_VERSION,
};

const BT_TUI_ENV_VAR: &str = "TYCHO_BLUETOOTH_TUI";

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
struct PlannedCommand {
    program: String,
    args: Vec<String>,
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
  status                                          Print versioned JSON NetworkSnapshot.
  wifi scan <IFACE>                               Scan and list visible Wi-Fi networks as JSON.
  wifi connect <IFACE> <SSID> [--passphrase-stdin] Connect to a Wi-Fi network.
  wifi disconnect <IFACE>                         Disconnect Wi-Fi interface.
  bt status                                       Print Bluetooth status and TUI slot command as JSON.
  bt power <on|off>                               Power Bluetooth adapter on or off.
  bt launch-cmd                                   Print resolved Bluetooth TUI launcher command as JSON.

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
            CliAction::Status
        }
        "wifi" => {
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
                    },
                    PlannedCommand {
                        program: "bluetoothctl".to_owned(),
                        args: vec!["show".to_owned()],
                    },
                    PlannedCommand {
                        program: "bluetoothctl".to_owned(),
                        args: vec!["devices".to_owned(), "Connected".to_owned()],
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
                    },
                    PlannedCommand {
                        program: "iwctl".to_owned(),
                        args: vec![
                            "station".to_owned(),
                            iface.clone(),
                            "get-networks".to_owned(),
                        ],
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
                    },
                    PlannedCommand {
                        program: "bluetoothctl".to_owned(),
                        args: vec!["devices".to_owned(), "Connected".to_owned()],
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
    }
}
