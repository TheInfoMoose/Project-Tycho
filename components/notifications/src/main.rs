use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use tycho_notifications::ui::{
    default_control_socket_path, format_daemon_dry_run_summary, run_notifications_daemon,
};
use tycho_notifications::{
    send_control_request, send_dbus_test_notification, ControlRequest, NotificationError,
    NotificationsConfig,
};

enum CliAction {
    RunDaemon,
    DryRun,
    Status,
    SetDnd(bool),
    ToggleDnd,
    DismissAll,
    NotifyTest { summary: String, body: String },
    Help,
}

struct CliOptions {
    config_path: Option<PathBuf>,
    control_socket: Option<PathBuf>,
    action: CliAction,
}

fn print_help() {
    println!(
        "tycho-notifications — Project-Tycho org.freedesktop.Notifications daemon\n\n\
         USAGE:\n\
           tycho-notifications [OPTIONS]\n\n\
         OPTIONS:\n\
           --config <PATH>                Load TOML configuration from PATH\n\
           --control-socket <PATH>        Override hardened 0o600 control socket path\n\
           --dry-run                      Print resolved daemon/layer-shell summary and exit\n\
           --status                       Query running daemon status via control socket\n\
           --dnd <on|off|toggle>          Set or toggle Do Not Disturb mode via control socket\n\
           --dismiss-all                  Dismiss all active notifications via control socket\n\
           --notify-test <SUMMARY> [BODY] Send a test notification over session D-Bus\n\
           -h, --help                     Print this help message"
    );
}

fn parse_args<I>(mut args: I) -> Result<CliOptions, NotificationError>
where
    I: Iterator<Item = String>,
{
    let mut config_path = None;
    let mut control_socket = None;
    let mut action = CliAction::RunDaemon;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                action = CliAction::Help;
                break;
            }
            "--config" => {
                let path = args.next().ok_or_else(|| {
                    NotificationError::Validation("--config requires a path argument".to_owned())
                })?;
                config_path = Some(PathBuf::from(path));
            }
            "--control-socket" => {
                let path = args.next().ok_or_else(|| {
                    NotificationError::Validation(
                        "--control-socket requires a path argument".to_owned(),
                    )
                })?;
                control_socket = Some(PathBuf::from(path));
            }
            "--dry-run" => {
                action = CliAction::DryRun;
            }
            "--status" => {
                action = CliAction::Status;
            }
            "--dnd" => {
                let mode = args.next().ok_or_else(|| {
                    NotificationError::Validation(
                        "--dnd requires one of: on, off, toggle".to_owned(),
                    )
                })?;
                action = match mode.as_str() {
                    "on" => CliAction::SetDnd(true),
                    "off" => CliAction::SetDnd(false),
                    "toggle" => CliAction::ToggleDnd,
                    other => {
                        return Err(NotificationError::Validation(format!(
                            "invalid --dnd mode `{other}`; expected on, off, or toggle"
                        )));
                    }
                };
            }
            "--dismiss-all" => {
                action = CliAction::DismissAll;
            }
            "--notify-test" => {
                let summary = args.next().ok_or_else(|| {
                    NotificationError::Validation(
                        "--notify-test requires a <SUMMARY> argument".to_owned(),
                    )
                })?;
                let body = args.next().unwrap_or_default();
                action = CliAction::NotifyTest { summary, body };
            }
            other => {
                return Err(NotificationError::Validation(format!(
                    "unrecognized argument `{other}` (try --help)"
                )));
            }
        }
    }

    Ok(CliOptions {
        config_path,
        control_socket,
        action,
    })
}

fn run() -> Result<(), NotificationError> {
    let opts = parse_args(env::args().skip(1))?;

    if matches!(opts.action, CliAction::Help) {
        print_help();
        return Ok(());
    }

    let config = match opts.config_path {
        Some(ref path) => NotificationsConfig::load_from_path(path)?,
        None => {
            let cfg = NotificationsConfig::default();
            cfg.validate()?;
            cfg
        }
    };

    let control_socket = opts
        .control_socket
        .unwrap_or_else(default_control_socket_path);

    match opts.action {
        CliAction::Help => unreachable!(),
        CliAction::DryRun => {
            print!(
                "{}",
                format_daemon_dry_run_summary(&config, &control_socket)
            );
            Ok(())
        }
        CliAction::Status => {
            let resp = send_control_request(&control_socket, &ControlRequest::Status)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(())
        }
        CliAction::SetDnd(enabled) => {
            let resp = send_control_request(&control_socket, &ControlRequest::SetDnd { enabled })?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(())
        }
        CliAction::ToggleDnd => {
            let resp = send_control_request(&control_socket, &ControlRequest::ToggleDnd)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(())
        }
        CliAction::DismissAll => {
            let resp = send_control_request(&control_socket, &ControlRequest::DismissAll)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(())
        }
        CliAction::NotifyTest { summary, body } => {
            let id = send_dbus_test_notification(&summary, &body)?;
            println!("{id}");
            Ok(())
        }
        CliAction::RunDaemon => run_notifications_daemon(config, control_socket),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tycho-notifications: {err}");
            ExitCode::FAILURE
        }
    }
}
