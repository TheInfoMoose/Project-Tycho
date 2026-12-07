use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

use tycho_session::ipc::{
    send_request, wait_for_compositor_ready, wait_for_compositor_ready_while, IpcClientError,
    IpcCommand, IpcPayload, IpcResponse, IPC_SOCKET_ENV,
};
use tycho_session::{
    execute_startup_profile, parse_startup_profile, propagate_session_env, start_session_target,
    stop_session_target, SessionEnv, StartupProfile, SystemProcessRunner, UnixIpcTransport,
};

const DEFAULT_TIMEOUT_MS: u64 = 10_000;
const READY_POLL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backend {
    Drm,
    Winit,
    Headless,
}

impl Backend {
    fn as_str(self) -> &'static str {
        match self {
            Self::Drm => "drm",
            Self::Winit => "winit",
            Self::Headless => "headless",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StartOptions {
    backend: Backend,
    socket: PathBuf,
    profile: Option<PathBuf>,
    compositor: String,
    xwayland: bool,
    no_systemd: bool,
    dry_run: bool,
    timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliCommand {
    Start(StartOptions),
    WaitReady {
        socket: PathBuf,
        timeout_ms: u64,
    },
    ApplyProfile {
        socket: PathBuf,
        profile: PathBuf,
        dry_run: bool,
    },
    Exit {
        socket: PathBuf,
    },
    Help,
}

fn default_socket_path() -> PathBuf {
    if let Some(sock) = env::var_os(IPC_SOCKET_ENV) {
        if !sock.is_empty() {
            return PathBuf::from(sock);
        }
    }
    if let Some(runtime_dir) = env::var_os("XDG_RUNTIME_DIR") {
        if !runtime_dir.is_empty() {
            return PathBuf::from(runtime_dir).join("tycho-compositor.sock");
        }
    }
    env::temp_dir().join(format!("tycho-compositor-{}.sock", std::process::id()))
}

fn default_startup_profile_path() -> Option<PathBuf> {
    if let Some(config_home) = env::var_os("XDG_CONFIG_HOME") {
        if !config_home.is_empty() {
            return Some(PathBuf::from(config_home).join("tycho/startup.toml"));
        }
    }
    env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(|home| PathBuf::from(home).join(".config/tycho/startup.toml"))
}

fn print_usage() {
    println!(
        "\
Usage: tycho-session <COMMAND> [OPTIONS]

Commands:
  start [--backend <drm|winit|headless>] [--socket <PATH>] [--profile <PATH>]
        [--compositor <BIN>] [--xwayland] [--no-systemd] [--dry-run] [--timeout-ms <u64>]
      Launch tycho-compositor, wait for WAYLAND_DISPLAY over TYCHO_COMPOSITOR_SOCK,
      propagate session env to systemd --user and D-Bus, start tycho-session.target,
      execute startup profile entries, and stop tycho-session.target on exit.

  wait-ready --socket <PATH> [--timeout-ms <u64>]
      Wait until compositor reports WAYLAND_DISPLAY and print it to stdout.

  apply-profile --socket <PATH> --profile <PATH> [--dry-run]
      Apply a TOML startup profile over an existing TYCHO_COMPOSITOR_SOCK.

  exit --socket <PATH>
      Send ExitSession to the running compositor.

Options:
  -h, --help    Show this help text."
    );
}

fn parse_u64_flag(flag: &str, value: Option<String>) -> Result<u64, String> {
    let raw = value.ok_or_else(|| format!("{flag} requires an integer value"))?;
    raw.parse::<u64>()
        .map_err(|_| format!("invalid {flag} value `{raw}`"))
}

fn parse_args_from<I, S>(iter: I) -> Result<CliCommand, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut args = iter.into_iter().map(|s| s.as_ref().to_string());
    let Some(subcmd) = args.next() else {
        return Ok(CliCommand::Help);
    };

    match subcmd.as_str() {
        "-h" | "--help" => Ok(CliCommand::Help),
        "start" => {
            let mut backend = Backend::Drm;
            let mut socket = default_socket_path();
            let mut profile = None;
            let mut compositor = "tycho-compositor".to_string();
            let mut xwayland = false;
            let mut no_systemd = false;
            let mut dry_run = false;
            let mut timeout_ms = DEFAULT_TIMEOUT_MS;

            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--backend" => {
                        let val = args
                            .next()
                            .ok_or_else(|| "--backend requires drm|winit|headless".to_string())?;
                        backend = match val.as_str() {
                            "drm" => Backend::Drm,
                            "winit" => Backend::Winit,
                            "headless" => Backend::Headless,
                            other => {
                                return Err(format!(
                                    "unknown --backend `{other}` (expected drm, winit, or headless)"
                                ));
                            }
                        };
                    }
                    "--socket" => {
                        let val = args
                            .next()
                            .ok_or_else(|| "--socket requires a path".to_string())?;
                        socket = PathBuf::from(val);
                    }
                    "--profile" => {
                        let val = args
                            .next()
                            .ok_or_else(|| "--profile requires a path".to_string())?;
                        profile = Some(PathBuf::from(val));
                    }
                    "--compositor" => {
                        let val = args
                            .next()
                            .ok_or_else(|| "--compositor requires a binary path".to_string())?;
                        if val.trim().is_empty() {
                            return Err("--compositor must not be empty".to_string());
                        }
                        compositor = val;
                    }
                    "--xwayland" => xwayland = true,
                    "--no-systemd" => no_systemd = true,
                    "--dry-run" => dry_run = true,
                    "--timeout-ms" => {
                        timeout_ms = parse_u64_flag("--timeout-ms", args.next())?;
                    }
                    other => return Err(format!("unrecognized argument `{other}` for `start`")),
                }
            }

            Ok(CliCommand::Start(StartOptions {
                backend,
                socket,
                profile,
                compositor,
                xwayland,
                no_systemd,
                dry_run,
                timeout_ms,
            }))
        }
        "wait-ready" => {
            let mut socket: Option<PathBuf> = None;
            let mut timeout_ms = DEFAULT_TIMEOUT_MS;

            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--socket" => {
                        let val = args
                            .next()
                            .ok_or_else(|| "--socket requires a path".to_string())?;
                        socket = Some(PathBuf::from(val));
                    }
                    "--timeout-ms" => {
                        timeout_ms = parse_u64_flag("--timeout-ms", args.next())?;
                    }
                    other => {
                        return Err(format!("unrecognized argument `{other}` for `wait-ready`"));
                    }
                }
            }

            let socket = socket.ok_or_else(|| "wait-ready requires --socket <PATH>".to_string())?;
            Ok(CliCommand::WaitReady { socket, timeout_ms })
        }
        "apply-profile" => {
            let mut socket: Option<PathBuf> = None;
            let mut profile: Option<PathBuf> = None;
            let mut dry_run = false;

            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--socket" => {
                        let val = args
                            .next()
                            .ok_or_else(|| "--socket requires a path".to_string())?;
                        socket = Some(PathBuf::from(val));
                    }
                    "--profile" => {
                        let val = args
                            .next()
                            .ok_or_else(|| "--profile requires a path".to_string())?;
                        profile = Some(PathBuf::from(val));
                    }
                    "--dry-run" => dry_run = true,
                    other => {
                        return Err(format!(
                            "unrecognized argument `{other}` for `apply-profile`"
                        ));
                    }
                }
            }

            let socket =
                socket.ok_or_else(|| "apply-profile requires --socket <PATH>".to_string())?;
            let profile =
                profile.ok_or_else(|| "apply-profile requires --profile <PATH>".to_string())?;
            Ok(CliCommand::ApplyProfile {
                socket,
                profile,
                dry_run,
            })
        }
        "exit" => {
            let mut socket: Option<PathBuf> = None;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--socket" => {
                        let val = args
                            .next()
                            .ok_or_else(|| "--socket requires a path".to_string())?;
                        socket = Some(PathBuf::from(val));
                    }
                    other => return Err(format!("unrecognized argument `{other}` for `exit`")),
                }
            }
            let socket = socket.ok_or_else(|| "exit requires --socket <PATH>".to_string())?;
            Ok(CliCommand::Exit { socket })
        }
        other => Err(format!("unknown subcommand `{other}`")),
    }
}

fn load_profile(path: &Path) -> Result<StartupProfile, String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("failed to read profile `{}`: {err}", path.display()))?;
    parse_startup_profile(&raw)
        .map_err(|err| format!("failed to parse profile `{}`: {err}", path.display()))
}

fn resolve_profile_for_start(
    explicit: Option<&Path>,
) -> Result<Option<(PathBuf, StartupProfile)>, String> {
    if let Some(path) = explicit {
        return Ok(Some((path.to_path_buf(), load_profile(path)?)));
    }
    if let Some(default_path) = default_startup_profile_path() {
        if default_path.is_file() {
            return Ok(Some((default_path.clone(), load_profile(&default_path)?)));
        }
    }
    Ok(None)
}

fn run_start(opts: &StartOptions) -> Result<(), String> {
    let resolved_profile = resolve_profile_for_start(opts.profile.as_deref())?;
    let socket_str = opts.socket.to_string_lossy().into_owned();

    let mut comp_args = vec![
        "--backend".to_string(),
        opts.backend.as_str().to_string(),
        "--socket".to_string(),
        socket_str.clone(),
    ];
    if opts.xwayland {
        comp_args.push("--xwayland".to_string());
    }

    if opts.dry_run {
        println!(
            "[dry-run] compositor: {} {}",
            opts.compositor,
            comp_args.join(" ")
        );
        println!(
            "[dry-run] wait-ready: socket={socket_str} timeout_ms={}",
            opts.timeout_ms
        );
        if opts.no_systemd {
            println!("[dry-run] systemd: disabled (--no-systemd)");
        } else {
            println!("[dry-run] systemd: import-environment + dbus-update-activation-environment + start tycho-session.target");
        }
        if let Some((path, profile)) = resolved_profile {
            println!(
                "[dry-run] profile: {} ({} entries)",
                path.display(),
                profile.entries.len()
            );
            for (idx, entry) in profile.entries.iter().enumerate() {
                println!(
                    "[dry-run]   entry[{idx}]: cmd={} args={:?} workspace={:?} zone_preset={:?}",
                    entry.cmd, entry.args, entry.workspace, entry.zone_preset
                );
            }
        }
        return Ok(());
    }

    let mut child = Command::new(&opts.compositor)
        .args(&comp_args)
        .spawn()
        .map_err(|err| format!("failed to launch compositor `{}`: {err}", opts.compositor))?;

    let wayland_display = match wait_for_compositor_ready_while(
        &opts.socket,
        Duration::from_millis(opts.timeout_ms),
        READY_POLL_INTERVAL,
        || match child.try_wait() {
            Ok(None) => Ok(()),
            Ok(Some(status)) => Err(format!("exited with status {status}")),
            Err(err) => Err(format!("failed to inspect compositor status: {err}")),
        },
    ) {
        Ok(display) => display,
        Err(IpcClientError::CompositorExited(reason)) => {
            return Err(format!(
                "compositor `{}` exited before becoming ready on `{}`: {reason}",
                opts.compositor,
                opts.socket.display()
            ));
        }
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "compositor did not become ready on `{}`: {err}",
                opts.socket.display()
            ));
        }
    };

    let session_env = SessionEnv::from_process_env(wayland_display, socket_str);
    let mut runner = SystemProcessRunner;
    let mut started_target = false;

    if !opts.no_systemd {
        if let Err(err) = propagate_session_env(&mut runner, &session_env) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("failed to propagate session environment: {err}"));
        }
        if let Err(err) = start_session_target(&mut runner, &session_env) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("failed to start tycho-session.target: {err}"));
        }
        started_target = true;
    }

    if let Some((_, profile)) = resolved_profile {
        let mut transport = UnixIpcTransport::new(&opts.socket);
        if let Err(err) =
            execute_startup_profile(&mut runner, &mut transport, &session_env, &profile)
        {
            eprintln!("tycho-session: warning: startup profile execution failed: {err}");
        }
    }

    let status = child
        .wait()
        .map_err(|err| format!("failed waiting for compositor process: {err}"))?;

    if started_target {
        if let Err(err) = stop_session_target(&mut runner, &session_env) {
            eprintln!("tycho-session: warning: failed to stop tycho-session.target: {err}");
        }
    }

    if status.success() {
        Ok(())
    } else {
        Err(format!("compositor exited with status {status}"))
    }
}

fn run_apply_profile(socket: &Path, profile_path: &Path, dry_run: bool) -> Result<(), String> {
    let profile = load_profile(profile_path)?;
    if dry_run {
        println!(
            "[dry-run] apply-profile: socket={} profile={} ({} entries)",
            socket.display(),
            profile_path.display(),
            profile.entries.len()
        );
        for (idx, entry) in profile.entries.iter().enumerate() {
            println!(
                "[dry-run]   entry[{idx}]: cmd={} args={:?} workspace={:?} zone_preset={:?}",
                entry.cmd, entry.args, entry.workspace, entry.zone_preset
            );
        }
        return Ok(());
    }

    let wayland_display = match send_request(socket, IpcCommand::GetState) {
        Ok(IpcResponse::Ok {
            payload: IpcPayload::State(snapshot),
            ..
        }) => snapshot
            .wayland_display
            .filter(|d| !d.trim().is_empty())
            .or_else(|| {
                env::var("WAYLAND_DISPLAY")
                    .ok()
                    .filter(|d| !d.trim().is_empty())
            })
            .ok_or_else(|| {
                format!(
                    "compositor state on `{}` reported no WAYLAND_DISPLAY and WAYLAND_DISPLAY is not set",
                    socket.display()
                )
            })?,
        Ok(IpcResponse::Ok { payload, .. }) => {
            return Err(format!(
                "unexpected response payload to GetState on `{}`: {payload:?}",
                socket.display()
            ));
        }
        Ok(IpcResponse::Error { code, message, .. }) => {
            return Err(format!("compositor rejected GetState ({code}): {message}"));
        }
        Err(err) => {
            return Err(format!(
                "failed to query compositor state on `{}`: {err}",
                socket.display()
            ));
        }
    };

    let session_env =
        SessionEnv::from_process_env(wayland_display, socket.to_string_lossy().into_owned());
    let mut runner = SystemProcessRunner;
    let mut transport = UnixIpcTransport::new(socket);
    execute_startup_profile(&mut runner, &mut transport, &session_env, &profile)
        .map_err(|err| format!("failed to execute startup profile: {err}"))
}

fn run_exit(socket: &Path) -> Result<(), String> {
    match send_request(socket, IpcCommand::ExitSession) {
        Ok(IpcResponse::Ok { .. }) => Ok(()),
        Ok(IpcResponse::Error { code, message, .. }) => Err(format!(
            "compositor rejected ExitSession ({code}): {message}"
        )),
        Err(err) => Err(format!(
            "failed to send ExitSession to `{}`: {err}",
            socket.display()
        )),
    }
}

fn main() -> ExitCode {
    let command = match parse_args_from(env::args().skip(1)) {
        Ok(cmd) => cmd,
        Err(err) => {
            eprintln!("tycho-session: {err}");
            return ExitCode::FAILURE;
        }
    };

    let result = match command {
        CliCommand::Help => {
            print_usage();
            Ok(())
        }
        CliCommand::Start(opts) => run_start(&opts),
        CliCommand::WaitReady { socket, timeout_ms } => wait_for_compositor_ready(
            &socket,
            Duration::from_millis(timeout_ms),
            READY_POLL_INTERVAL,
        )
        .map(|display| {
            println!("{display}");
        })
        .map_err(|err| err.to_string()),
        CliCommand::ApplyProfile {
            socket,
            profile,
            dry_run,
        } => run_apply_profile(&socket, &profile, dry_run),
        CliCommand::Exit { socket } => run_exit(&socket),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tycho-session: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    #[test]
    fn run_start_fails_fast_when_compositor_exits_immediately() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "tycho-session-start-failfast-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&temp_dir).expect("failed to create temp dir");
        let socket = temp_dir.join("compositor.sock");

        let opts = StartOptions {
            backend: Backend::Headless,
            socket,
            profile: None,
            compositor: "false".to_string(),
            xwayland: false,
            no_systemd: true,
            dry_run: false,
            timeout_ms: 10_000,
        };

        let started = Instant::now();
        let err = run_start(&opts).expect_err("expected run_start to fail when compositor exits");
        let elapsed = started.elapsed();

        assert!(
            elapsed < Duration::from_secs(1),
            "expected fast failure (<1s), took {elapsed:?}"
        );
        assert!(
            err.contains("exited with status"),
            "expected exit status in error message, got: {err}"
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
