pub mod ipc;

use std::collections::BTreeMap;
use std::env;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ipc::{
    send_request, IpcClientError, IpcCommand, IpcResponse, ZonePreset, IPC_SOCKET_ENV,
};

/// Systemd user target activated once the compositor and session environment are ready.
pub const SESSION_TARGET: &str = "tycho-session.target";

/// Errors produced by session orchestration and startup profile execution.
#[derive(Debug, Error)]
pub enum SessionError {
    #[error("failed to parse startup profile TOML: {0}")]
    TomlParse(#[from] toml::de::Error),
    #[error("invalid startup profile: {0}")]
    InvalidProfile(String),
    #[error("compositor IPC error: {0}")]
    Ipc(#[from] IpcClientError),
    #[error("compositor rejected IPC command ({code}): {message}")]
    CompositorError { code: String, message: String },
    #[error("command `{program}` failed (exit={status:?}): {message}")]
    ProcessFailed {
        program: String,
        status: Option<i32>,
        message: String,
    },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Single declarative application entry in a `tycho-session` startup profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupEntry {
    pub cmd: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub workspace: Option<u32>,
    pub zone_preset: Option<ZonePreset>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// Declarative TOML startup profile executed after compositor readiness.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupProfile {
    #[serde(default)]
    pub entries: Vec<StartupEntry>,
}

/// Parses and validates a TOML startup profile.
///
/// Rejects entries with an empty/whitespace-only `cmd` or a `0` workspace index
/// (workspaces are 1-based).
pub fn parse_startup_profile(input: &str) -> Result<StartupProfile, SessionError> {
    let profile: StartupProfile = toml::from_str(input)?;
    for (idx, entry) in profile.entries.iter().enumerate() {
        if entry.cmd.trim().is_empty() {
            return Err(SessionError::InvalidProfile(format!(
                "entries[{idx}].cmd must not be empty"
            )));
        }
        if entry.workspace == Some(0) {
            return Err(SessionError::InvalidProfile(format!(
                "entries[{idx}].workspace must be >= 1 (got 0)"
            )));
        }
    }
    Ok(profile)
}

/// Canonical Wayland session environment propagated to `systemd --user`, D-Bus, and child apps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEnv {
    vars: BTreeMap<String, String>,
}

impl SessionEnv {
    /// Builds a canonical session environment with an optional inherited `SSH_AUTH_SOCK`.
    pub fn new(
        wayland_display: impl Into<String>,
        compositor_sock: impl Into<String>,
        ssh_auth_sock: Option<String>,
    ) -> Self {
        let mut vars = BTreeMap::new();
        vars.insert("WAYLAND_DISPLAY".to_string(), wayland_display.into());
        vars.insert(IPC_SOCKET_ENV.to_string(), compositor_sock.into());
        vars.insert("XDG_CURRENT_DESKTOP".to_string(), "Tycho".to_string());
        vars.insert("XDG_SESSION_TYPE".to_string(), "wayland".to_string());
        vars.insert("XDG_SESSION_DESKTOP".to_string(), "tycho".to_string());

        if let Some(sock) = ssh_auth_sock {
            if !sock.trim().is_empty() {
                vars.insert("SSH_AUTH_SOCK".to_string(), sock);
            }
        }

        Self { vars }
    }

    /// Builds a canonical session environment inheriting `SSH_AUTH_SOCK` from the current process
    /// if set and non-empty.
    pub fn from_process_env(
        wayland_display: impl Into<String>,
        compositor_sock: impl Into<String>,
    ) -> Self {
        let ssh_auth_sock = env::var("SSH_AUTH_SOCK").ok();
        Self::new(wayland_display, compositor_sock, ssh_auth_sock)
    }

    /// Returns the deterministic sorted map of session environment variables.
    pub fn vars(&self) -> &BTreeMap<String, String> {
        &self.vars
    }

    /// Returns a merged environment map containing the canonical session variables plus
    /// entry-specific overrides.
    pub fn merged_with(&self, overrides: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut merged = self.vars.clone();
        for (key, value) in overrides {
            merged.insert(key.clone(), value.clone());
        }
        merged
    }
}

/// Injectable process execution abstraction for deterministic testing and dry runs.
pub trait ProcessRunner {
    fn run_status(
        &mut self,
        program: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
    ) -> Result<(), SessionError>;

    fn spawn_detached(
        &mut self,
        program: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
    ) -> Result<(), SessionError>;
}

/// Production [`ProcessRunner`] backed by [`std::process::Command`].
#[derive(Debug, Default)]
pub struct SystemProcessRunner;

impl ProcessRunner for SystemProcessRunner {
    fn run_status(
        &mut self,
        program: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
    ) -> Result<(), SessionError> {
        let status = Command::new(program)
            .args(args)
            .envs(env)
            .status()
            .map_err(|err| SessionError::ProcessFailed {
                program: program.to_string(),
                status: None,
                message: err.to_string(),
            })?;

        if status.success() {
            Ok(())
        } else {
            Err(SessionError::ProcessFailed {
                program: program.to_string(),
                status: status.code(),
                message: format!("exited with status {status}"),
            })
        }
    }

    fn spawn_detached(
        &mut self,
        program: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
    ) -> Result<(), SessionError> {
        Command::new(program)
            .args(args)
            .envs(env)
            .stdin(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|err| SessionError::ProcessFailed {
                program: program.to_string(),
                status: None,
                message: err.to_string(),
            })
    }
}

/// Injectable compositor IPC transport abstraction.
pub trait IpcTransport {
    fn send(&mut self, command: IpcCommand) -> Result<IpcResponse, SessionError>;
}

/// Production [`IpcTransport`] communicating over `TYCHO_COMPOSITOR_SOCK`.
#[derive(Debug, Clone)]
pub struct UnixIpcTransport {
    socket_path: PathBuf,
}

impl UnixIpcTransport {
    pub fn new(socket_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
        }
    }
}

impl IpcTransport for UnixIpcTransport {
    fn send(&mut self, command: IpcCommand) -> Result<IpcResponse, SessionError> {
        send_request(&self.socket_path, command).map_err(SessionError::from)
    }
}

/// Propagates the canonical session environment to `systemd --user` and D-Bus activation
/// in deterministic sorted-key order.
pub fn propagate_session_env<R: ProcessRunner>(
    runner: &mut R,
    env: &SessionEnv,
) -> Result<(), SessionError> {
    let mut systemctl_args = vec!["--user".to_string(), "import-environment".to_string()];
    for key in env.vars().keys() {
        systemctl_args.push(key.clone());
    }
    runner.run_status("systemctl", &systemctl_args, env.vars())?;

    let mut dbus_args = vec!["--systemd".to_string()];
    for (key, value) in env.vars() {
        dbus_args.push(format!("{key}={value}"));
    }
    runner.run_status("dbus-update-activation-environment", &dbus_args, env.vars())
}

/// Activates `tycho-session.target` via `systemd --user`.
pub fn start_session_target<R: ProcessRunner>(
    runner: &mut R,
    env: &SessionEnv,
) -> Result<(), SessionError> {
    let args = vec![
        "--user".to_string(),
        "start".to_string(),
        SESSION_TARGET.to_string(),
    ];
    runner.run_status("systemctl", &args, env.vars())
}

/// Stops `tycho-session.target` via `systemd --user`.
pub fn stop_session_target<R: ProcessRunner>(
    runner: &mut R,
    env: &SessionEnv,
) -> Result<(), SessionError> {
    let args = vec![
        "--user".to_string(),
        "stop".to_string(),
        SESSION_TARGET.to_string(),
    ];
    runner.run_status("systemctl", &args, env.vars())
}

fn ensure_ipc_ok(response: IpcResponse) -> Result<(), SessionError> {
    match response {
        IpcResponse::Ok { .. } => Ok(()),
        IpcResponse::Error { code, message, .. } => {
            Err(SessionError::CompositorError { code, message })
        }
    }
}

/// Executes startup profile entries in declaration order, dispatching workspace switches
/// and zone presets over compositor IPC before spawning each command detached.
pub fn execute_startup_profile<R: ProcessRunner, T: IpcTransport>(
    runner: &mut R,
    ipc: &mut T,
    env: &SessionEnv,
    profile: &StartupProfile,
) -> Result<(), SessionError> {
    for entry in &profile.entries {
        if let Some(index) = entry.workspace {
            let resp = ipc.send(IpcCommand::SwitchWorkspace { index })?;
            ensure_ipc_ok(resp)?;
        }
        if let Some(preset) = entry.zone_preset {
            let resp = ipc.send(IpcCommand::ApplyZonePreset { preset })?;
            ensure_ipc_ok(resp)?;
        }
        let merged_env = env.merged_with(&entry.env);
        runner.spawn_detached(&entry.cmd, &entry.args, &merged_env)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{IpcPayload, IPC_PROTOCOL_VERSION};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum RecordedEvent {
        RunStatus {
            program: String,
            args: Vec<String>,
            env: BTreeMap<String, String>,
        },
        SpawnDetached {
            program: String,
            args: Vec<String>,
            env: BTreeMap<String, String>,
        },
        Ipc(IpcCommand),
    }

    struct MockRunner {
        log: Rc<RefCell<Vec<RecordedEvent>>>,
    }

    impl ProcessRunner for MockRunner {
        fn run_status(
            &mut self,
            program: &str,
            args: &[String],
            env: &BTreeMap<String, String>,
        ) -> Result<(), SessionError> {
            self.log.borrow_mut().push(RecordedEvent::RunStatus {
                program: program.to_string(),
                args: args.to_vec(),
                env: env.clone(),
            });
            Ok(())
        }

        fn spawn_detached(
            &mut self,
            program: &str,
            args: &[String],
            env: &BTreeMap<String, String>,
        ) -> Result<(), SessionError> {
            self.log.borrow_mut().push(RecordedEvent::SpawnDetached {
                program: program.to_string(),
                args: args.to_vec(),
                env: env.clone(),
            });
            Ok(())
        }
    }

    struct MockIpc {
        log: Rc<RefCell<Vec<RecordedEvent>>>,
        fail_next: bool,
    }

    impl IpcTransport for MockIpc {
        fn send(&mut self, command: IpcCommand) -> Result<IpcResponse, SessionError> {
            self.log.borrow_mut().push(RecordedEvent::Ipc(command));
            if self.fail_next {
                self.fail_next = false;
                return Ok(IpcResponse::Error {
                    version: IPC_PROTOCOL_VERSION,
                    code: "layout_error".to_string(),
                    message: "preset rejected".to_string(),
                });
            }
            Ok(IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            })
        }
    }

    #[test]
    fn startup_profile_dispatches_workspace_preset_and_spawns_in_order() {
        // Verify validation rejects empty cmd and workspace = 0.
        let empty_cmd_err = parse_startup_profile(
            r#"
[[entries]]
cmd = "   "
workspace = 1
"#,
        )
        .expect_err("empty cmd must be rejected");
        assert!(matches!(empty_cmd_err, SessionError::InvalidProfile(_)));

        let zero_ws_err = parse_startup_profile(
            r#"
[[entries]]
cmd = "foot"
workspace = 0
"#,
        )
        .expect_err("workspace = 0 must be rejected");
        assert!(matches!(zero_ws_err, SessionError::InvalidProfile(_)));

        // Parse valid multi-entry profile.
        let profile = parse_startup_profile(
            r#"
[[entries]]
cmd = "foot"
args = ["--title", "main"]
workspace = 1
zone_preset = "Cockpit"

[[entries]]
cmd = "editor"
args = ["--new-window"]
workspace = 2

[entries.env]
CUSTOM_ROLE = "coding"
TERM = "xterm-256color"
"#,
        )
        .expect("valid profile should parse");
        assert_eq!(profile.entries.len(), 2);

        let session_env = SessionEnv::new(
            "wayland-1",
            "/run/user/1000/tycho-compositor.sock",
            Some("/run/user/1000/ssh-agent.sock".to_string()),
        );

        let log = Rc::new(RefCell::new(Vec::new()));
        let mut runner = MockRunner {
            log: Rc::clone(&log),
        };
        let mut ipc = MockIpc {
            log: Rc::clone(&log),
            fail_next: false,
        };

        propagate_session_env(&mut runner, &session_env).expect("propagate_session_env failed");
        start_session_target(&mut runner, &session_env).expect("start_session_target failed");
        execute_startup_profile(&mut runner, &mut ipc, &session_env, &profile)
            .expect("execute_startup_profile failed");

        let events = log.borrow();
        assert_eq!(events.len(), 8);

        // 1. systemctl --user import-environment (sorted keys)
        assert_eq!(
            events[0],
            RecordedEvent::RunStatus {
                program: "systemctl".to_string(),
                args: vec![
                    "--user".to_string(),
                    "import-environment".to_string(),
                    "SSH_AUTH_SOCK".to_string(),
                    "TYCHO_COMPOSITOR_SOCK".to_string(),
                    "WAYLAND_DISPLAY".to_string(),
                    "XDG_CURRENT_DESKTOP".to_string(),
                    "XDG_SESSION_DESKTOP".to_string(),
                    "XDG_SESSION_TYPE".to_string(),
                ],
                env: session_env.vars().clone(),
            }
        );

        // 2. dbus-update-activation-environment --systemd (sorted KEY=VAL)
        assert_eq!(
            events[1],
            RecordedEvent::RunStatus {
                program: "dbus-update-activation-environment".to_string(),
                args: vec![
                    "--systemd".to_string(),
                    "SSH_AUTH_SOCK=/run/user/1000/ssh-agent.sock".to_string(),
                    "TYCHO_COMPOSITOR_SOCK=/run/user/1000/tycho-compositor.sock".to_string(),
                    "WAYLAND_DISPLAY=wayland-1".to_string(),
                    "XDG_CURRENT_DESKTOP=Tycho".to_string(),
                    "XDG_SESSION_DESKTOP=tycho".to_string(),
                    "XDG_SESSION_TYPE=wayland".to_string(),
                ],
                env: session_env.vars().clone(),
            }
        );

        // 3. systemctl --user start tycho-session.target
        assert_eq!(
            events[2],
            RecordedEvent::RunStatus {
                program: "systemctl".to_string(),
                args: vec![
                    "--user".to_string(),
                    "start".to_string(),
                    "tycho-session.target".to_string(),
                ],
                env: session_env.vars().clone(),
            }
        );

        // 4. SwitchWorkspace { index: 1 }
        assert_eq!(
            events[3],
            RecordedEvent::Ipc(IpcCommand::SwitchWorkspace { index: 1 })
        );

        // 5. ApplyZonePreset { preset: ZonePreset::Cockpit }
        assert_eq!(
            events[4],
            RecordedEvent::Ipc(IpcCommand::ApplyZonePreset {
                preset: ZonePreset::Cockpit,
            })
        );

        // 6. spawn_detached foot with session env
        assert_eq!(
            events[5],
            RecordedEvent::SpawnDetached {
                program: "foot".to_string(),
                args: vec!["--title".to_string(), "main".to_string()],
                env: session_env.vars().clone(),
            }
        );

        // 7. SwitchWorkspace { index: 2 }
        assert_eq!(
            events[6],
            RecordedEvent::Ipc(IpcCommand::SwitchWorkspace { index: 2 })
        );

        // 8. spawn_detached editor with XDG_CURRENT_DESKTOP=Tycho + merged entry env
        let mut expected_entry2_env = session_env.vars().clone();
        expected_entry2_env.insert("CUSTOM_ROLE".to_string(), "coding".to_string());
        expected_entry2_env.insert("TERM".to_string(), "xterm-256color".to_string());
        assert_eq!(
            expected_entry2_env
                .get("XDG_CURRENT_DESKTOP")
                .map(String::as_str),
            Some("Tycho")
        );
        assert_eq!(
            events[7],
            RecordedEvent::SpawnDetached {
                program: "editor".to_string(),
                args: vec!["--new-window".to_string()],
                env: expected_entry2_env,
            }
        );
        drop(events);

        // Also verify IPC error aborts startup profile execution.
        let mut failing_ipc = MockIpc {
            log: Rc::clone(&log),
            fail_next: true,
        };
        let err = execute_startup_profile(&mut runner, &mut failing_ipc, &session_env, &profile)
            .expect_err("IPC Error response must fail profile execution");
        assert!(matches!(err, SessionError::CompositorError { .. }));
    }
}
