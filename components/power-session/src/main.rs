use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;

use tycho_power_session::ui::{
    default_toggle_socket_path, format_menu_dry_run_summary, run_power_menu,
};
use tycho_power_session::{
    ActionRunner, HardwareKey, PowerAction, PowerDispatcher, PowerError, PowerSessionConfig,
    SystemActionRunner, IPC_SOCKET_ENV,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliMode {
    Action(PowerAction),
    Key(HardwareKey),
    Menu,
    ListActions,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    mode: CliMode,
    socket: Option<PathBuf>,
    toggle_socket: Option<PathBuf>,
    config: Option<PathBuf>,
    dry_run: bool,
}

fn print_usage() {
    println!(
        "\
Usage: tycho-power-session [OPTIONS]

Modes (specify one):
  --action <ACTION>        Execute power/session action:
                           lock | suspend | logout | reboot | shutdown | full-power-menu
  --key <KEY>              Dispatch hardware key and emit versioned OSD JSON:
                           volume-up | volume-down | volume-mute | mic-mute |
                           brightness-up | brightness-down |
                           media-play-pause | media-next | media-prev | lid-close
  --menu                   Open the GTK 4 layer-shell power popup menu.
  --list-actions           Print JSON array of canonical power action descriptors.
  -h, --help               Show this help text.

Options:
  --socket <PATH>          Compositor IPC socket path (defaults to ${IPC_SOCKET_ENV}).
  --toggle-socket <PATH>   Single-instance toggle Unix socket path for --menu.
  --config <PATH>          TOML configuration file path.
  --dry-run                Print planned operations without executing system commands or IPC."
    );
}

fn parse_args<I>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = String>,
{
    let mut mode: Option<CliMode> = None;
    let mut socket: Option<PathBuf> = None;
    let mut toggle_socket: Option<PathBuf> = None;
    let mut config: Option<PathBuf> = None;
    let mut dry_run = false;

    let mut set_mode = |next: CliMode| -> Result<(), String> {
        if mode.is_some() {
            return Err(
                "specify only one of --action, --key, --menu, or --list-actions".to_owned(),
            );
        }
        mode = Some(next);
        Ok(())
    };

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(CliOptions {
                    mode: CliMode::Help,
                    socket,
                    toggle_socket,
                    config,
                    dry_run,
                });
            }
            "--action" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--action requires an action name".to_owned())?;
                set_mode(CliMode::Action(PowerAction::from_str(&raw)?))?;
            }
            "--key" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--key requires a key name".to_owned())?;
                set_mode(CliMode::Key(HardwareKey::from_str(&raw)?))?;
            }
            "--menu" => {
                set_mode(CliMode::Menu)?;
            }
            "--list-actions" => {
                set_mode(CliMode::ListActions)?;
            }
            "--socket" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--socket requires a path".to_owned())?;
                socket = Some(PathBuf::from(raw));
            }
            "--toggle-socket" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--toggle-socket requires a path".to_owned())?;
                toggle_socket = Some(PathBuf::from(raw));
            }
            "--config" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--config requires a path".to_owned())?;
                config = Some(PathBuf::from(raw));
            }
            "--dry-run" => {
                dry_run = true;
            }
            other => {
                return Err(format!("unknown argument `{other}`"));
            }
        }
    }

    let Some(mode) = mode else {
        return Err(
            "missing mode (--action, --key, --menu, or --list-actions; see --help)".to_owned(),
        );
    };

    Ok(CliOptions {
        mode,
        socket,
        toggle_socket,
        config,
        dry_run,
    })
}

struct DryRunActionRunner {
    audio_ctl_command: String,
    brightness_ctl_command: String,
}

impl ActionRunner for DryRunActionRunner {
    fn run_output(&mut self, program: &str, args: &[&str]) -> Result<String, PowerError> {
        eprintln!("[dry-run] run: {program} {}", args.join(" "));
        if program == self.audio_ctl_command {
            return Ok(r#"{"version":1,"target":"sink","volume_pct":50,"muted":false,"node_name":null,"node_description":null}"#.to_owned());
        }
        if program == self.brightness_ctl_command && args == ["-m"] {
            return Ok("backlight,backlight,50,50%,100\n".to_owned());
        }
        Ok(String::new())
    }

    fn spawn_detached(&mut self, program: &str, args: &[&str]) -> Result<(), PowerError> {
        eprintln!("[dry-run] spawn: {program} {}", args.join(" "));
        Ok(())
    }

    fn exit_compositor(&mut self, socket_path: &Path) -> Result<(), PowerError> {
        eprintln!(
            "[dry-run] ipc ExitSession -> {}",
            socket_path.to_string_lossy()
        );
        Ok(())
    }
}

fn resolve_socket(cli_socket: Option<PathBuf>) -> Option<PathBuf> {
    if cli_socket.is_some() {
        return cli_socket;
    }
    env::var_os(IPC_SOCKET_ENV)
        .filter(|val| !val.is_empty())
        .map(PathBuf::from)
}

fn run_with_dispatcher<R: ActionRunner>(
    dispatcher: &mut PowerDispatcher<R>,
    mode: CliMode,
    socket: Option<&Path>,
) -> Result<(), PowerError> {
    match mode {
        CliMode::Action(action) => dispatcher.execute_action(action, socket),
        CliMode::Key(key) => {
            if let Some(event) = dispatcher.handle_key(key, socket)? {
                let json = serde_json::to_string(&event.into_envelope())?;
                println!("{json}");
            }
            Ok(())
        }
        CliMode::Menu | CliMode::ListActions | CliMode::Help => Ok(()),
    }
}

fn main() -> ExitCode {
    let opts = match parse_args(env::args().skip(1)) {
        Ok(opts) => opts,
        Err(msg) => {
            eprintln!("error: {msg}");
            return ExitCode::FAILURE;
        }
    };

    match opts.mode {
        CliMode::Help => {
            print_usage();
            return ExitCode::SUCCESS;
        }
        CliMode::ListActions => match serde_json::to_string(&PowerAction::all_descriptors()) {
            Ok(json) => {
                println!("{json}");
                return ExitCode::SUCCESS;
            }
            Err(err) => {
                eprintln!("error: failed to serialize action descriptors: {err}");
                return ExitCode::FAILURE;
            }
        },
        CliMode::Action(_) | CliMode::Key(_) | CliMode::Menu => {}
    }

    let config = match opts.config.as_deref() {
        Some(path) => match PowerSessionConfig::load_from_path(path) {
            Ok(cfg) => cfg,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::FAILURE;
            }
        },
        None => PowerSessionConfig::default(),
    };

    let socket = resolve_socket(opts.socket);

    if opts.mode == CliMode::Menu {
        let toggle_socket = opts
            .toggle_socket
            .unwrap_or_else(default_toggle_socket_path);
        if opts.dry_run {
            print!(
                "{}",
                format_menu_dry_run_summary(&config, &toggle_socket, socket.as_deref())
            );
            return ExitCode::SUCCESS;
        }
        return match run_power_menu(config, socket, toggle_socket, false) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    let result = if opts.dry_run {
        let runner = DryRunActionRunner {
            audio_ctl_command: config.audio_ctl_command.clone(),
            brightness_ctl_command: config.brightness_ctl_command.clone(),
        };
        let mut dispatcher = PowerDispatcher::new(config, runner);
        run_with_dispatcher(&mut dispatcher, opts.mode, socket.as_deref())
    } else {
        let mut dispatcher = PowerDispatcher::new(config, SystemActionRunner);
        run_with_dispatcher(&mut dispatcher, opts.mode, socket.as_deref())
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parse_cli_modes_and_options() {
        let action = parse_args(to_strings(&[
            "--action",
            "logout",
            "--socket",
            "/tmp/tycho.sock",
            "--dry-run",
        ]))
        .expect("parse --action");
        assert_eq!(
            action,
            CliOptions {
                mode: CliMode::Action(PowerAction::Logout),
                socket: Some(PathBuf::from("/tmp/tycho.sock")),
                toggle_socket: None,
                config: None,
                dry_run: true,
            }
        );

        let key = parse_args(to_strings(&["--key", "volume-up"])).expect("parse --key");
        assert_eq!(key.mode, CliMode::Key(HardwareKey::VolumeUp));

        let list = parse_args(to_strings(&["--list-actions"])).expect("parse --list-actions");
        assert_eq!(list.mode, CliMode::ListActions);

        assert!(parse_args(to_strings(&[])).is_err());
        assert!(parse_args(to_strings(&["--action", "lock", "--key", "lid-close"])).is_err());
    }

    #[test]
    fn parse_menu_cli_flags_and_dry_run_summary() {
        let menu = parse_args(to_strings(&["--menu"])).expect("parse --menu");
        assert_eq!(
            menu,
            CliOptions {
                mode: CliMode::Menu,
                socket: None,
                toggle_socket: None,
                config: None,
                dry_run: false,
            }
        );

        let menu_dry = parse_args(to_strings(&[
            "--menu",
            "--toggle-socket",
            "/tmp/test.sock",
            "--dry-run",
        ]))
        .expect("parse --menu --toggle-socket --dry-run");
        assert_eq!(
            menu_dry,
            CliOptions {
                mode: CliMode::Menu,
                socket: None,
                toggle_socket: Some(PathBuf::from("/tmp/test.sock")),
                config: None,
                dry_run: true,
            }
        );

        assert!(parse_args(to_strings(&["--menu", "--action", "lock"])).is_err());
        assert!(parse_args(to_strings(&["--menu", "--key", "volume-up"])).is_err());

        let summary = format_menu_dry_run_summary(
            &PowerSessionConfig::default(),
            menu_dry
                .toggle_socket
                .as_deref()
                .expect("toggle socket parsed"),
            None,
        );
        assert!(summary.contains("layer: top"));
        assert!(summary.contains("anchors: top|right"));
        assert!(summary.contains("width: 230..360"));
        assert!(summary.contains("toggle_socket: /tmp/test.sock"));
        assert!(summary.contains("lock (Lock Screen)"));
        assert!(summary.contains("shutdown (Shut Down)"));
    }
}
