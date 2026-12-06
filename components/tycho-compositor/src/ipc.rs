use std::fs::{self, Permissions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tycho_tiler::{Direction, Edge, PixelRect, TileId, ZonePreset};

use crate::layout_bridge::{BridgeError, WorkspaceSet};

/// Current version of the `TYCHO_COMPOSITOR_SOCK` newline-delimited JSON protocol.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// Environment variable pointing to the active `tycho-compositor` Unix socket.
pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";

/// Maximum permitted length (in bytes) for a single newline-delimited IPC frame.
pub const MAX_IPC_LINE_BYTES: usize = 65_536;

/// Versioned request envelope sent by IPC clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcRequest {
    pub version: u32,
    pub command: IpcCommand,
}

/// Commands accepted by [`IpcServer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpcCommand {
    Ping,
    GetState,
    GetWorkspaces,
    GetOutputs,
    SwitchWorkspace { index: u32 },
    ResizeActive { edge: Edge, direction: Direction },
    MoveActive { direction: Direction },
    EdgeJumpActive { direction: Direction },
    ToggleFloating,
    ToggleFullscreen,
    ApplyZonePreset { preset: ZonePreset },
    SubscribeEvents,
    ExitSession,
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
    stream: UnixStream,
    buf: Vec<u8>,
}

/// Non-blocking newline-delimited JSON Unix-socket IPC server (`TYCHO_COMPOSITOR_SOCK`).
pub struct IpcServer {
    socket_path: PathBuf,
    listener: UnixListener,
    clients: Vec<ClientConn>,
    subscribers: Vec<UnixStream>,
    exit_requested: bool,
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
            clients: Vec::new(),
            subscribers: Vec::new(),
            exit_requested: false,
        })
    }

    /// Returns the filesystem path of the bound Unix domain socket.
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Returns `true` if a client has issued [`IpcCommand::ExitSession`].
    pub const fn exit_requested(&self) -> bool {
        self.exit_requested
    }

    /// Accepts pending connections, processes complete client requests against `workspaces`,
    /// broadcasts any generated [`IpcEvent`]s to subscribers, and returns those events.
    pub fn poll_once(&mut self, workspaces: &mut WorkspaceSet) -> Result<Vec<IpcEvent>, IpcError> {
        self.accept_pending()?;

        let mut events = Vec::new();
        let clients = std::mem::take(&mut self.clients);
        let mut remaining_clients = Vec::with_capacity(clients.len());

        for mut client in clients {
            let mut keep = true;
            let mut promote_subscriber = false;
            let mut chunk = [0u8; 4096];

            loop {
                match client.stream.read(&mut chunk) {
                    Ok(0) => {
                        keep = false;
                        break;
                    }
                    Ok(n) => {
                        client.buf.extend_from_slice(&chunk[..n]);
                        if client.buf.len() > MAX_IPC_LINE_BYTES
                            && !client.buf[..MAX_IPC_LINE_BYTES].contains(&b'\n')
                        {
                            let resp = IpcResponse::Error {
                                version: IPC_PROTOCOL_VERSION,
                                code: "frame_too_large".to_string(),
                                message: format!(
                                    "IPC frame exceeds maximum allowed size of {MAX_IPC_LINE_BYTES} bytes"
                                ),
                            };
                            let _ = write_json_line(&mut client.stream, &resp);
                            keep = false;
                            break;
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {
                        keep = false;
                        break;
                    }
                }
            }

            if keep {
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
                        let resp = IpcResponse::Error {
                            version: IPC_PROTOCOL_VERSION,
                            code: "frame_too_large".to_string(),
                            message: format!(
                                "IPC frame exceeds maximum allowed size of {MAX_IPC_LINE_BYTES} bytes"
                            ),
                        };
                        let _ = write_json_line(&mut client.stream, &resp);
                        keep = false;
                        break;
                    }

                    let (response, maybe_event, subscribed) = self.handle_line(&line, workspaces);
                    if write_json_line(&mut client.stream, &response).is_err() {
                        keep = false;
                        break;
                    }
                    if let Some(ev) = maybe_event {
                        events.push(ev);
                    }
                    if subscribed {
                        promote_subscriber = true;
                        break;
                    }
                }
            }

            if promote_subscriber {
                self.subscribers.push(client.stream);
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
            .retain_mut(|stream| write_json_line(stream, event).is_ok());
    }

    fn accept_pending(&mut self) -> Result<(), IpcError> {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true)?;
                    self.clients.push(ClientConn {
                        stream,
                        buf: Vec::new(),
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
    ) -> (IpcResponse, Option<IpcEvent>, bool) {
        let request: IpcRequest = match serde_json::from_slice(line) {
            Ok(req) => req,
            Err(err) => {
                return (
                    IpcResponse::Error {
                        version: IPC_PROTOCOL_VERSION,
                        code: "invalid_request".to_string(),
                        message: err.to_string(),
                    },
                    None,
                    false,
                );
            }
        };

        if request.version != IPC_PROTOCOL_VERSION {
            return (
                IpcResponse::Error {
                    version: IPC_PROTOCOL_VERSION,
                    code: "unsupported_version".to_string(),
                    message: format!(
                        "unsupported IPC protocol version {} (expected {})",
                        request.version, IPC_PROTOCOL_VERSION
                    ),
                },
                None,
                false,
            );
        }

        match request.command {
            IpcCommand::Ping => (
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Pong,
                },
                None,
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
                };
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::State(snapshot),
                    },
                    None,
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
                    None,
                    false,
                )
            }
            IpcCommand::GetOutputs => {
                let (width, height) = workspaces.output_dimensions();
                let outputs = vec![OutputInfo {
                    name: "primary".to_string(),
                    width,
                    height,
                    usable_area: workspaces.usable_area(),
                }];
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Outputs(outputs),
                    },
                    None,
                    false,
                )
            }
            IpcCommand::SwitchWorkspace { index } => match workspaces.switch_workspace(index) {
                Ok(commits) => (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::GeometryCommits(commits),
                    },
                    Some(IpcEvent::WorkspaceChanged { active: index }),
                    false,
                ),
                Err(err) => (bridge_error_response(err), None, false),
            },
            IpcCommand::ResizeActive { edge, direction } => {
                match workspaces.resize_active(edge, direction) {
                    Ok(commits) => (
                        IpcResponse::Ok {
                            version: IPC_PROTOCOL_VERSION,
                            payload: IpcPayload::GeometryCommits(commits),
                        },
                        None,
                        false,
                    ),
                    Err(err) => (bridge_error_response(err), None, false),
                }
            }
            IpcCommand::MoveActive { direction } => match workspaces.move_active(direction) {
                Ok(commits) => (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::GeometryCommits(commits),
                    },
                    None,
                    false,
                ),
                Err(err) => (bridge_error_response(err), None, false),
            },
            IpcCommand::EdgeJumpActive { direction } => {
                match workspaces.edge_jump_active(direction) {
                    Ok(commits) => (
                        IpcResponse::Ok {
                            version: IPC_PROTOCOL_VERSION,
                            payload: IpcPayload::GeometryCommits(commits),
                        },
                        None,
                        false,
                    ),
                    Err(err) => (bridge_error_response(err), None, false),
                }
            }
            IpcCommand::ToggleFloating => match workspaces.toggle_floating_active() {
                Ok(commits) => (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::GeometryCommits(commits),
                    },
                    None,
                    false,
                ),
                Err(err) => (bridge_error_response(err), None, false),
            },
            IpcCommand::ToggleFullscreen => match workspaces.toggle_fullscreen_active() {
                Ok(commits) => (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::GeometryCommits(commits),
                    },
                    None,
                    false,
                ),
                Err(err) => (bridge_error_response(err), None, false),
            },
            IpcCommand::ApplyZonePreset { preset } => match workspaces.apply_zone_preset(preset) {
                Ok(commits) => (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::GeometryCommits(commits),
                    },
                    None,
                    false,
                ),
                Err(err) => (bridge_error_response(err), None, false),
            },
            IpcCommand::SubscribeEvents => (
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Subscribed,
                },
                None,
                true,
            ),
            IpcCommand::ExitSession => {
                self.exit_requested = true;
                (
                    IpcResponse::Ok {
                        version: IPC_PROTOCOL_VERSION,
                        payload: IpcPayload::Ack,
                    },
                    None,
                    false,
                )
            }
        }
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

fn bridge_error_response(err: BridgeError) -> IpcResponse {
    IpcResponse::Error {
        version: IPC_PROTOCOL_VERSION,
        code: "layout_error".to_string(),
        message: err.to_string(),
    }
}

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
}
