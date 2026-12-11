use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;

use tycho_power_session::ui::{
    default_toggle_socket_path, format_menu_dry_run_summary, run_power_menu,
};
use tycho_power_session::{
    default_osd_socket_path, load_effective_power_config, send_osd_envelope, ActionRunner,
    HardwareKey, OsdEnvelope, OsdEvent, PowerAction, PowerDispatcher, PowerError, PowerProfile,
    PowerProfileStatus, PowerSessionConfig, SystemActionRunner, IPC_SOCKET_ENV,
    POWER_PROFILE_CONTRACT_VERSION,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProfileCommand {
    Get,
    Set(PowerProfile),
    Cycle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliMode {
    Action(PowerAction),
    Key(HardwareKey),
    Profile(ProfileCommand),
    Menu,
    ListActions,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    mode: CliMode,
    socket: Option<PathBuf>,
    toggle_socket: Option<PathBuf>,
    osd_socket: Option<PathBuf>,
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
                           media-play-pause | media-next | media-prev |
                           lid-close | power-profile-cycle
  --profile <SUBCOMMAND>   Query or switch system power profile (JSON status):
                           get | set <performance|balanced|power-saver> | cycle
  --menu                   Open the GTK 4 layer-shell power popup menu.
  --list-actions           Print JSON array of canonical power action descriptors.
  -h, --help               Show this help text.

Options:
  --socket <PATH>          Compositor IPC socket path (defaults to ${IPC_SOCKET_ENV}).
  --toggle-socket <PATH>   Single-instance toggle Unix socket path for --menu.
  --osd-socket <PATH>      OSD Unix socket path for live --key/--profile notifications.
  --config <PATH>          TOML configuration file path (auto-loads user/system config if unset).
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
    let mut osd_socket: Option<PathBuf> = None;
    let mut config: Option<PathBuf> = None;
    let mut dry_run = false;

    let mut set_mode = |next: CliMode| -> Result<(), String> {
        if mode.is_some() {
            return Err(
                "specify only one of --action, --key, --profile, --menu, or --list-actions"
                    .to_owned(),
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
                    osd_socket,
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
            "--profile" => {
                let sub = iter.next().ok_or_else(|| {
                    "--profile requires a subcommand (get, set <PROFILE>, or cycle)".to_owned()
                })?;
                let cmd = match sub.as_str() {
                    "get" => ProfileCommand::Get,
                    "set" => {
                        let raw = iter
                            .next()
                            .ok_or_else(|| "--profile set requires a profile name".to_owned())?;
                        ProfileCommand::Set(PowerProfile::from_str(&raw)?)
                    }
                    "cycle" => ProfileCommand::Cycle,
                    other => {
                        return Err(format!(
                            "unknown --profile subcommand `{other}` (expected get, set, or cycle)"
                        ));
                    }
                };
                set_mode(CliMode::Profile(cmd))?;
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
            "--osd-socket" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--osd-socket requires a path".to_owned())?;
                osd_socket = Some(PathBuf::from(raw));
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
            "missing mode (--action, --key, --profile, --menu, or --list-actions; see --help)"
                .to_owned(),
        );
    };

    Ok(CliOptions {
        mode,
        socket,
        toggle_socket,
        osd_socket,
        config,
        dry_run,
    })
}

struct DryRunActionRunner {
    audio_ctl_command: String,
    brightness_ctl_command: String,
    power_profiles_ctl_command: String,
    platform_profile_choices_sysfs_path: PathBuf,
}

impl DryRunActionRunner {
    fn from_config(config: &PowerSessionConfig) -> Self {
        Self {
            audio_ctl_command: config.audio_ctl_command.clone(),
            brightness_ctl_command: config.brightness_ctl_command.clone(),
            power_profiles_ctl_command: config.power_profiles_ctl_command.clone(),
            platform_profile_choices_sysfs_path: config.platform_profile_choices_sysfs_path.clone(),
        }
    }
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
        if program == self.power_profiles_ctl_command {
            if args == ["get"] {
                return Ok("balanced\n".to_owned());
            }
            if args == ["list"] {
                return Ok("  performance:\n* balanced:\n  power-saver:\n".to_owned());
            }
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

    fn read_file(&mut self, path: &Path) -> Result<String, PowerError> {
        eprintln!("[dry-run] read: {}", path.display());
        if path == self.platform_profile_choices_sysfs_path
            || path.ends_with("platform_profile_choices")
        {
            Ok("performance balanced low-power\n".to_owned())
        } else {
            Ok("balanced\n".to_owned())
        }
    }

    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), PowerError> {
        eprintln!("[dry-run] write: {} <- {}", path.display(), content.trim());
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

fn resolve_osd_socket(cli_osd_socket: Option<PathBuf>, config: &PowerSessionConfig) -> PathBuf {
    cli_osd_socket
        .or_else(|| config.osd_socket_path.clone())
        .unwrap_or_else(default_osd_socket_path)
}

fn deliver_osd_event_best_effort(envelope: &OsdEnvelope, osd_socket: &Path, dry_run: bool) {
    if dry_run {
        eprintln!("[dry-run] osd -> {}", osd_socket.display());
        return;
    }

    if let Err(err) = send_osd_envelope(osd_socket, envelope) {
        eprintln!(
            "warning: failed to deliver OSD event to {}: {err}",
            osd_socket.display()
        );
    }
}

fn run_with_dispatcher<R: ActionRunner>(
    dispatcher: &mut PowerDispatcher<R>,
    mode: CliMode,
    socket: Option<&Path>,
    osd_socket: &Path,
    dry_run: bool,
) -> Result<(), PowerError> {
    match mode {
        CliMode::Action(action) => dispatcher.execute_action(action, socket),
        CliMode::Key(key) => {
            if let Some(event) = dispatcher.handle_key(key, socket)? {
                let envelope = event.into_envelope();
                deliver_osd_event_best_effort(&envelope, osd_socket, dry_run);
                let json = serde_json::to_string(&envelope)?;
                println!("{json}");
            }
            Ok(())
        }
        CliMode::Profile(cmd) => {
            let status = match cmd {
                ProfileCommand::Get => dispatcher.get_power_profile()?,
                ProfileCommand::Set(profile) => dispatcher.set_power_profile(profile)?,
                ProfileCommand::Cycle => dispatcher.cycle_power_profile()?,
            };
            if matches!(cmd, ProfileCommand::Set(_) | ProfileCommand::Cycle) {
                let envelope = OsdEvent::PowerProfile {
                    profile: status.profile,
                }
                .into_envelope();
                deliver_osd_event_best_effort(&envelope, osd_socket, dry_run);
            }
            let json = serde_json::to_string(&status)?;
            println!("{json}");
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
        CliMode::Action(_) | CliMode::Key(_) | CliMode::Profile(_) | CliMode::Menu => {}
    }

    let config = match load_effective_power_config(opts.config.as_deref()) {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let socket = resolve_socket(opts.socket);
    let osd_socket = resolve_osd_socket(opts.osd_socket, &config);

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

    if let CliMode::Profile(cmd) = opts.mode {
        if opts.dry_run {
            let status = match cmd {
                ProfileCommand::Get => {
                    eprintln!("[dry-run] profile get");
                    PowerProfileStatus {
                        version: POWER_PROFILE_CONTRACT_VERSION,
                        profile: PowerProfile::Balanced,
                        backend: "dry-run".to_owned(),
                        available: PowerProfile::ALL.to_vec(),
                    }
                }
                ProfileCommand::Set(profile) => {
                    eprintln!("[dry-run] profile set {}", profile.as_id());
                    PowerProfileStatus {
                        version: POWER_PROFILE_CONTRACT_VERSION,
                        profile,
                        backend: "dry-run".to_owned(),
                        available: PowerProfile::ALL.to_vec(),
                    }
                }
                ProfileCommand::Cycle => {
                    let next = PowerProfile::Balanced.next();
                    eprintln!("[dry-run] profile cycle -> {}", next.as_id());
                    PowerProfileStatus {
                        version: POWER_PROFILE_CONTRACT_VERSION,
                        profile: next,
                        backend: "dry-run".to_owned(),
                        available: PowerProfile::ALL.to_vec(),
                    }
                }
            };
            if matches!(cmd, ProfileCommand::Set(_) | ProfileCommand::Cycle) {
                let envelope = OsdEvent::PowerProfile {
                    profile: status.profile,
                }
                .into_envelope();
                deliver_osd_event_best_effort(&envelope, &osd_socket, true);
            }
            return match serde_json::to_string(&status) {
                Ok(json) => {
                    println!("{json}");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: failed to serialize power profile status: {err}");
                    ExitCode::FAILURE
                }
            };
        }
    }

    let result = if opts.dry_run {
        let runner = DryRunActionRunner::from_config(&config);
        let mut dispatcher = PowerDispatcher::new(config, runner);
        run_with_dispatcher(
            &mut dispatcher,
            opts.mode,
            socket.as_deref(),
            &osd_socket,
            true,
        )
    } else {
        let mut dispatcher = PowerDispatcher::new(config, SystemActionRunner);
        run_with_dispatcher(
            &mut dispatcher,
            opts.mode,
            socket.as_deref(),
            &osd_socket,
            false,
        )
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
                osd_socket: None,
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
                osd_socket: None,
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
                osd_socket: None,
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

    #[test]
    fn parse_profile_cli_flags() {
        let get = parse_args(to_strings(&["--profile", "get"])).expect("parse --profile get");
        assert_eq!(get.mode, CliMode::Profile(ProfileCommand::Get));
        assert!(!get.dry_run);

        let set_perf = parse_args(to_strings(&["--profile", "set", "performance"]))
            .expect("parse --profile set performance");
        assert_eq!(
            set_perf.mode,
            CliMode::Profile(ProfileCommand::Set(PowerProfile::Performance))
        );

        let set_saver = parse_args(to_strings(&["--profile", "set", "power-saver"]))
            .expect("parse --profile set power-saver");
        assert_eq!(
            set_saver.mode,
            CliMode::Profile(ProfileCommand::Set(PowerProfile::PowerSaver))
        );

        let cycle_dry = parse_args(to_strings(&["--profile", "cycle", "--dry-run"]))
            .expect("parse --profile cycle --dry-run");
        assert_eq!(cycle_dry.mode, CliMode::Profile(ProfileCommand::Cycle));
        assert!(cycle_dry.dry_run);

        let key_cycle = parse_args(to_strings(&["--key", "power-profile-cycle"]))
            .expect("parse --key power-profile-cycle");
        assert_eq!(key_cycle.mode, CliMode::Key(HardwareKey::PowerProfileCycle));

        assert!(parse_args(to_strings(&["--profile"])).is_err());
        assert!(parse_args(to_strings(&["--profile", "set"])).is_err());
        assert!(parse_args(to_strings(&["--profile", "set", "turbo"])).is_err());
        assert!(parse_args(to_strings(&["--profile", "unknown"])).is_err());
        assert!(parse_args(to_strings(&["--profile", "get", "--action", "lock"])).is_err());
        assert!(parse_args(to_strings(&["--profile", "get", "--menu"])).is_err());
        assert!(parse_args(to_strings(&["--profile", "get", "--key", "volume-up"])).is_err());
    }

    #[test]
    fn dry_run_power_profile_cycle_key_does_not_mutate_sysfs_file() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        use tycho_power_session::PowerProfileBackendKind;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "tycho-power-dry-run-sysfs-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let profile_path = dir.join("platform_profile");
        let choices_path = dir.join("platform_profile_choices");
        fs::write(&profile_path, "balanced\n").expect("write temp profile");
        fs::write(&choices_path, "low-power balanced performance\n").expect("write temp choices");

        let config = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::Sysfs,
            platform_profile_sysfs_path: profile_path.clone(),
            platform_profile_choices_sysfs_path: choices_path.clone(),
            ..PowerSessionConfig::default()
        };
        let runner = DryRunActionRunner::from_config(&config);
        let mut dispatcher = PowerDispatcher::new(config, runner);

        let osd_sock = dir.join("dry-run-osd.sock");
        run_with_dispatcher(
            &mut dispatcher,
            CliMode::Key(HardwareKey::PowerProfileCycle),
            None,
            &osd_sock,
            true,
        )
        .expect("dry-run power-profile-cycle succeeds");

        assert_eq!(
            fs::read_to_string(&profile_path).expect("read temp profile after dry-run"),
            "balanced\n"
        );

        let missing_config = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::Sysfs,
            platform_profile_sysfs_path: dir.join("missing_platform_profile"),
            platform_profile_choices_sysfs_path: dir.join("missing_platform_profile_choices"),
            ..PowerSessionConfig::default()
        };
        let missing_runner = DryRunActionRunner::from_config(&missing_config);
        let mut missing_dispatcher = PowerDispatcher::new(missing_config, missing_runner);
        run_with_dispatcher(
            &mut missing_dispatcher,
            CliMode::Key(HardwareKey::PowerProfileCycle),
            None,
            &osd_sock,
            true,
        )
        .expect("dry-run power-profile-cycle succeeds with nonexistent sysfs paths");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cli_key_and_profile_deliver_osd_envelope_to_socket_and_degrade_when_missing() {
        use std::fs;
        use std::io::{BufRead, BufReader, ErrorKind};
        use std::os::unix::net::UnixListener;
        use std::thread;
        use std::time::{SystemTime, UNIX_EPOCH};
        use tycho_power_session::{PowerProfileBackendKind, OSD_EVENT_VERSION};

        let parsed = parse_args(to_strings(&[
            "--key",
            "volume-up",
            "--osd-socket",
            "/tmp/custom-tycho-osd.sock",
        ]))
        .expect("parse --osd-socket");
        assert_eq!(
            parsed.osd_socket,
            Some(PathBuf::from("/tmp/custom-tycho-osd.sock"))
        );
        assert!(parse_args(to_strings(&["--key", "volume-up", "--osd-socket"])).is_err());

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "tycho-power-osd-delivery-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let osd_sock = dir.join("tycho-osd.sock");
        let listener = UnixListener::bind(&osd_sock).expect("bind temp osd listener");

        let reader = thread::spawn(move || {
            let mut envelopes = Vec::new();
            for _ in 0..2 {
                let (stream, _) = listener.accept().expect("accept osd connection");
                let mut line = String::new();
                let mut buf = BufReader::new(stream);
                buf.read_line(&mut line).expect("read osd json line");
                assert!(line.ends_with('\n'), "OSD frame must be newline-delimited");
                let env: OsdEnvelope =
                    serde_json::from_str(line.trim()).expect("parse OsdEnvelope JSON");
                envelopes.push(env);
            }
            listener
                .set_nonblocking(true)
                .expect("set listener nonblocking");
            (listener, envelopes)
        });

        let config = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::PowerProfilesCtl,
            ..PowerSessionConfig::default()
        };
        let runner = DryRunActionRunner::from_config(&config);
        let mut dispatcher = PowerDispatcher::new(config.clone(), runner);

        run_with_dispatcher(
            &mut dispatcher,
            CliMode::Key(HardwareKey::VolumeUp),
            None,
            &osd_sock,
            false,
        )
        .expect("volume-up succeeds and delivers OSD");

        run_with_dispatcher(
            &mut dispatcher,
            CliMode::Profile(ProfileCommand::Cycle),
            None,
            &osd_sock,
            false,
        )
        .expect("profile cycle succeeds and delivers OSD");

        let (listener, envelopes) = reader.join().expect("join osd reader thread");
        assert_eq!(envelopes.len(), 2);
        assert_eq!(envelopes[0].version, OSD_EVENT_VERSION);
        assert_eq!(
            envelopes[0].event,
            OsdEvent::Volume {
                volume_pct: 50,
                muted: false,
            }
        );
        assert_eq!(envelopes[1].version, OSD_EVENT_VERSION);
        assert_eq!(
            envelopes[1].event,
            OsdEvent::PowerProfile {
                profile: PowerProfile::PowerSaver,
            }
        );

        run_with_dispatcher(
            &mut dispatcher,
            CliMode::Key(HardwareKey::VolumeUp),
            None,
            &osd_sock,
            true,
        )
        .expect("dry-run volume-up succeeds without connecting");
        run_with_dispatcher(
            &mut dispatcher,
            CliMode::Profile(ProfileCommand::Cycle),
            None,
            &osd_sock,
            true,
        )
        .expect("dry-run profile cycle succeeds without connecting");

        match listener.accept() {
            Err(err) if err.kind() == ErrorKind::WouldBlock => {}
            other => panic!("expected no connection during dry_run, got {other:?}"),
        }

        let missing_sock = dir.join("missing-tycho-osd.sock");
        run_with_dispatcher(
            &mut dispatcher,
            CliMode::Key(HardwareKey::VolumeUp),
            None,
            &missing_sock,
            false,
        )
        .expect("missing OSD socket degrades without error for --key");
        run_with_dispatcher(
            &mut dispatcher,
            CliMode::Profile(ProfileCommand::Cycle),
            None,
            &missing_sock,
            false,
        )
        .expect("missing OSD socket degrades without error for --profile cycle");

        drop(listener);
        let _ = fs::remove_dir_all(&dir);
    }
}
