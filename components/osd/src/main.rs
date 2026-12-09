use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use tycho_osd::ui::{
    default_osd_socket_path, format_osd_dry_run_summary, present_osd_event, run_osd_daemon,
};
use tycho_osd::{parse_osd_envelope_line, send_osd_envelope, OsdConfig, OsdError, IPC_SOCKET_ENV};

const USAGE: &str = "\
Usage: tycho-osd [OPTIONS]

Options:
  --config <PATH>             Load TOML configuration from PATH
  --socket <PATH>             Override OSD Unix socket path (default: $XDG_RUNTIME_DIR/tycho-osd.sock)
  --compositor-socket <PATH>  Override tycho-compositor IPC socket path (default: $TYCHO_COMPOSITOR_SOCK)
  --send <JSON>               Validate and send a versioned OsdEnvelope JSON line to a running tycho-osd
  --once <JSON>               Validate a single OsdEnvelope JSON line (with --dry-run, prints rendered summary)
  --stdin                     Read newline-delimited OsdEnvelope JSON lines from stdin in daemon mode
  --dry-run                   Print effective layer-shell configuration (and --once presentation) and exit
  -h, --help                  Print this help message and exit
";

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    config_path: Option<PathBuf>,
    socket_path: Option<PathBuf>,
    compositor_socket: Option<PathBuf>,
    send_json: Option<String>,
    once_json: Option<String>,
    read_stdin: bool,
    dry_run: bool,
    show_help: bool,
}

fn parse_args<I>(mut args: I) -> Result<CliArgs, OsdError>
where
    I: Iterator<Item = String>,
{
    let mut parsed = CliArgs {
        config_path: None,
        socket_path: None,
        compositor_socket: None,
        send_json: None,
        once_json: None,
        read_stdin: false,
        dry_run: false,
        show_help: false,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                parsed.show_help = true;
            }
            "--config" => {
                let value = args.next().ok_or_else(|| {
                    OsdError::Validation("--config requires a file path".to_owned())
                })?;
                parsed.config_path = Some(PathBuf::from(value));
            }
            "--socket" => {
                let value = args.next().ok_or_else(|| {
                    OsdError::Validation("--socket requires a socket path".to_owned())
                })?;
                parsed.socket_path = Some(PathBuf::from(value));
            }
            "--compositor-socket" => {
                let value = args.next().ok_or_else(|| {
                    OsdError::Validation("--compositor-socket requires a socket path".to_owned())
                })?;
                parsed.compositor_socket = Some(PathBuf::from(value));
            }
            "--send" => {
                let value = args.next().ok_or_else(|| {
                    OsdError::Validation("--send requires an OsdEnvelope JSON string".to_owned())
                })?;
                parsed.send_json = Some(value);
            }
            "--once" => {
                let value = args.next().ok_or_else(|| {
                    OsdError::Validation("--once requires an OsdEnvelope JSON string".to_owned())
                })?;
                parsed.once_json = Some(value);
            }
            "--stdin" => {
                parsed.read_stdin = true;
            }
            "--dry-run" => {
                parsed.dry_run = true;
            }
            other => {
                return Err(OsdError::Validation(format!(
                    "unrecognized argument `{other}` (use --help for usage)"
                )));
            }
        }
    }

    if parsed.send_json.is_some() && parsed.once_json.is_some() {
        return Err(OsdError::Validation(
            "--send and --once cannot be used together".to_owned(),
        ));
    }

    Ok(parsed)
}

fn run() -> Result<(), OsdError> {
    let args = parse_args(env::args().skip(1))?;

    if args.show_help {
        print!("{USAGE}");
        return Ok(());
    }

    let config = match args.config_path {
        Some(path) => OsdConfig::load_from_path(&path)?,
        None => {
            let cfg = OsdConfig::default();
            cfg.validate()?;
            cfg
        }
    };

    let osd_socket = args
        .socket_path
        .or_else(|| config.socket_path.clone())
        .unwrap_or_else(default_osd_socket_path);

    let compositor_socket = args.compositor_socket.or_else(|| {
        env::var_os(IPC_SOCKET_ENV)
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
    });

    if let Some(json) = args.send_json {
        let envelope = parse_osd_envelope_line(&json)?;
        return send_osd_envelope(&osd_socket, &envelope);
    }

    if args.dry_run {
        let sample = match args.once_json {
            Some(json) => {
                let envelope = parse_osd_envelope_line(&json)?;
                Some(present_osd_event(&envelope.event, config.width_px))
            }
            None => None,
        };
        print!(
            "{}",
            format_osd_dry_run_summary(
                &config,
                &osd_socket,
                compositor_socket.as_deref(),
                sample.as_ref(),
            )
        );
        return Ok(());
    }

    if let Some(json) = args.once_json {
        let envelope = parse_osd_envelope_line(&json)?;
        return send_osd_envelope(&osd_socket, &envelope);
    }

    run_osd_daemon(config, osd_socket, compositor_socket, args.read_stdin)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tycho-osd: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<CliArgs, OsdError> {
        parse_args(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn osd_cli_parses_flags_and_rejects_conflicts() {
        assert_eq!(
            parse(&[]).expect("default args"),
            CliArgs {
                config_path: None,
                socket_path: None,
                compositor_socket: None,
                send_json: None,
                once_json: None,
                read_stdin: false,
                dry_run: false,
                show_help: false,
            }
        );

        assert!(parse(&["-h"]).expect("-h").show_help);
        assert!(parse(&["--help"]).expect("--help").show_help);

        let send_json = r#"{"version":1,"event":{"kind":"caps_lock","active":true}}"#;
        let parsed_send = parse(&[
            "--config",
            "/tmp/osd.toml",
            "--socket",
            "/tmp/osd.sock",
            "--compositor-socket",
            "/tmp/comp.sock",
            "--send",
            send_json,
            "--stdin",
        ])
        .expect("parse send and paths");
        assert_eq!(
            parsed_send.config_path,
            Some(PathBuf::from("/tmp/osd.toml"))
        );
        assert_eq!(
            parsed_send.socket_path,
            Some(PathBuf::from("/tmp/osd.sock"))
        );
        assert_eq!(
            parsed_send.compositor_socket,
            Some(PathBuf::from("/tmp/comp.sock"))
        );
        assert_eq!(parsed_send.send_json.as_deref(), Some(send_json));
        assert_eq!(parsed_send.once_json, None);
        assert!(parsed_send.read_stdin);
        assert!(!parsed_send.dry_run);
        assert!(!parsed_send.show_help);

        let once_json = r#"{"version":1,"event":{"kind":"volume","volume_pct":65,"muted":false}}"#;
        let parsed_once = parse(&["--once", once_json]).expect("parse --once");
        assert_eq!(parsed_once.once_json.as_deref(), Some(once_json));
        assert_eq!(parsed_once.send_json, None);
        assert!(!parsed_once.dry_run);

        let parsed_dry_once =
            parse(&["--dry-run", "--once", once_json]).expect("parse --dry-run --once");
        assert!(parsed_dry_once.dry_run);
        assert_eq!(parsed_dry_once.once_json.as_deref(), Some(once_json));

        assert!(matches!(
            parse(&["--send", send_json, "--once", once_json]),
            Err(OsdError::Validation(_))
        ));
        assert!(matches!(
            parse(&["--once", once_json, "--send", send_json]),
            Err(OsdError::Validation(_))
        ));

        for flag in [
            "--config",
            "--socket",
            "--compositor-socket",
            "--send",
            "--once",
        ] {
            assert!(
                matches!(parse(&[flag]), Err(OsdError::Validation(_))),
                "expected missing value error for {flag}"
            );
        }

        assert!(matches!(
            parse(&["--unknown-flag"]),
            Err(OsdError::Validation(_))
        ));
    }
}
