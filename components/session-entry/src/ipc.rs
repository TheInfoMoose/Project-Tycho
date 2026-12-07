use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current version of the `TYCHO_COMPOSITOR_SOCK` newline-delimited JSON protocol.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// Maximum permitted length (in bytes) for a single newline-delimited IPC frame.
pub const MAX_IPC_LINE_BYTES: usize = 65_536;

/// Environment variable pointing to the active `tycho-compositor` Unix socket.
pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";

const DEFAULT_IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Virtual-zone presets matching `tycho-tiler` / `tycho-compositor` JSON v1 wire format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZonePreset {
    Cockpit,
    TripleEqual,
    Dual16x9,
}

/// Commands issued by `tycho-session` to `tycho-compositor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpcCommand {
    Ping,
    GetState,
    SwitchWorkspace { index: u32 },
    ApplyZonePreset { preset: ZonePreset },
    ExitSession,
}

/// Versioned request envelope sent over `TYCHO_COMPOSITOR_SOCK`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcRequest {
    pub version: u32,
    pub command: IpcCommand,
}

/// Snapshot of compositor state returned by `IpcCommand::GetState`.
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IpcPayload {
    Pong,
    Ack,
    Subscribed,
    State(CompositorStateSnapshot),
    Workspaces(serde_json::Value),
    Outputs(serde_json::Value),
    GeometryCommits(serde_json::Value),
}

/// Versioned response envelope emitted by `tycho-compositor`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

/// Errors produced by the standalone compositor IPC client.
#[derive(Debug, Error)]
pub enum IpcClientError {
    #[error("IPC I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("IPC JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IPC frame exceeds maximum length of {MAX_IPC_LINE_BYTES} bytes")]
    FrameTooLarge,
    #[error("timed out waiting for compositor Wayland display readiness")]
    Timeout,
}

fn send_request_with_timeout(
    socket_path: &Path,
    command: IpcCommand,
    io_timeout: Duration,
) -> Result<IpcResponse, IpcClientError> {
    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_read_timeout(Some(io_timeout))?;
    stream.set_write_timeout(Some(io_timeout))?;

    let request = IpcRequest {
        version: IPC_PROTOCOL_VERSION,
        command,
    };
    let mut payload = serde_json::to_vec(&request)?;
    if payload.len() > MAX_IPC_LINE_BYTES {
        return Err(IpcClientError::FrameTooLarge);
    }
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()?;

    // Read at most MAX_IPC_LINE_BYTES + 2 bytes so an oversized/unterminated frame
    // cannot exhaust memory before we reject it.
    let mut reader = BufReader::new(stream.take((MAX_IPC_LINE_BYTES + 2) as u64));
    let mut line = String::new();
    let n = reader.read_line(&mut line)?;
    if n == 0 {
        return Err(IpcClientError::Io(io::Error::new(
            ErrorKind::UnexpectedEof,
            "IPC server closed connection before responding",
        )));
    }
    let has_newline = line.ends_with('\n');
    let frame = line.trim_end_matches(['\r', '\n']);
    if frame.len() > MAX_IPC_LINE_BYTES || (!has_newline && line.len() > MAX_IPC_LINE_BYTES) {
        return Err(IpcClientError::FrameTooLarge);
    }

    Ok(serde_json::from_str(frame)?)
}

/// Sends a single newline-delimited JSON v1 request to `socket_path` and parses the response.
pub fn send_request(
    socket_path: &Path,
    command: IpcCommand,
) -> Result<IpcResponse, IpcClientError> {
    send_request_with_timeout(socket_path, command, DEFAULT_IO_TIMEOUT)
}

/// Polls `IpcCommand::GetState` until `wayland_display` is reported as a non-empty string.
///
/// Returns `Err(IpcClientError::Timeout)` if `timeout` elapses before readiness is observed.
pub fn wait_for_compositor_ready(
    socket_path: &Path,
    timeout: Duration,
    poll_interval: Duration,
) -> Result<String, IpcClientError> {
    let deadline = Instant::now() + timeout;

    loop {
        let now = Instant::now();
        let remaining = deadline.saturating_duration_since(now);
        let io_timeout = remaining
            .min(DEFAULT_IO_TIMEOUT)
            .max(Duration::from_millis(1));

        if let Ok(IpcResponse::Ok {
            payload: IpcPayload::State(snapshot),
            ..
        }) = send_request_with_timeout(socket_path, IpcCommand::GetState, io_timeout)
        {
            if let Some(display) = snapshot.wayland_display {
                let trimmed = display.trim();
                if !trimmed.is_empty() {
                    return Ok(trimmed.to_string());
                }
            }
        }

        let after = Instant::now();
        if after >= deadline {
            return Err(IpcClientError::Timeout);
        }
        let sleep_dur = deadline.saturating_duration_since(after).min(poll_interval);
        if !sleep_dur.is_zero() {
            thread::sleep(sleep_dur);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tycho-session-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        dir
    }

    #[test]
    fn wait_for_compositor_ready_reads_wayland_display_over_unix_socket() {
        let temp_dir = unique_temp_dir("ipc-ready");
        let sock_path = temp_dir.join("compositor.sock");
        let missing_sock_path = temp_dir.join("never-appears.sock");

        let listener = UnixListener::bind(&sock_path).expect("failed to bind mock Unix socket");

        let server = thread::spawn(move || {
            for attempt in 0..2 {
                let (mut stream, _) = listener.accept().expect("failed to accept IPC client");
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream failed"));
                let mut line = String::new();
                reader
                    .read_line(&mut line)
                    .expect("failed to read IPC request");
                let req: IpcRequest =
                    serde_json::from_str(line.trim()).expect("invalid IpcRequest JSON");
                assert_eq!(req.version, IPC_PROTOCOL_VERSION);
                assert_eq!(req.command, IpcCommand::GetState);

                let wayland_display = if attempt == 0 {
                    None
                } else {
                    Some("wayland-4".to_string())
                };
                let resp = IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::State(CompositorStateSnapshot {
                        active_workspace: 1,
                        workspace_count: 9,
                        focused_window: None,
                        focused_app_id: None,
                        output_width: 5120,
                        output_height: 1440,
                        caps_lock: false,
                        num_lock: false,
                        locked: false,
                        wayland_display,
                    }),
                };
                let mut encoded = serde_json::to_vec(&resp).expect("serialize response failed");
                encoded.push(b'\n');
                stream.write_all(&encoded).expect("write response failed");
                stream.flush().expect("flush response failed");
            }
        });

        let display = wait_for_compositor_ready(
            &sock_path,
            Duration::from_secs(2),
            Duration::from_millis(10),
        )
        .expect("expected compositor readiness");
        assert_eq!(display, "wayland-4");

        server.join().expect("mock IPC server thread panicked");

        let err = wait_for_compositor_ready(
            &missing_sock_path,
            Duration::from_millis(40),
            Duration::from_millis(10),
        )
        .expect_err("expected timeout when socket never appears");
        assert!(matches!(err, IpcClientError::Timeout));

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
