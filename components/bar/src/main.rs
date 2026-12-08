use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use tycho_bar::ui::{format_bar_dry_run_summary, run_bar_ui};
use tycho_bar::{
    collect_bar_snapshot, BarConfig, BarPosition, SystemBarBackend, IPC_SOCKET_ENV,
    MAX_BAR_HEIGHT_PX, MIN_BAR_HEIGHT_PX,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CliMode {
    RunUi,
    Status,
    DryRun,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    mode: CliMode,
    position: Option<BarPosition>,
    height_px: Option<i32>,
    config: Option<PathBuf>,
    socket: Option<PathBuf>,
}

fn print_usage() {
    println!(
        "\
Usage: tycho-bar [OPTIONS]

Modes (default: launch GTK 4 gtk4-layer-shell bar panel):
  --status                 Collect a one-shot BarSnapshot JSON to stdout and exit 0.
  --dry-run                Print layer-shell layout, narrow/wide labels, and quick-action
                           bindings to stdout without opening a Wayland surface.
  -h, --help               Show this help text.

Options:
  --position <top|bottom>  Override bar edge position (default: top).
  --height <PX>            Override bar height in pixels ({MIN_BAR_HEIGHT_PX}..={MAX_BAR_HEIGHT_PX}).
  --config <PATH>          TOML configuration file path.
  --socket <PATH>          Compositor IPC socket path (defaults to ${IPC_SOCKET_ENV})."
    );
}

fn parse_args<I>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = String>,
{
    let mut mode = CliMode::RunUi;
    let mut mode_explicit = false;
    let mut position: Option<BarPosition> = None;
    let mut height_px: Option<i32> = None;
    let mut config: Option<PathBuf> = None;
    let mut socket: Option<PathBuf> = None;

    let mut set_mode = |next: CliMode| -> Result<(), String> {
        if mode_explicit && mode != next {
            return Err("specify at most one of --status or --dry-run".to_owned());
        }
        mode = next;
        mode_explicit = true;
        Ok(())
    };

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(CliOptions {
                    mode: CliMode::Help,
                    position,
                    height_px,
                    config,
                    socket,
                });
            }
            "--status" => set_mode(CliMode::Status)?,
            "--dry-run" => set_mode(CliMode::DryRun)?,
            "--position" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--position requires a value (top or bottom)".to_owned())?;
                let parsed = match raw.as_str() {
                    "top" => BarPosition::Top,
                    "bottom" => BarPosition::Bottom,
                    other => {
                        return Err(format!(
                            "invalid --position `{other}` (expected `top` or `bottom`)"
                        ));
                    }
                };
                position = Some(parsed);
            }
            "--height" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--height requires an integer pixel value".to_owned())?;
                let px = raw
                    .parse::<i32>()
                    .map_err(|_| format!("invalid --height `{raw}` (expected integer)"))?;
                if !(MIN_BAR_HEIGHT_PX..=MAX_BAR_HEIGHT_PX).contains(&px) {
                    return Err(format!(
                        "--height must be within {MIN_BAR_HEIGHT_PX}..={MAX_BAR_HEIGHT_PX}, got {px}"
                    ));
                }
                height_px = Some(px);
            }
            "--config" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--config requires a file path".to_owned())?;
                config = Some(PathBuf::from(raw));
            }
            "--socket" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--socket requires a path".to_owned())?;
                socket = Some(PathBuf::from(raw));
            }
            other => {
                return Err(format!("unknown argument `{other}`"));
            }
        }
    }

    Ok(CliOptions {
        mode,
        position,
        height_px,
        config,
        socket,
    })
}

fn resolve_socket(cli_socket: Option<PathBuf>) -> Option<PathBuf> {
    if cli_socket.is_some() {
        return cli_socket;
    }
    env::var_os(IPC_SOCKET_ENV)
        .filter(|val| !val.is_empty())
        .map(PathBuf::from)
}

fn main() -> ExitCode {
    let opts = match parse_args(env::args().skip(1)) {
        Ok(opts) => opts,
        Err(msg) => {
            eprintln!("error: {msg}");
            return ExitCode::FAILURE;
        }
    };

    if opts.mode == CliMode::Help {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let mut config = match opts.config.as_deref() {
        Some(path) => match BarConfig::load_from_path(path) {
            Ok(cfg) => cfg,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::FAILURE;
            }
        },
        None => BarConfig::default(),
    };

    if let Some(pos) = opts.position {
        config.position = pos;
    }
    if let Some(px) = opts.height_px {
        config.height_px = px;
    }
    if let Err(err) = config.validate() {
        eprintln!("error: {err}");
        return ExitCode::FAILURE;
    }

    let socket = resolve_socket(opts.socket);

    match opts.mode {
        CliMode::Help => ExitCode::SUCCESS,
        CliMode::Status => {
            let backend = SystemBarBackend::with_compositor_socket(config.clone(), socket);
            let snapshot = collect_bar_snapshot(&backend, &config, Vec::new(), String::new());
            match serde_json::to_string(&snapshot) {
                Ok(json) => {
                    println!("{json}");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: failed to serialize bar snapshot: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        CliMode::DryRun => {
            let backend = SystemBarBackend::with_compositor_socket(config.clone(), socket.clone());
            let snapshot = collect_bar_snapshot(&backend, &config, Vec::new(), String::new());
            print!(
                "{}",
                format_bar_dry_run_summary(&config, &snapshot, socket.as_deref())
            );
            ExitCode::SUCCESS
        }
        CliMode::RunUi => match run_bar_ui(config, socket) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::FAILURE
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn bar_cli_parses_flags_and_rejects_invalid_options() {
        let default_opts = parse_args(to_strings(&[])).expect("default args should parse");
        assert_eq!(
            default_opts,
            CliOptions {
                mode: CliMode::RunUi,
                position: None,
                height_px: None,
                config: None,
                socket: None,
            }
        );

        let status = parse_args(to_strings(&["--status"])).expect("parse --status");
        assert_eq!(status.mode, CliMode::Status);

        let dry_run = parse_args(to_strings(&["--dry-run"])).expect("parse --dry-run");
        assert_eq!(dry_run.mode, CliMode::DryRun);

        let custom = parse_args(to_strings(&[
            "--position",
            "bottom",
            "--height",
            "32",
            "--socket",
            "/tmp/tycho.sock",
        ]))
        .expect("parse position/height/socket");
        assert_eq!(
            custom,
            CliOptions {
                mode: CliMode::RunUi,
                position: Some(BarPosition::Bottom),
                height_px: Some(32),
                config: None,
                socket: Some(PathBuf::from("/tmp/tycho.sock")),
            }
        );

        let help = parse_args(to_strings(&["--help"])).expect("parse --help");
        assert_eq!(help.mode, CliMode::Help);

        let short_help = parse_args(to_strings(&["-h"])).expect("parse -h");
        assert_eq!(short_help.mode, CliMode::Help);

        assert!(parse_args(to_strings(&["--position", "left"])).is_err());
        assert!(parse_args(to_strings(&["--height", "5"])).is_err());
        assert!(parse_args(to_strings(&["--height", "100"])).is_err());
        assert!(parse_args(to_strings(&["--height", "abc"])).is_err());
        assert!(parse_args(to_strings(&["--unknown-flag"])).is_err());
        assert!(parse_args(to_strings(&["--position"])).is_err());
        assert!(parse_args(to_strings(&["--height"])).is_err());
        assert!(parse_args(to_strings(&["--config"])).is_err());
        assert!(parse_args(to_strings(&["--socket"])).is_err());
        assert!(parse_args(to_strings(&["--status", "--dry-run"])).is_err());
    }
}
