use std::collections::VecDeque;
use std::fs::{self, Permissions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tycho_tiler::{Direction, Edge, PixelRect, TileId, ZonePreset};

use crate::layout_bridge::{BridgeError, WorkspaceSet};
use crate::output_config::{VrrMode, VrrSupportState};

/// Current version of the `TYCHO_COMPOSITOR_SOCK` newline-delimited JSON protocol.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// Environment variable pointing to the active `tycho-compositor` Unix socket.
pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";

/// Maximum permitted length (in bytes) for a single newline-delimited IPC frame.
pub const MAX_IPC_LINE_BYTES: usize = 65_536;

/// Maximum permitted outbound write buffer size (in bytes) per IPC peer.
pub const MAX_IPC_WRITE_BUF_BYTES: usize = 262_144;

/// Virtual touch contact action injected via [`IpcCommand::InjectTouch`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TouchAction {
    Down {
        slot: u32,
        x: f64,
        y: f64,
        time_msec: u32,
    },
    Motion {
        slot: u32,
        x: f64,
        y: f64,
        time_msec: u32,
    },
    Up {
        slot: u32,
        time_msec: u32,
    },
    Frame,
    Cancel,
}

/// Versioned request envelope sent by IPC clients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcRequest {
    pub version: u32,
    pub command: IpcCommand,
}

/// Commands accepted by [`IpcServer`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IpcCommand {
    Ping,
    GetState,
    GetWorkspaces,
    GetOutputs,
    SwitchWorkspace {
        index: u32,
    },
    FocusWindow {
        window_id: u64,
    },
    CloseWindow {
        window_id: Option<u64>,
    },
    FocusDirection {
        direction: Direction,
    },
    FocusNext {
        reverse: bool,
    },
    MoveActiveToWorkspace {
        index: u32,
    },
    ResizeActive {
        edge: Edge,
        direction: Direction,
    },
    MoveActive {
        direction: Direction,
    },
    EdgeJumpActive {
        direction: Direction,
    },
    ToggleFloating,
    ToggleFullscreen,
    ApplyZonePreset {
        preset: ZonePreset,
    },
    SubscribeEvents,
    ExitSession,
    InjectTouch {
        action: TouchAction,
    },
    SetOutputVrr {
        output: Option<String>,
        mode: VrrMode,
    },
    SetOutputTearing {
        output: Option<String>,
        allow_tearing: bool,
    },
    ReloadInputConfig {
        path: Option<String>,
    },
}

/// Live output VRR/tearing policy and hardware telemetry tracked by [`IpcServer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputDisplayState {
    pub name: String,
    pub vrr_mode: VrrMode,
    pub vrr_support: VrrSupportState,
    pub vrr_enabled: bool,
    pub allow_tearing: bool,
    pub tearing_supported: bool,
    pub tearing_active: bool,
}

impl Default for OutputDisplayState {
    fn default() -> Self {
        Self {
            name: "primary".to_string(),
            vrr_mode: VrrMode::Off,
            vrr_support: VrrSupportState::NotSupported,
            vrr_enabled: false,
            allow_tearing: false,
            tearing_supported: false,
            tearing_active: false,
        }
    }
}

/// Summary of a single workspace returned by `GetWorkspaces`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSummary {
    pub index: u32,
    pub active: bool,
    pub window_count: usize,
    pub focused_window: Option<u64>,
}

/// Output geometry descriptor returned by `GetOutputs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputInfo {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub usable_area: PixelRect,
    #[serde(default)]
    pub vrr_mode: VrrMode,
    #[serde(default)]
    pub vrr_support: VrrSupportState,
    #[serde(default)]
    pub vrr_enabled: bool,
    #[serde(default)]
    pub allow_tearing: bool,
    #[serde(default)]
    pub tearing_supported: bool,
    #[serde(default)]
    pub tearing_active: bool,
}

/// Snapshot of compositor workspace/focus state returned by `GetState`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompositorStateSnapshot {
    pub active_workspace: u32,
    pub workspace_count: u32,
    pub focused_window: Option<u64>,
    pub focused_app_id: Option<String>,
    pub output_width: u32,
    pub output_height: u32,
    #[serde(default)]
    pub caps_lock: bool,
    #[serde(default)]
    pub num_lock: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub wayland_display: Option<String>,
}

/// Typed payload carried inside [`IpcResponse::Ok`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpcPayload {
    Pong,
    Ack,
    Subscribed,
    State(CompositorStateSnapshot),
    Workspaces(Vec<WorkspaceSummary>),
    Outputs(Vec<OutputInfo>),
    GeometryCommits(Vec<(TileId, u32, PixelRect)>),
}

/// Versioned response envelope emitted by [`IpcServer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpcResponse {
    Ok {
        version: u32,
        payload: IpcPayload,
    },
    Error {
        version: u32,
        code: String,
        message: String,
    },
}

/// Asynchronous state-change events broadcast to subscribed IPC clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpcEvent {
    WorkspaceChanged {
        active: u32,
    },
    FocusChanged {
        window_id: Option<u64>,
        app_id: Option<String>,
    },
    OutputsChanged,
    ModifiersChanged {
        caps_lock: bool,
        num_lock: bool,
    },
}

/// Errors produced by [`IpcServer`] and [`send_ipc_request`].
#[derive(Debug, Error)]
pub enum IpcError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("existing path `{0}` is not a Unix domain socket")]
    NotASocket(PathBuf),
    #[error("socket `{0}` is already in use by an active server")]
    SocketInUse(PathBuf),
    #[error("IPC frame exceeds maximum length of {MAX_IPC_LINE_BYTES} bytes")]
    FrameTooLarge,
}

struct ClientConn {
    id: u64,
    stream: UnixStream,
    buf: Vec<u8>,
    write_buf: VecDeque<u8>,
}

enum LineOutcome {
    Respond {
        response: IpcResponse,
        events: Vec<IpcEvent>,
        subscribed: bool,
    },
    DeferInputReload {
        path: Option<String>,
    },
}

struct SubscriberConn {
    stream: UnixStream,
    write_buf: VecDeque<u8>,
}

/// Non-blocking newline-delimited JSON Unix-socket IPC server (`TYCHO_COMPOSITOR_SOCK`).
pub struct IpcServer {
    socket_path: PathBuf,
    listener: UnixListener,
    next_client_id: u64,
    clients: Vec<ClientConn>,
    subscribers: Vec<SubscriberConn>,
    exit_requested: bool,
    caps_lock: bool,
    num_lock: bool,
    locked: bool,
    wayland_display: Option<String>,
    focus_window_requested: bool,
    pending_close_windows: Vec<TileId>,
    pending_touch_actions: Vec<TouchAction>,
    pending_input_reloads: Vec<(u64, Option<String>)>,
    pending_output_policy_updates: Vec<(String, VrrMode, bool)>,
    outputs_snapshot: Option<Vec<OutputInfo>>,
    output_display: OutputDisplayState,
}

impl IpcServer {
    /// Binds a non-blocking Unix domain socket at `socket_path` with `0o600` permissions.
    ///
    /// If `socket_path` already exists, it is removed **only** when it is a Unix domain socket
    /// whose `UnixStream::connect` returns `ConnectionRefused`. Regular files, directories,
    /// and symlinks are never unlinked.
    pub fn bind(socket_path: impl AsRef<Path>) -> Result<Self, IpcError> {
        let path = socket_path.as_ref().to_path_buf();

        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                if !meta.file_type().is_socket() {
                    return Err(IpcError::NotASocket(path));
                }
                match UnixStream::connect(&path) {
                    Ok(_) => return Err(IpcError::SocketInUse(path)),
                    Err(err)
                        if matches!(
                            err.kind(),
                            ErrorKind::ConnectionRefused | ErrorKind::NotFound
                        ) =>
                    {
                        fs::remove_file(&path)?;
                    }
                    Err(err) => return Err(IpcError::Io(err)),
                }
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(IpcError::Io(err)),
        }

        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;

        Ok(Self {
            socket_path: path,
            listener,
            next_client_id: 1,
            clients: Vec::new(),
            subscribers: Vec::new(),
            exit_requested: false,
            caps_lock: false,
            num_lock: false,
            locked: false,
            wayland_display: None,
            focus_window_requested: false,
            pending_close_windows: Vec::new(),
            pending_touch_actions: Vec::new(),
            pending_input_reloads: Vec::new(),
            pending_output_policy_updates: Vec::new(),
            outputs_snapshot: None,
            output_display: OutputDisplayState::default(),
        })
    }

    /// Returns the filesystem path of the bound Unix domain socket.
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Returns a borrowed file descriptor for the listening Unix domain socket
    /// suitable for registration with `calloop`.
    pub fn listener_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }

    /// Returns `true` only while at least one connected non-subscriber client
    /// stream is mid-request (has buffered partial input) or has pending
    /// outbound response bytes.
    pub fn has_active_clients(&self) -> bool {
        self.clients
            .iter()
            .any(|client| !client.buf.is_empty() || !client.write_buf.is_empty())
            || self.subscribers.iter().any(|sub| !sub.write_buf.is_empty())
    }

    /// Accepts any pending listener connections and returns `true` if there are
    /// connected clients, pending outbound subscriber frames, or queued
    /// deferred IPC work to process.
    pub fn has_pending_activity(&mut self) -> bool {
        let _ = self.accept_pending();
        !self.clients.is_empty()
            || self.subscribers.iter().any(|sub| !sub.write_buf.is_empty())
            || !self.pending_close_windows.is_empty()
            || !self.pending_touch_actions.is_empty()
            || !self.pending_input_reloads.is_empty()
            || !self.pending_output_policy_updates.is_empty()
            || self.focus_window_requested
            || self.exit_requested
    }

    pub(crate) fn client_fds(&self) -> Vec<(u64, BorrowedFd<'_>)> {
        self.clients
            .iter()
            .map(|client| (client.id, client.stream.as_fd()))
            .collect()
    }

    /// Returns `true` if a client has issued [`IpcCommand::ExitSession`].
    pub const fn exit_requested(&self) -> bool {
        self.exit_requested
    }

    /// Synchronizes runtime modifier and session-lock flags reported in `GetState`
    /// and enforced during IPC command gating.
    pub fn sync_runtime_flags(&mut self, caps_lock: bool, num_lock: bool, locked: bool) {
        self.caps_lock = caps_lock;
        self.num_lock = num_lock;
        self.locked = locked;
    }

    /// Records the bound `WAYLAND_DISPLAY` socket name reported in `GetState`.
    pub fn set_wayland_display(&mut self, display: impl Into<String>) {
        self.wayland_display = Some(display.into());
    }

    /// Returns the bound `WAYLAND_DISPLAY` socket name, if set.
    pub fn wayland_display(&self) -> Option<&str> {
        self.wayland_display.as_deref()
    }

    /// Returns `true` (and resets the flag) if [`IpcCommand::FocusWindow`] succeeded
    /// during the last poll, even when the target window was already focused.
    pub fn take_focus_window_requested(&mut self) -> bool {
        std::mem::take(&mut self.focus_window_requested)
    }

    /// Drains any [`TileId`] close requests accepted via [`IpcCommand::CloseWindow`]
    /// during the last poll.
    pub fn take_pending_close_windows(&mut self) -> Vec<TileId> {
        std::mem::take(&mut self.pending_close_windows)
    }

    /// Drains any [`TouchAction`]s accepted via [`IpcCommand::InjectTouch`] during
    /// the last poll.
    pub fn take_pending_touch_actions(&mut self) -> Vec<TouchAction> {
        std::mem::take(&mut self.pending_touch_actions)
    }

    pub(crate) fn take_pending_input_reloads(&mut self) -> Vec<(u64, Option<String>)> {
        std::mem::take(&mut self.pending_input_reloads)
    }

    /// Synchronizes the multi-output snapshot reported verbatim by [`IpcCommand::GetOutputs`]
    /// and targeted by [`IpcCommand::SetOutputVrr`] / [`IpcCommand::SetOutputTearing`].
    pub fn sync_outputs_snapshot(&mut self, outputs: Vec<OutputInfo>) {
        if let Some(primary) = outputs.first() {
            self.output_display = OutputDisplayState {
                name: primary.name.clone(),
                vrr_mode: primary.vrr_mode,
                vrr_support: primary.vrr_support,
                vrr_enabled: primary.vrr_enabled,
                allow_tearing: primary.allow_tearing,
                tearing_supported: primary.tearing_supported,
                tearing_active: primary.tearing_active,
            };
        } else {
            self.output_display.vrr_support = VrrSupportState::NotSupported;
            self.output_display.vrr_enabled = false;
            self.output_display.tearing_supported = false;
            self.output_display.tearing_active = false;
        }
        self.outputs_snapshot = Some(outputs);
    }

    /// Drains any per-output `(name, vrr_mode, allow_tearing)` policy updates accepted via
    /// [`IpcCommand::SetOutputVrr`] or [`IpcCommand::SetOutputTearing`] during the last poll.
    pub fn take_pending_output_policy_updates(&mut self) -> Vec<(String, VrrMode, bool)> {
        std::mem::take(&mut self.pending_output_policy_updates)
    }

    pub(crate) fn complete_deferred_response(&mut self, client_id: u64, response: IpcResponse) {
        if let Some(pos) = self.clients.iter().position(|c| c.id == client_id) {
            let client = &mut self.clients[pos];
            let keep = enqueue_json_line(&mut client.stream, &mut client.write_buf, &response);
            if !keep {
                self.clients.remove(pos);
            }
        }
    }

    /// Synchronizes live output connector name and VRR/tearing hardware telemetry while
    /// preserving the active `vrr_mode` and `allow_tearing` policy settings.
    pub fn sync_output_hardware_state(
        &mut self,
        name: impl Into<String>,
        vrr_support: VrrSupportState,
        vrr_enabled: bool,
        tearing_supported: bool,
        tearing_active: bool,
    ) {
        self.output_display.name = name.into();
        self.output_display.vrr_support = vrr_support;
        self.output_display.vrr_enabled = vrr_enabled;
        self.output_display.tearing_supported = tearing_supported;
        self.output_display.tearing_active = tearing_active;
    }

    /// Sets the initial or configured output VRR and tearing policy.
    pub fn set_output_display_policy(&mut self, vrr_mode: VrrMode, allow_tearing: bool) {
        self.output_display.vrr_mode = vrr_mode;
        self.output_display.allow_tearing = allow_tearing;
    }

    /// Returns the current [`OutputDisplayState`] tracked by this IPC server.
    pub fn output_display_state(&self) -> &OutputDisplayState {
        &self.output_display
    }

    /// Accepts pending connections, processes complete client requests against `workspaces`,
    /// broadcasts any generated [`IpcEvent`]s to subscribers, and returns those events.
    pub fn poll_once(&mut self, workspaces: &mut WorkspaceSet) -> Result<Vec<IpcEvent>, IpcError> {
        self.poll_once_inner(workspaces, false)
    }

    pub(crate) fn poll_once_deferred_reload(
        &mut self,
        workspaces: &mut WorkspaceSet,
    ) -> Result<Vec<IpcEvent>, IpcError> {
        self.poll_once_inner(workspaces, true)
    }

    fn poll_once_inner(
        &mut self,
        workspaces: &mut WorkspaceSet,
        defer_input_reload: bool,
    ) -> Result<Vec<IpcEvent>, IpcError> {
        self.accept_pending()?;
        self.subscribers
            .retain_mut(|sub| flush_outbound(&mut sub.stream, &mut sub.write_buf));

        let mut events = Vec::new();
        let clients = std::mem::take(&mut self.clients);
        let mut remaining_clients = Vec::with_capacity(clients.len());

        for mut client in clients {
            if !flush_outbound(&mut client.stream, &mut client.write_buf) {
                continue;
            }

            let mut keep = true;
            let mut promote_subscriber = false;
            let mut deferred_reload = false;
            let mut chunk = [0u8; 4096];

            loop {
                while let Some(nl_pos) = client.buf.iter().position(|&b| b == b'\n') {
                    let mut line: Vec<u8> = client.buf.drain(..=nl_pos).collect();
                    // Strip trailing '\n' and optional '\r'.
                    if line.last() == Some(&b'\n') {
                        line.pop();
                    }
                    if line.last() == Some(&b'\r') {
                        line.pop();
                    }

                    if line.len() > MAX_IPC_LINE_BYTES {
                        let resp = frame_too_large_response();
                        let _ = enqueue_json_line(&mut client.stream, &mut client.write_buf, &resp);
                        keep = false;
                        break;
                    }

                    match self.handle_line(&line, workspaces, defer_input_reload) {
                        LineOutcome::Respond {
                            response,
                            events: mut cmd_events,
                            subscribed,
                        } => {
                            events.append(&mut cmd_events);
                            if !enqueue_json_line(
                                &mut client.stream,
                                &mut client.write_buf,
                                &response,
                            ) {
                                keep = false;
                                break;
                            }
                            if subscribed {
                                promote_subscriber = true;
                                break;
                            }
                        }
                        LineOutcome::DeferInputReload { path } => {
                            self.pending_input_reloads.push((client.id, path));
                            deferred_reload = true;
                            break;
                        }
                    }
                }

                if !keep || promote_subscriber || deferred_reload {
                    break;
                }

                if client.buf.len() > MAX_IPC_LINE_BYTES + 2 {
                    let resp = frame_too_large_response();
                    let _ = enqueue_json_line(&mut client.stream, &mut client.write_buf, &resp);
                    keep = false;
                    break;
                }

                match client.stream.read(&mut chunk) {
                    Ok(0) => {
                        keep = false;
                        break;
                    }
                    Ok(n) => {
                        client.buf.extend_from_slice(&chunk[..n]);
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => {
                        keep = false;
                        break;
                    }
                }
            }

            if promote_subscriber {
                self.subscribers.push(SubscriberConn {
                    stream: client.stream,
                    write_buf: client.write_buf,
                });
            } else if keep {
                remaining_clients.push(client);
            }
        }

        self.clients = remaining_clients;

        for event in &events {
            self.broadcast_event(event);
        }

        Ok(events)
    }

    /// Broadcasts an [`IpcEvent`] to all connected event subscribers, dropping dead peers.
    pub fn broadcast_event(&mut self, event: &IpcEvent) {
        self.subscribers
            .retain_mut(|sub| enqueue_json_line(&mut sub.stream, &mut sub.write_buf, event));
    }

    fn accept_pending(&mut self) -> Result<(), IpcError> {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true)?;
                    let id = self.next_client_id;
                    self.next_client_id = self.next_client_id.saturating_add(1);
                    self.clients.push(ClientConn {
                        id,
                        stream,
                        buf: Vec::new(),
                        write_buf: VecDeque::new(),
                    });
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) => return Err(IpcError::Io(err)),
            }
        }
        Ok(())
    }

    fn handle_line(
        &mut self,
        line: &[u8],
        workspaces: &mut WorkspaceSet,
        defer_input_reload: bool,
    ) -> LineOutcome {
        let request: IpcRequest = match serde_json::from_slice(line) {
            Ok(req) => req,
            Err(err) => {
                return LineOutcome::Respond {
                    response: IpcResponse::Error {
                        version: IPC_PROTOCOL_VERSION,
                        code: "invalid_request".to_string(),
                        message: err.to_string(),
                    },
                    events: Vec::new(),
                    subscribed: false,
                };
            }
        };

        if request.version != IPC_PROTOCOL_VERSION {
            return LineOutcome::Respond {
                response: IpcResponse::Error {
                    version: IPC_PROTOCOL_VERSION,
                    code: "unsupported_version".to_string(),
                    message: format!(
                        "unsupported IPC protocol version {} (expected {})",
                        request.version, IPC_PROTOCOL_VERSION
                    ),
                },
                events: Vec::new(),
                subscribed: false,
            };
        }

        if self.locked
            && matches!(
                request.command,
                IpcCommand::SwitchWorkspace { .. }
                    | IpcCommand::FocusWindow { .. }
                    | IpcCommand::CloseWindow { .. }
                    | IpcCommand::FocusDirection { .. }
                    | IpcCommand::FocusNext { .. }
                    | IpcCommand::MoveActiveToWorkspace { .. }
                    | IpcCommand::ResizeActive { .. }
                    | IpcCommand::MoveActive { .. }
                    | IpcCommand::EdgeJumpActive { .. }
                    | IpcCommand::ToggleFloating
                    | IpcCommand::ToggleFullscreen
                    | IpcCommand::ApplyZonePreset { .. }
                    | IpcCommand::ExitSession
                    | IpcCommand::SetOutputVrr { .. }
                    | IpcCommand::SetOutputTearing { .. }
                    | IpcCommand::ReloadInputConfig { .. }
            )
        {
            return LineOutcome::Respond {
                response: IpcResponse::Error {
                    version: IPC_PROTOCOL_VERSION,
                    code: "session_locked".to_string(),
                    message: "mutating IPC commands are rejected while the session is locked"
                        .to_string(),
                },
                events: Vec::new(),
                subscribed: false,
            };
        }

        if let IpcCommand::ReloadInputConfig { path } = request.command {
            if defer_input_reload {
                return LineOutcome::DeferInputReload { path };
            }
            let response = match crate::input::resolve_effective_input_config(
                path.as_deref().map(Path::new),
            ) {
                Ok(_) => IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Ack,
                },
                Err(err) => IpcResponse::Error {
                    version: IPC_PROTOCOL_VERSION,
                    code: "invalid_input_config".to_string(),
                    message: err.to_string(),
                },
            };
            return LineOutcome::Respond {
                response,
                events: Vec::new(),
                subscribed: false,
            };
        }

        let (response, events, subscribed) =
            self.handle_standard_command(request.command, workspaces);
        LineOutcome::Respond {
            response,
            events,
            subscribed,
        }
    }

    fn handle_standard_command(
        &mut self,
        command: IpcCommand,
        workspaces: &mut WorkspaceSet,
    ) -> (IpcResponse, Vec<IpcEvent>, bool) {
        match command {
            IpcCommand::Ping => (
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Pong,
                },
                Vec::new(),
                false,
            ),
            IpcCommand::GetState => {
                let focused = workspaces.focused_window();
                let focused_app_id = focused
                    .and_then(|id| workspaces.window_app_id(id))
                    .map(str::to_string);
                let (output_width, output_height) = workspaces.output_dimensions();
                let snapshot = CompositorStateSnapshot {
                    active_workspace: workspaces.active_workspace(),
                    workspace_count: workspaces.workspace_count(),
                    focused_window: focused.map(|id| id.0),
                    focused_app_id,
                    output_width,
                    output_height,
                    caps_lock: self.caps_lock,
                    num_lock: self.num_lock,
                    locked: self.locked,
                    wayland_display: self.wayland_display.clone(),
                };
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::State(snapshot),
                    },
                    Vec::new(),
                    false,
                )
            }
            IpcCommand::GetWorkspaces => {
                let summaries = workspaces
                    .workspace_summaries()
                    .into_iter()
                    .map(|(index, active, window_count, focused)| WorkspaceSummary {
                        index,
                        active,
                        window_count,
                        focused_window: focused.map(|id| id.0),
                    })
                    .collect();
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Workspaces(summaries),
                    },
                    Vec::new(),
                    false,
                )
            }
            IpcCommand::GetOutputs => {
                let outputs = if let Some(snapshot) = &self.outputs_snapshot {
                    snapshot.clone()
                } else {
                    let (width, height) = workspaces.output_dimensions();
                    vec![OutputInfo {
                        name: self.output_display.name.clone(),
                        width,
                        height,
                        usable_area: workspaces.usable_area(),
                        vrr_mode: self.output_display.vrr_mode,
                        vrr_support: self.output_display.vrr_support,
                        vrr_enabled: self.output_display.vrr_enabled,
                        allow_tearing: self.output_display.allow_tearing,
                        tearing_supported: self.output_display.tearing_supported,
                        tearing_active: self.output_display.tearing_active,
                    }]
                };
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Outputs(outputs),
                    },
                    Vec::new(),
                    false,
                )
            }
            IpcCommand::SwitchWorkspace { index } => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.switch_workspace(index) {
                    Ok(commits) => {
                        let events =
                            mutation_events(workspaces, prev_workspace, prev_focused, &commits);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::GeometryCommits(commits),
                            },
                            events,
                            false,
                        )
                    }
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::FocusWindow { window_id } => {
                let tile_id = TileId(window_id);
                if workspaces.window_workspace(tile_id) != Some(workspaces.active_workspace()) {
                    return (
                        bridge_error_response(BridgeError::WindowNotFound(window_id)),
                        Vec::new(),
                        false,
                    );
                }
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                let _ = workspaces.focus_window(tile_id);
                self.focus_window_requested = true;
                let events = mutation_events(workspaces, prev_workspace, prev_focused, &[]);
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Ack,
                    },
                    events,
                    false,
                )
            }
            IpcCommand::CloseWindow { window_id } => {
                let target = match window_id {
                    Some(id) => {
                        let tile_id = TileId(id);
                        if workspaces.window_workspace(tile_id).is_none() {
                            return (
                                bridge_error_response(BridgeError::WindowNotFound(id)),
                                Vec::new(),
                                false,
                            );
                        }
                        tile_id
                    }
                    None => match workspaces.focused_window() {
                        Some(tile_id) => tile_id,
                        None => {
                            return (
                                bridge_error_response(BridgeError::NoActiveWindow),
                                Vec::new(),
                                false,
                            );
                        }
                    },
                };
                self.pending_close_windows.push(target);
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Ack,
                    },
                    Vec::new(),
                    false,
                )
            }
            IpcCommand::FocusDirection { direction } => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.focus_direction(direction) {
                    Ok(Some(_)) => {
                        self.focus_window_requested = true;
                        let events = mutation_events(workspaces, prev_workspace, prev_focused, &[]);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::Ack,
                            },
                            events,
                            false,
                        )
                    }
                    Ok(None) => (
                        IpcResponse::Ok {
                            version: IPC_PROTOCOL_VERSION,
                            payload: IpcPayload::Ack,
                        },
                        Vec::new(),
                        false,
                    ),
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::FocusNext { reverse } => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                if workspaces.focus_next(reverse).is_some() {
                    self.focus_window_requested = true;
                }
                let events = mutation_events(workspaces, prev_workspace, prev_focused, &[]);
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Ack,
                    },
                    events,
                    false,
                )
            }
            IpcCommand::MoveActiveToWorkspace { index } => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.move_active_to_workspace(index) {
                    Ok(commits) => {
                        let events =
                            mutation_events(workspaces, prev_workspace, prev_focused, &commits);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::GeometryCommits(commits),
                            },
                            events,
                            false,
                        )
                    }
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::ResizeActive { edge, direction } => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.resize_active(edge, direction) {
                    Ok(commits) => {
                        let events =
                            mutation_events(workspaces, prev_workspace, prev_focused, &commits);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::GeometryCommits(commits),
                            },
                            events,
                            false,
                        )
                    }
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::MoveActive { direction } => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.move_active(direction) {
                    Ok(commits) => {
                        let events =
                            mutation_events(workspaces, prev_workspace, prev_focused, &commits);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::GeometryCommits(commits),
                            },
                            events,
                            false,
                        )
                    }
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::EdgeJumpActive { direction } => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.edge_jump_active(direction) {
                    Ok(commits) => {
                        let events =
                            mutation_events(workspaces, prev_workspace, prev_focused, &commits);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::GeometryCommits(commits),
                            },
                            events,
                            false,
                        )
                    }
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::ToggleFloating => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.toggle_floating_active() {
                    Ok(commits) => {
                        let events =
                            mutation_events(workspaces, prev_workspace, prev_focused, &commits);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::GeometryCommits(commits),
                            },
                            events,
                            false,
                        )
                    }
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::ToggleFullscreen => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.toggle_fullscreen_active() {
                    Ok(commits) => {
                        let events =
                            mutation_events(workspaces, prev_workspace, prev_focused, &commits);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::GeometryCommits(commits),
                            },
                            events,
                            false,
                        )
                    }
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::ApplyZonePreset { preset } => {
                let prev_workspace = workspaces.active_workspace();
                let prev_focused = workspaces.focused_window();
                match workspaces.apply_zone_preset(preset) {
                    Ok(commits) => {
                        let events =
                            mutation_events(workspaces, prev_workspace, prev_focused, &commits);
                        (
                            IpcResponse::Ok {
                                version: IPC_PROTOCOL_VERSION,
                                payload: IpcPayload::GeometryCommits(commits),
                            },
                            events,
                            false,
                        )
                    }
                    Err(err) => (bridge_error_response(err), Vec::new(), false),
                }
            }
            IpcCommand::SubscribeEvents => (
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Subscribed,
                },
                Vec::new(),
                true,
            ),
            IpcCommand::ExitSession => {
                self.exit_requested = true;
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Ack,
                    },
                    Vec::new(),
                    false,
                )
            }
            IpcCommand::InjectTouch { action } => {
                let valid = match action {
                    TouchAction::Down { x, y, .. } | TouchAction::Motion { x, y, .. } => {
                        x.is_finite() && y.is_finite()
                    }
                    TouchAction::Up { .. } | TouchAction::Frame | TouchAction::Cancel => true,
                };
                if !valid {
                    return (
                        IpcResponse::Error {
                            version: IPC_PROTOCOL_VERSION,
                            code: "invalid_request".to_string(),
                            message: "touch coordinates must be finite".to_string(),
                        },
                        Vec::new(),
                        false,
                    );
                }
                self.pending_touch_actions.push(action);
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Ack,
                    },
                    Vec::new(),
                    false,
                )
            }
            IpcCommand::SetOutputVrr { output, mode } => {
                if let Some(snapshot) = self.outputs_snapshot.as_mut() {
                    let target_idx = match output.as_deref() {
                        None | Some("primary") => (!snapshot.is_empty()).then_some(0),
                        Some(wanted) => snapshot.iter().position(|o| o.name == wanted),
                    };
                    let Some(idx) = target_idx else {
                        let label = output.as_deref().unwrap_or("primary");
                        return (
                            IpcResponse::Error {
                                version: IPC_PROTOCOL_VERSION,
                                code: "output_not_found".to_string(),
                                message: format!("unknown output `{label}`"),
                            },
                            Vec::new(),
                            false,
                        );
                    };
                    let mut events = Vec::new();
                    let entry = &mut snapshot[idx];
                    if entry.vrr_mode != mode {
                        entry.vrr_mode = mode;
                        self.pending_output_policy_updates.push((
                            entry.name.clone(),
                            entry.vrr_mode,
                            entry.allow_tearing,
                        ));
                        if idx == 0 {
                            self.output_display.vrr_mode = mode;
                        }
                        events.push(IpcEvent::OutputsChanged);
                    }
                    return (
                        IpcResponse::Ok {
                            version: IPC_PROTOCOL_VERSION,
                            payload: IpcPayload::Ack,
                        },
                        events,
                        false,
                    );
                }

                if let Some(ref wanted) = output {
                    if wanted != &self.output_display.name && wanted != "primary" {
                        return (
                            IpcResponse::Error {
                                version: IPC_PROTOCOL_VERSION,
                                code: "output_not_found".to_string(),
                                message: format!(
                                    "unknown output `{wanted}` (active output is `{}`)",
                                    self.output_display.name
                                ),
                            },
                            Vec::new(),
                            false,
                        );
                    }
                }
                let mut events = Vec::new();
                if self.output_display.vrr_mode != mode {
                    self.output_display.vrr_mode = mode;
                    events.push(IpcEvent::OutputsChanged);
                }
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Ack,
                    },
                    events,
                    false,
                )
            }
            IpcCommand::SetOutputTearing {
                output,
                allow_tearing,
            } => {
                if let Some(snapshot) = self.outputs_snapshot.as_mut() {
                    let target_idx = match output.as_deref() {
                        None | Some("primary") => (!snapshot.is_empty()).then_some(0),
                        Some(wanted) => snapshot.iter().position(|o| o.name == wanted),
                    };
                    let Some(idx) = target_idx else {
                        let label = output.as_deref().unwrap_or("primary");
                        return (
                            IpcResponse::Error {
                                version: IPC_PROTOCOL_VERSION,
                                code: "output_not_found".to_string(),
                                message: format!("unknown output `{label}`"),
                            },
                            Vec::new(),
                            false,
                        );
                    };
                    let mut events = Vec::new();
                    let entry = &mut snapshot[idx];
                    if entry.allow_tearing != allow_tearing {
                        entry.allow_tearing = allow_tearing;
                        self.pending_output_policy_updates.push((
                            entry.name.clone(),
                            entry.vrr_mode,
                            entry.allow_tearing,
                        ));
                        if idx == 0 {
                            self.output_display.allow_tearing = allow_tearing;
                        }
                        events.push(IpcEvent::OutputsChanged);
                    }
                    return (
                        IpcResponse::Ok {
                            version: IPC_PROTOCOL_VERSION,
                            payload: IpcPayload::Ack,
                        },
                        events,
                        false,
                    );
                }

                if let Some(ref wanted) = output {
                    if wanted != &self.output_display.name && wanted != "primary" {
                        return (
                            IpcResponse::Error {
                                version: IPC_PROTOCOL_VERSION,
                                code: "output_not_found".to_string(),
                                message: format!(
                                    "unknown output `{wanted}` (active output is `{}`)",
                                    self.output_display.name
                                ),
                            },
                            Vec::new(),
                            false,
                        );
                    }
                }
                let mut events = Vec::new();
                if self.output_display.allow_tearing != allow_tearing {
                    self.output_display.allow_tearing = allow_tearing;
                    events.push(IpcEvent::OutputsChanged);
                }
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Ack,
                    },
                    events,
                    false,
                )
            }
            IpcCommand::ReloadInputConfig { .. } => unreachable!("handled in handle_line"),
        }
    }
}

impl AsFd for IpcServer {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.socket_path) {
            if meta.file_type().is_socket() {
                let _ = fs::remove_file(&self.socket_path);
            }
        }
    }
}

fn frame_too_large_response() -> IpcResponse {
    IpcResponse::Error {
        version: IPC_PROTOCOL_VERSION,
        code: "frame_too_large".to_string(),
        message: format!("IPC frame exceeds maximum allowed size of {MAX_IPC_LINE_BYTES} bytes"),
    }
}

fn mutation_events(
    workspaces: &WorkspaceSet,
    prev_workspace: u32,
    prev_focused: Option<TileId>,
    commits: &[(TileId, u32, PixelRect)],
) -> Vec<IpcEvent> {
    let mut events = Vec::new();
    let active_workspace = workspaces.active_workspace();
    if !commits.is_empty() || active_workspace != prev_workspace {
        events.push(IpcEvent::WorkspaceChanged {
            active: active_workspace,
        });
    }
    let focused = workspaces.focused_window();
    if focused != prev_focused || active_workspace != prev_workspace {
        let app_id = focused
            .and_then(|id| workspaces.window_app_id(id))
            .map(str::to_string);
        events.push(IpcEvent::FocusChanged {
            window_id: focused.map(|id| id.0),
            app_id,
        });
    }
    events
}

fn flush_outbound(stream: &mut UnixStream, out_buf: &mut VecDeque<u8>) -> bool {
    while !out_buf.is_empty() {
        let (front, back) = out_buf.as_slices();
        let slice = if !front.is_empty() { front } else { back };
        match stream.write(slice) {
            Ok(0) => return false,
            Ok(n) => {
                out_buf.drain(..n);
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
    true
}

fn enqueue_json_line<T: Serialize>(
    stream: &mut UnixStream,
    out_buf: &mut VecDeque<u8>,
    value: &T,
) -> bool {
    if !flush_outbound(stream, out_buf) {
        return false;
    }
    let Ok(mut encoded) = serde_json::to_vec(value) else {
        return false;
    };
    encoded.push(b'\n');
    if out_buf.len().saturating_add(encoded.len()) > MAX_IPC_WRITE_BUF_BYTES {
        return false;
    }
    out_buf.extend(encoded);
    flush_outbound(stream, out_buf)
}

fn bridge_error_response(err: BridgeError) -> IpcResponse {
    let code = match &err {
        BridgeError::WindowFullscreen(_) => "window_fullscreen",
        _ => "layout_error",
    };
    IpcResponse::Error {
        version: IPC_PROTOCOL_VERSION,
        code: code.to_string(),
        message: err.to_string(),
    }
}

#[cfg(test)]
fn write_json_line<T: Serialize>(stream: &mut UnixStream, value: &T) -> io::Result<()> {
    let mut encoded = serde_json::to_vec(value)
        .map_err(|err| io::Error::new(ErrorKind::InvalidData, err.to_string()))?;
    encoded.push(b'\n');
    stream.write_all(&encoded)?;
    stream.flush()
}

/// Sends a single synchronous [`IpcRequest`] over `socket_path` and reads one [`IpcResponse`].
pub fn send_ipc_request(socket_path: &Path, request: &IpcRequest) -> Result<IpcResponse, IpcError> {
    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let mut payload = serde_json::to_vec(request)?;
    if payload.len() > MAX_IPC_LINE_BYTES {
        return Err(IpcError::FrameTooLarge);
    }
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let n = reader.read_line(&mut line)?;
    if n == 0 {
        return Err(IpcError::Io(io::Error::new(
            ErrorKind::UnexpectedEof,
            "IPC server closed connection before responding",
        )));
    }
    if line.len() > MAX_IPC_LINE_BYTES + 1 {
        return Err(IpcError::FrameTooLarge);
    }
    Ok(serde_json::from_str(&line)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tycho-compositor-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("failed to create temp test directory");
        dir
    }

    #[test]
    fn ipc_unix_socket_roundtrip_and_guards() {
        let dir = unique_temp_dir("ipc-roundtrip");
        let sock_path = dir.join("tycho-compositor.sock");

        // Regular files must never be unlinked by IpcServer::bind.
        let regular_file = dir.join("not-a-socket.txt");
        fs::write(&regular_file, b"keep-me").expect("failed to create regular file");
        assert!(matches!(
            IpcServer::bind(&regular_file),
            Err(IpcError::NotASocket(_))
        ));
        assert!(regular_file.exists());

        let mut server = IpcServer::bind(&sock_path).expect("failed to bind IpcServer");
        let mode = fs::symlink_metadata(&sock_path)
            .expect("failed to stat socket")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "socket permissions must be 0o600");

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let server_handle = thread::spawn(move || {
            let mut workspaces = WorkspaceSet::default();
            while !stop_bg.load(Ordering::Relaxed) {
                server
                    .poll_once(&mut workspaces)
                    .expect("server poll_once failed");
                thread::sleep(Duration::from_millis(2));
            }
        });

        // 1. Ping -> Ok(Pong)
        let ping_resp = send_ipc_request(
            &sock_path,
            &IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: IpcCommand::Ping,
            },
        )
        .expect("Ping request failed");
        assert_eq!(
            ping_resp,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Pong,
            }
        );

        // 2. GetWorkspaces -> Ok(Workspaces([1]))
        let ws_resp = send_ipc_request(
            &sock_path,
            &IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: IpcCommand::GetWorkspaces,
            },
        )
        .expect("GetWorkspaces request failed");
        assert_eq!(
            ws_resp,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Workspaces(vec![WorkspaceSummary {
                    index: 1,
                    active: true,
                    window_count: 0,
                    focused_window: None,
                }]),
            }
        );

        // 3. Unsupported protocol version -> Error("unsupported_version")
        let bad_ver = send_ipc_request(
            &sock_path,
            &IpcRequest {
                version: 99,
                command: IpcCommand::Ping,
            },
        )
        .expect("unsupported_version request failed");
        match bad_ver {
            IpcResponse::Error { version, code, .. } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(code, "unsupported_version");
            }
            other => panic!("expected unsupported_version error, got {other:?}"),
        }

        // 4. Oversized > 65536-byte line -> Error("frame_too_large") without panic.
        {
            let mut raw = UnixStream::connect(&sock_path).expect("raw connect failed");
            raw.set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set_read_timeout failed");
            raw.set_write_timeout(Some(Duration::from_secs(5)))
                .expect("set_write_timeout failed");
            let mut oversized = vec![b'a'; MAX_IPC_LINE_BYTES + 128];
            oversized.push(b'\n');
            let _ = raw.write_all(&oversized);
            let _ = raw.flush();

            let mut reader = BufReader::new(raw);
            let mut resp_line = String::new();
            reader
                .read_line(&mut resp_line)
                .expect("failed to read frame_too_large response");
            let parsed: IpcResponse =
                serde_json::from_str(&resp_line).expect("invalid JSON error response");
            match parsed {
                IpcResponse::Error { version, code, .. } => {
                    assert_eq!(version, IPC_PROTOCOL_VERSION);
                    assert_eq!(code, "frame_too_large");
                }
                other => panic!("expected frame_too_large error, got {other:?}"),
            }
        }

        // 5. SubscribeEvents -> receives WorkspaceChanged when another client switches workspace.
        let mut sub_stream = UnixStream::connect(&sock_path).expect("subscriber connect failed");
        sub_stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("set_read_timeout failed");
        write_json_line(
            &mut sub_stream,
            &IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: IpcCommand::SubscribeEvents,
            },
        )
        .expect("failed to send SubscribeEvents");

        let mut sub_reader = BufReader::new(sub_stream);
        let mut ack_line = String::new();
        sub_reader
            .read_line(&mut ack_line)
            .expect("failed to read subscribe ack");
        let ack: IpcResponse = serde_json::from_str(&ack_line).expect("invalid subscribe ack JSON");
        assert_eq!(
            ack,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Subscribed,
            }
        );

        let switch_resp = send_ipc_request(
            &sock_path,
            &IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: IpcCommand::SwitchWorkspace { index: 2 },
            },
        )
        .expect("SwitchWorkspace request failed");
        assert!(matches!(switch_resp, IpcResponse::Ok { .. }));

        let mut event_line = String::new();
        sub_reader
            .read_line(&mut event_line)
            .expect("failed to read WorkspaceChanged event");
        let event: IpcEvent = serde_json::from_str(&event_line).expect("invalid event JSON");
        assert_eq!(event, IpcEvent::WorkspaceChanged { active: 2 });

        stop.store(true, Ordering::Relaxed);
        server_handle.join().expect("server thread panicked");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ipc_exact_64k_frame_pipelined_cap_and_wouldblock_flush() {
        let dir = unique_temp_dir("ipc-framing-and-backpressure");
        let sock_path = dir.join("tycho-compositor.sock");
        let mut server = IpcServer::bind(&sock_path).expect("failed to bind IpcServer");
        let mut workspaces = WorkspaceSet::default();

        // 1. Exact 65_536-byte whitespace-padded Ping + '\n' -> Ok(Pong).
        {
            let ping_json = serde_json::to_vec(&IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: IpcCommand::Ping,
            })
            .expect("failed to serialize Ping");
            let mut exact = vec![b' '; MAX_IPC_LINE_BYTES - ping_json.len()];
            exact.extend_from_slice(&ping_json);
            assert_eq!(exact.len(), MAX_IPC_LINE_BYTES);
            exact.push(b'\n');

            let mut client = UnixStream::connect(&sock_path).expect("exact connect failed");
            client
                .set_nonblocking(true)
                .expect("set_nonblocking failed");
            let mut offset = 0;
            while offset < exact.len() {
                match client.write(&exact[offset..]) {
                    Ok(n) => offset += n,
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        server
                            .poll_once(&mut workspaces)
                            .expect("poll_once failed during exact write");
                    }
                    Err(err) => panic!("unexpected write error on exact 64k frame: {err}"),
                }
            }
            server
                .poll_once(&mut workspaces)
                .expect("poll_once failed after exact write");

            client
                .set_nonblocking(false)
                .expect("set_nonblocking(false) failed");
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set_read_timeout failed");
            let mut reader = BufReader::new(client);
            let mut line = String::new();
            reader
                .read_line(&mut line)
                .expect("failed to read exact 64k response");
            let resp: IpcResponse =
                serde_json::from_str(&line).expect("invalid JSON for exact 64k response");
            assert_eq!(
                resp,
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Pong,
                }
            );
        }

        // 2. Pipelined valid Ping\n + (MAX_IPC_LINE_BYTES + 64) non-newline bytes ->
        //    reads Pong, then frame_too_large, then EOF without unbounded buffer growth.
        {
            let mut payload = serde_json::to_vec(&IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: IpcCommand::Ping,
            })
            .expect("failed to serialize Ping");
            payload.push(b'\n');
            payload.extend(std::iter::repeat_n(b'x', MAX_IPC_LINE_BYTES + 64));

            let mut client = UnixStream::connect(&sock_path).expect("pipelined connect failed");
            client
                .set_nonblocking(true)
                .expect("set_nonblocking failed");
            let mut offset = 0;
            while offset < payload.len() {
                match client.write(&payload[offset..]) {
                    Ok(n) => offset += n,
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        server
                            .poll_once(&mut workspaces)
                            .expect("poll_once failed during pipelined write");
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            ErrorKind::BrokenPipe | ErrorKind::ConnectionReset
                        ) =>
                    {
                        break;
                    }
                    Err(err) => panic!("unexpected write error on pipelined payload: {err}"),
                }
                server
                    .poll_once(&mut workspaces)
                    .expect("poll_once failed during pipelined step");
            }
            server
                .poll_once(&mut workspaces)
                .expect("poll_once failed after pipelined payload");
            assert!(
                server.clients.is_empty(),
                "oversized pipelined client must be disconnected immediately"
            );

            client
                .set_nonblocking(false)
                .expect("set_nonblocking(false) failed");
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set_read_timeout failed");
            let mut reader = BufReader::new(client);

            let mut first_line = String::new();
            reader
                .read_line(&mut first_line)
                .expect("failed to read Pong response");
            let first_resp: IpcResponse =
                serde_json::from_str(&first_line).expect("invalid JSON for Pong response");
            assert_eq!(
                first_resp,
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Pong,
                }
            );

            let mut second_line = String::new();
            reader
                .read_line(&mut second_line)
                .expect("failed to read frame_too_large response");
            let second_resp: IpcResponse = serde_json::from_str(&second_line)
                .expect("invalid JSON for frame_too_large response");
            match second_resp {
                IpcResponse::Error { version, code, .. } => {
                    assert_eq!(version, IPC_PROTOCOL_VERSION);
                    assert_eq!(code, "frame_too_large");
                }
                other => panic!("expected frame_too_large error, got {other:?}"),
            }

            let mut eof_line = String::new();
            let eof_bytes = reader
                .read_line(&mut eof_line)
                .expect("failed to check EOF after frame_too_large");
            assert_eq!(eof_bytes, 0, "expected EOF after frame_too_large");
        }

        // 3. Saturate a non-blocking subscriber until WouldBlock, flush via poll_once,
        //    and verify IPC ResizeActive & SwitchWorkspace emit WorkspaceChanged + FocusChanged.
        {
            let mut sub = UnixStream::connect(&sock_path).expect("subscriber connect failed");
            sub.set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set_read_timeout failed");
            write_json_line(
                &mut sub,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::SubscribeEvents,
                },
            )
            .expect("failed to send SubscribeEvents");
            server
                .poll_once(&mut workspaces)
                .expect("poll_once failed for SubscribeEvents");

            let mut sub_reader = BufReader::new(sub);
            let mut ack_line = String::new();
            sub_reader
                .read_line(&mut ack_line)
                .expect("failed to read Subscribed ack");
            let ack: IpcResponse =
                serde_json::from_str(&ack_line).expect("invalid Subscribed ack JSON");
            assert_eq!(
                ack,
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Subscribed,
                }
            );
            let mut sub = sub_reader.into_inner();
            sub.set_nonblocking(true)
                .expect("failed to set subscriber nonblocking");

            let mut total_broadcast = 0usize;
            while server
                .subscribers
                .first()
                .is_some_and(|s| s.write_buf.is_empty())
            {
                server.broadcast_event(&IpcEvent::OutputsChanged);
                total_broadcast += 1;
                assert!(
                    total_broadcast < 100_000,
                    "subscriber socket failed to trigger WouldBlock backpressure"
                );
            }
            for _ in 0..8 {
                server.broadcast_event(&IpcEvent::OutputsChanged);
                total_broadcast += 1;
            }
            assert_eq!(server.subscribers.len(), 1);
            assert!(
                !server.subscribers[0].write_buf.is_empty(),
                "expected queued outbound bytes after WouldBlock"
            );

            let mut raw_received = Vec::new();
            let mut read_buf = [0u8; 8192];
            for _ in 0..5000 {
                loop {
                    match sub.read(&mut read_buf) {
                        Ok(0) => panic!("subscriber unexpectedly reached EOF"),
                        Ok(n) => raw_received.extend_from_slice(&read_buf[..n]),
                        Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                        Err(err) => panic!("subscriber read error: {err}"),
                    }
                }
                server
                    .poll_once(&mut workspaces)
                    .expect("poll_once failed while flushing subscriber");
                let line_count = raw_received.iter().filter(|&&b| b == b'\n').count();
                if line_count == total_broadcast && server.subscribers[0].write_buf.is_empty() {
                    break;
                }
            }

            assert_eq!(
                server.subscribers.len(),
                1,
                "subscriber must remain alive after WouldBlock drain"
            );
            assert!(
                server.subscribers[0].write_buf.is_empty(),
                "subscriber write_buf must be fully flushed"
            );

            let text = String::from_utf8(raw_received).expect("non-UTF8 subscriber payload");
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines.len(), total_broadcast);
            for line in lines {
                let ev: IpcEvent =
                    serde_json::from_str(line).expect("corrupted/truncated IpcEvent JSON");
                assert_eq!(ev, IpcEvent::OutputsChanged);
            }

            // Verify IPC ResizeActive and SwitchWorkspace emit WorkspaceChanged and FocusChanged.
            workspaces.map_window(TileId(1), "org.example.Terminal", None);

            let mut cmd_client = UnixStream::connect(&sock_path).expect("cmd connect failed");
            cmd_client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set_read_timeout failed");
            write_json_line(
                &mut cmd_client,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::ResizeActive {
                        edge: Edge::Right,
                        direction: Direction::Right,
                    },
                },
            )
            .expect("failed to send ResizeActive");
            let resize_events = server
                .poll_once(&mut workspaces)
                .expect("poll_once failed for ResizeActive");
            assert_eq!(
                resize_events,
                vec![IpcEvent::WorkspaceChanged { active: 1 }]
            );

            let mut cmd_reader = BufReader::new(cmd_client);
            let mut resize_resp_line = String::new();
            cmd_reader
                .read_line(&mut resize_resp_line)
                .expect("failed to read ResizeActive response");
            assert!(matches!(
                serde_json::from_str::<IpcResponse>(&resize_resp_line)
                    .expect("invalid ResizeActive response JSON"),
                IpcResponse::Ok {
                    payload: IpcPayload::GeometryCommits(_),
                    ..
                }
            ));

            let mut cmd_client = cmd_reader.into_inner();
            write_json_line(
                &mut cmd_client,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::SwitchWorkspace { index: 2 },
                },
            )
            .expect("failed to send SwitchWorkspace");
            let switch_events = server
                .poll_once(&mut workspaces)
                .expect("poll_once failed for SwitchWorkspace");
            assert_eq!(
                switch_events,
                vec![
                    IpcEvent::WorkspaceChanged { active: 2 },
                    IpcEvent::FocusChanged {
                        window_id: None,
                        app_id: None,
                    },
                ]
            );

            sub.set_nonblocking(false)
                .expect("failed to set subscriber blocking");
            sub.set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set_read_timeout failed");
            let mut sub_reader = BufReader::new(sub);
            let mut received_mutation_events = Vec::new();
            for _ in 0..3 {
                let mut ev_line = String::new();
                sub_reader
                    .read_line(&mut ev_line)
                    .expect("failed to read mutation IpcEvent");
                let ev: IpcEvent =
                    serde_json::from_str(&ev_line).expect("invalid mutation IpcEvent JSON");
                received_mutation_events.push(ev);
            }
            assert_eq!(
                received_mutation_events,
                vec![
                    IpcEvent::WorkspaceChanged { active: 1 },
                    IpcEvent::WorkspaceChanged { active: 2 },
                    IpcEvent::FocusChanged {
                        window_id: None,
                        app_id: None,
                    },
                ]
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ipc_get_state_reports_wayland_display_and_defaults_none() {
        let dir = unique_temp_dir("ipc-wayland-display");
        let sock_path = dir.join("tycho-compositor.sock");

        let mut server = IpcServer::bind(&sock_path).expect("failed to bind IpcServer");
        assert_eq!(server.wayland_display(), None);

        let mut workspaces = WorkspaceSet::default();

        // 1. Before set_wayland_display, GetState reports wayland_display == None.
        let req_path = sock_path.clone();
        let client = thread::spawn(move || {
            send_ipc_request(
                &req_path,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::GetState,
                },
            )
        });
        while !client.is_finished() {
            server
                .poll_once(&mut workspaces)
                .expect("poll_once failed before set_wayland_display");
            thread::sleep(Duration::from_millis(2));
        }
        let resp = client
            .join()
            .expect("client thread panicked")
            .expect("GetState request failed");
        match resp {
            IpcResponse::Ok {
                version,
                payload: IpcPayload::State(snapshot),
            } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(snapshot.wayland_display, None);
            }
            other => panic!("expected Ok(State), got {other:?}"),
        }

        // 2. After set_wayland_display("wayland-7"), GetState reports Some("wayland-7").
        server.set_wayland_display("wayland-7");
        assert_eq!(server.wayland_display(), Some("wayland-7"));

        let req_path = sock_path.clone();
        let client = thread::spawn(move || {
            send_ipc_request(
                &req_path,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::GetState,
                },
            )
        });
        while !client.is_finished() {
            server
                .poll_once(&mut workspaces)
                .expect("poll_once failed after set_wayland_display");
            thread::sleep(Duration::from_millis(2));
        }
        let resp = client
            .join()
            .expect("client thread panicked")
            .expect("GetState request failed");
        match resp {
            IpcResponse::Ok {
                version,
                payload: IpcPayload::State(snapshot),
            } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(snapshot.wayland_display.as_deref(), Some("wayland-7"));
            }
            other => panic!("expected Ok(State), got {other:?}"),
        }

        // 3. Legacy JSON omitting wayland_display deserializes cleanly with None.
        let legacy_json = r#"{
            "active_workspace": 1,
            "workspace_count": 1,
            "focused_window": null,
            "focused_app_id": null,
            "output_width": 1920,
            "output_height": 1080,
            "caps_lock": false,
            "num_lock": false,
            "locked": false
        }"#;
        let legacy_snapshot: CompositorStateSnapshot =
            serde_json::from_str(legacy_json).expect("legacy snapshot JSON should deserialize");
        assert_eq!(legacy_snapshot.wayland_display, None);

        drop(server);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ipc_set_output_vrr_and_tearing_updates_get_outputs_and_broadcasts_event() {
        let dir = unique_temp_dir("ipc-vrr-tearing");
        let sock_path = dir.join("tycho-compositor.sock");

        let mut server = IpcServer::bind(&sock_path).expect("failed to bind IpcServer");
        let mut workspaces = WorkspaceSet::default();

        server.sync_output_hardware_state("DP-1", VrrSupportState::Supported, true, true, false);
        assert_eq!(server.output_display_state().name, "DP-1");
        assert_eq!(server.output_display_state().vrr_mode, VrrMode::Off);
        assert!(!server.output_display_state().allow_tearing);

        // Connect an event subscriber.
        let mut sub_stream = UnixStream::connect(&sock_path).expect("subscriber connect failed");
        sub_stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("set_read_timeout failed");
        write_json_line(
            &mut sub_stream,
            &IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: IpcCommand::SubscribeEvents,
            },
        )
        .expect("failed to send SubscribeEvents");
        server
            .poll_once(&mut workspaces)
            .expect("poll_once failed for SubscribeEvents");

        let mut sub_reader = BufReader::new(sub_stream);
        let mut ack_line = String::new();
        sub_reader
            .read_line(&mut ack_line)
            .expect("failed to read Subscribed ack");
        assert_eq!(
            serde_json::from_str::<IpcResponse>(&ack_line).expect("invalid Subscribed ack JSON"),
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Subscribed,
            }
        );

        let send_and_poll = |server: &mut IpcServer,
                             workspaces: &mut WorkspaceSet,
                             command: IpcCommand|
         -> IpcResponse {
            let mut client = UnixStream::connect(&sock_path).expect("client connect failed");
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set_read_timeout failed");
            write_json_line(
                &mut client,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command,
                },
            )
            .expect("failed to write request");
            server
                .poll_once(workspaces)
                .expect("poll_once failed for client request");
            let mut reader = BufReader::new(client);
            let mut line = String::new();
            reader
                .read_line(&mut line)
                .expect("failed to read response");
            serde_json::from_str(&line).expect("invalid response JSON")
        };

        // 1. SetOutputVrr { output: None, mode: FullscreenOnly } -> Ack + OutputsChanged.
        let resp = send_and_poll(
            &mut server,
            &mut workspaces,
            IpcCommand::SetOutputVrr {
                output: None,
                mode: VrrMode::FullscreenOnly,
            },
        );
        assert_eq!(
            resp,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            }
        );
        let mut ev_line = String::new();
        sub_reader
            .read_line(&mut ev_line)
            .expect("failed to read OutputsChanged for VRR");
        assert_eq!(
            serde_json::from_str::<IpcEvent>(&ev_line).expect("invalid VRR event JSON"),
            IpcEvent::OutputsChanged
        );

        // 2. SetOutputTearing { output: Some("DP-1"), allow_tearing: true } -> Ack + OutputsChanged.
        let resp = send_and_poll(
            &mut server,
            &mut workspaces,
            IpcCommand::SetOutputTearing {
                output: Some("DP-1".to_string()),
                allow_tearing: true,
            },
        );
        assert_eq!(
            resp,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            }
        );
        ev_line.clear();
        sub_reader
            .read_line(&mut ev_line)
            .expect("failed to read OutputsChanged for tearing");
        assert_eq!(
            serde_json::from_str::<IpcEvent>(&ev_line).expect("invalid tearing event JSON"),
            IpcEvent::OutputsChanged
        );

        // 3. GetOutputs reflects updated policy + hardware state.
        let outputs_resp = send_and_poll(&mut server, &mut workspaces, IpcCommand::GetOutputs);
        match outputs_resp {
            IpcResponse::Ok {
                version,
                payload: IpcPayload::Outputs(outputs),
            } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(outputs.len(), 1);
                let out = &outputs[0];
                assert_eq!(out.name, "DP-1");
                assert_eq!(out.vrr_mode, VrrMode::FullscreenOnly);
                assert_eq!(out.vrr_support, VrrSupportState::Supported);
                assert!(out.vrr_enabled);
                assert!(out.allow_tearing);
                assert!(out.tearing_supported);
                assert!(!out.tearing_active);
            }
            other => panic!("expected Ok(Outputs), got {other:?}"),
        }

        // 4. Unknown connector -> output_not_found.
        let unknown_vrr = send_and_poll(
            &mut server,
            &mut workspaces,
            IpcCommand::SetOutputVrr {
                output: Some("HDMI-A-9".to_string()),
                mode: VrrMode::On,
            },
        );
        match unknown_vrr {
            IpcResponse::Error { version, code, .. } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(code, "output_not_found");
            }
            other => panic!("expected output_not_found error, got {other:?}"),
        }

        let unknown_tearing = send_and_poll(
            &mut server,
            &mut workspaces,
            IpcCommand::SetOutputTearing {
                output: Some("HDMI-A-9".to_string()),
                allow_tearing: false,
            },
        );
        match unknown_tearing {
            IpcResponse::Error { version, code, .. } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(code, "output_not_found");
            }
            other => panic!("expected output_not_found error, got {other:?}"),
        }

        // 5. Session-locked gating rejects both SetOutputVrr and SetOutputTearing.
        server.sync_runtime_flags(false, false, true);
        let locked_vrr = send_and_poll(
            &mut server,
            &mut workspaces,
            IpcCommand::SetOutputVrr {
                output: None,
                mode: VrrMode::Off,
            },
        );
        match locked_vrr {
            IpcResponse::Error { version, code, .. } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(code, "session_locked");
            }
            other => panic!("expected session_locked error for SetOutputVrr, got {other:?}"),
        }

        let locked_tearing = send_and_poll(
            &mut server,
            &mut workspaces,
            IpcCommand::SetOutputTearing {
                output: Some("primary".to_string()),
                allow_tearing: false,
            },
        );
        match locked_tearing {
            IpcResponse::Error { version, code, .. } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(code, "session_locked");
            }
            other => panic!("expected session_locked error for SetOutputTearing, got {other:?}"),
        }

        // 6. Legacy OutputInfo JSON omitting VRR/tearing fields deserializes with defaults.
        let legacy_json = r#"{
            "name": "primary",
            "width": 1920,
            "height": 1080,
            "usable_area": { "x": 0, "y": 32, "width": 1920, "height": 1048 }
        }"#;
        let legacy_output: OutputInfo =
            serde_json::from_str(legacy_json).expect("legacy OutputInfo JSON should deserialize");
        assert_eq!(legacy_output.vrr_mode, VrrMode::Off);
        assert_eq!(legacy_output.vrr_support, VrrSupportState::NotSupported);
        assert!(!legacy_output.vrr_enabled);
        assert!(!legacy_output.allow_tearing);
        assert!(!legacy_output.tearing_supported);
        assert!(!legacy_output.tearing_active);

        drop(server);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pipelined_command_after_deferred_reload_drains_on_would_block() {
        let dir = unique_temp_dir("ipc-pipelined-deferred-reload");
        let sock_path = dir.join("compositor.sock");
        let mut server = IpcServer::bind(&sock_path).expect("bind IpcServer");
        let mut workspaces = WorkspaceSet::new(
            1920,
            1080,
            crate::layout_bridge::OverflowPolicy::NextWorkspace,
            Vec::new(),
        );

        let mut client = UnixStream::connect(&sock_path).expect("connect client");
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("set read timeout");

        let pipelined = "{\"version\":1,\"command\":{\"ReloadInputConfig\":{\"path\":null}}}\n{\"version\":1,\"command\":\"Ping\"}\n";
        client
            .write_all(pipelined.as_bytes())
            .expect("write pipelined commands");
        client.flush().expect("flush client");

        let _ = server
            .poll_once_deferred_reload(&mut workspaces)
            .expect("first poll should defer ReloadInputConfig");
        let pending = server.take_pending_input_reloads();
        assert_eq!(pending.len(), 1, "expected exactly one deferred reload");
        let (client_id, path) = &pending[0];
        assert_eq!(*path, None);

        server.complete_deferred_response(
            *client_id,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            },
        );

        // Second poll with zero additional client writes must drain buffered Ping on WouldBlock.
        let _ = server
            .poll_once_deferred_reload(&mut workspaces)
            .expect("second poll should drain buffered Ping");

        let mut reader = BufReader::new(client);
        let mut line1 = String::new();
        reader.read_line(&mut line1).expect("read Ack response");
        let resp1: IpcResponse = serde_json::from_str(&line1).expect("parse Ack response");
        assert_eq!(
            resp1,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            }
        );

        let mut line2 = String::new();
        reader.read_line(&mut line2).expect("read Pong response");
        let resp2: IpcResponse = serde_json::from_str(&line2).expect("parse Pong response");
        assert_eq!(
            resp2,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Pong,
            }
        );

        assert!(
            !server.has_active_clients(),
            "client.buf and write_buf must be empty after draining pipelined command"
        );

        drop(server);
        let _ = fs::remove_dir_all(&dir);
    }
}
