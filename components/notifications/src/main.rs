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

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    RunDaemon,
    DryRun,
    Status,
    SetDnd(bool),
    ToggleDnd,
    DismissAll,
    History,
    ToggleHistory,
    ClearHistory,
    NotifyTest { summary: String, body: String },
    Help,
}

#[derive(Debug, PartialEq, Eq)]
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
           --history                      Query bounded notification history via control socket\n\
           --history-drawer               Toggle notification history drawer via control socket\n\
           --clear-history                Clear notification history via control socket\n\
           --notify-test [--] <SUMMARY> [BODY]\n\
                                          Send a test notification over session D-Bus\n\
           -h, --help                     Print this help message"
    );
}

fn is_known_cli_flag(arg: &str) -> bool {
    matches!(
        arg,
        "-h" | "--help"
            | "--config"
            | "--control-socket"
            | "--dry-run"
            | "--status"
            | "--dnd"
            | "--dismiss-all"
            | "--history"
            | "--history-drawer"
            | "--clear-history"
            | "--notify-test"
    )
}

fn set_action(
    slot: &mut Option<CliAction>,
    next: CliAction,
    flag: &str,
) -> Result<(), NotificationError> {
    if slot.is_some() {
        return Err(NotificationError::Validation(format!(
            "conflicting action flag `{flag}`; specify at most one action"
        )));
    }
    *slot = Some(next);
    Ok(())
}

fn parse_args<I>(args: I) -> Result<CliOptions, NotificationError>
where
    I: Iterator<Item = String>,
{
    let mut args = args.peekable();
    let mut config_path = None;
    let mut control_socket = None;
    let mut action: Option<CliAction> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(CliOptions {
                    config_path,
                    control_socket,
                    action: CliAction::Help,
                });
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
                set_action(&mut action, CliAction::DryRun, "--dry-run")?;
            }
            "--status" => {
                set_action(&mut action, CliAction::Status, "--status")?;
            }
            "--dnd" => {
                let mode = args.next().ok_or_else(|| {
                    NotificationError::Validation(
                        "--dnd requires one of: on, off, toggle".to_owned(),
                    )
                })?;
                let parsed = match mode.as_str() {
                    "on" => CliAction::SetDnd(true),
                    "off" => CliAction::SetDnd(false),
                    "toggle" => CliAction::ToggleDnd,
                    other => {
                        return Err(NotificationError::Validation(format!(
                            "invalid --dnd mode `{other}`; expected on, off, or toggle"
                        )));
                    }
                };
                set_action(&mut action, parsed, "--dnd")?;
            }
            "--dismiss-all" => {
                set_action(&mut action, CliAction::DismissAll, "--dismiss-all")?;
            }
            "--history" => {
                set_action(&mut action, CliAction::History, "--history")?;
            }
            "--history-drawer" => {
                set_action(&mut action, CliAction::ToggleHistory, "--history-drawer")?;
            }
            "--clear-history" => {
                set_action(&mut action, CliAction::ClearHistory, "--clear-history")?;
            }
            "--notify-test" => {
                let (summary, body) = if args.peek().map(String::as_str) == Some("--") {
                    let _ = args.next();
                    let summary = args.next().ok_or_else(|| {
                        NotificationError::Validation(
                            "--notify-test requires a <SUMMARY> argument".to_owned(),
                        )
                    })?;
                    let body = args.next().unwrap_or_default();
                    (summary, body)
                } else {
                    let summary = match args.peek() {
                        Some(val) if !is_known_cli_flag(val) => args.next().unwrap_or_default(),
                        _ => {
                            return Err(NotificationError::Validation(
                                "--notify-test requires a <SUMMARY> argument".to_owned(),
                            ));
                        }
                    };
                    let body = match args.peek() {
                        Some(next) if !is_known_cli_flag(next) => args.next().unwrap_or_default(),
                        _ => String::new(),
                    };
                    (summary, body)
                };
                set_action(
                    &mut action,
                    CliAction::NotifyTest { summary, body },
                    "--notify-test",
                )?;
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
        action: action.unwrap_or(CliAction::RunDaemon),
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
        CliAction::History => {
            let resp = send_control_request(&control_socket, &ControlRequest::History)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(())
        }
        CliAction::ToggleHistory => {
            let resp = send_control_request(&control_socket, &ControlRequest::ToggleHistory)?;
            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(())
        }
        CliAction::ClearHistory => {
            let resp = send_control_request(&control_socket, &ControlRequest::ClearHistory)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &[&str]) -> Result<CliOptions, NotificationError> {
        parse_args(raw.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn notifications_cli_parses_flags_and_notify_test_boundaries() {
        assert_eq!(
            parse(&[]).expect("empty args"),
            CliOptions {
                config_path: None,
                control_socket: None,
                action: CliAction::RunDaemon,
            }
        );

        assert_eq!(parse(&["-h"]).expect("-h").action, CliAction::Help);
        assert_eq!(parse(&["--help"]).expect("--help").action, CliAction::Help);
        assert_eq!(
            parse(&["--dry-run"]).expect("--dry-run").action,
            CliAction::DryRun
        );
        assert_eq!(
            parse(&["--status"]).expect("--status").action,
            CliAction::Status
        );
        assert_eq!(
            parse(&["--dnd", "on"]).expect("--dnd on").action,
            CliAction::SetDnd(true)
        );
        assert_eq!(
            parse(&["--dnd", "off"]).expect("--dnd off").action,
            CliAction::SetDnd(false)
        );
        assert_eq!(
            parse(&["--dnd", "toggle"]).expect("--dnd toggle").action,
            CliAction::ToggleDnd
        );
        assert_eq!(
            parse(&["--dismiss-all"]).expect("--dismiss-all").action,
            CliAction::DismissAll
        );

        assert_eq!(
            parse(&["--notify-test", "Summary"]).expect("notify-test summary only"),
            CliOptions {
                config_path: None,
                control_socket: None,
                action: CliAction::NotifyTest {
                    summary: "Summary".to_owned(),
                    body: String::new(),
                },
            }
        );

        assert_eq!(
            parse(&["--notify-test", "Summary", "Body"]).expect("notify-test with body"),
            CliOptions {
                config_path: None,
                control_socket: None,
                action: CliAction::NotifyTest {
                    summary: "Summary".to_owned(),
                    body: "Body".to_owned(),
                },
            }
        );

        assert_eq!(
            parse(&["--notify-test", "Summary", "--config", "/tmp/example.toml"])
                .expect("notify-test followed by --config"),
            CliOptions {
                config_path: Some(PathBuf::from("/tmp/example.toml")),
                control_socket: None,
                action: CliAction::NotifyTest {
                    summary: "Summary".to_owned(),
                    body: String::new(),
                },
            }
        );

        assert_eq!(
            parse(&["--notify-test", "Summary", "--help"])
                .expect("notify-test followed by --help")
                .action,
            CliAction::Help
        );

        assert!(matches!(
            parse(&["--notify-test", "--config", "/tmp/example.toml"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--dnd", "invalid"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--status", "--dry-run"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--dismiss-all", "--dnd", "on"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--config"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--control-socket"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--dnd"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--notify-test"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--unknown-flag"]),
            Err(NotificationError::Validation(_))
        ));
    }

    #[test]
    fn notifications_cli_accepts_history_flags_and_leading_hyphen_notify_test() {
        assert_eq!(
            parse(&["--history"]).expect("--history").action,
            CliAction::History
        );
        assert_eq!(
            parse(&["--history-drawer"])
                .expect("--history-drawer")
                .action,
            CliAction::ToggleHistory
        );
        assert_eq!(
            parse(&["--clear-history"]).expect("--clear-history").action,
            CliAction::ClearHistory
        );

        assert_eq!(
            parse(&["--notify-test", "-5C", "-10C"]).expect("leading-hyphen summary and body"),
            CliOptions {
                config_path: None,
                control_socket: None,
                action: CliAction::NotifyTest {
                    summary: "-5C".to_owned(),
                    body: "-10C".to_owned(),
                },
            }
        );

        assert_eq!(
            parse(&["--notify-test", "--", "--config", "-body"])
                .expect("double-dash literal summary and body"),
            CliOptions {
                config_path: None,
                control_socket: None,
                action: CliAction::NotifyTest {
                    summary: "--config".to_owned(),
                    body: "-body".to_owned(),
                },
            }
        );

        assert!(matches!(
            parse(&["--notify-test", "--config", "/tmp/example.toml"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--notify-test", "--"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--history", "--clear-history"]),
            Err(NotificationError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--history-drawer", "--status"]),
            Err(NotificationError::Validation(_))
        ));
    }
}
