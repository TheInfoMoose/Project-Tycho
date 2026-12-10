use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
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
    GetWorkspaces,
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
    #[error("compositor exited before becoming ready: {0}")]
    CompositorExited(String),
    #[error("IPC socket path `{0}` is already in use or is not a Unix socket")]
    SocketInUse(PathBuf),
    #[error("IPC peer PID mismatch: expected {expected}, got {actual}")]
    PeerPidMismatch { expected: u32, actual: u32 },
}

/// Checks that `socket_path` is not currently held by a live listener or occupied by a
/// symlink/non-socket entry, without unlinking anything on disk.
///
/// Returns `Ok(())` if the path does not exist or is a stale Unix socket (`ConnectionRefused`).
pub fn ensure_socket_not_in_use(socket_path: &Path) -> Result<(), IpcClientError> {
    let meta = match fs::symlink_metadata(socket_path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(IpcClientError::Io(err)),
    };

    if !meta.file_type().is_socket() {
        return Err(IpcClientError::SocketInUse(socket_path.to_path_buf()));
    }

    match UnixStream::connect(socket_path) {
        Ok(_) => Err(IpcClientError::SocketInUse(socket_path.to_path_buf())),
        Err(err) if err.kind() == ErrorKind::ConnectionRefused => Ok(()),
        Err(err) => Err(IpcClientError::Io(err)),
    }
}

/// Parses the single-character Linux kernel process state from `/proc/{pid}/stat`.
///
/// Locates the last `')'` so process `comm` names containing spaces or nested parentheses
/// parse accurately, then trims leading ASCII whitespace and returns the state character.
pub(crate) fn parse_proc_stat_state(stat_contents: &str) -> Option<char> {
    let (_, after_comm) = stat_contents.rsplit_once(')')?;
    after_comm
        .trim_start_matches(|c: char| c.is_ascii_whitespace())
        .chars()
        .next()
}

#[cfg(any(target_os = "linux", test))]
fn evaluate_proc_stat_result(
    pid: u32,
    kill_eperm: bool,
    proc_stat: io::Result<String>,
    proc_self_exists: bool,
) -> Result<(), String> {
    if kill_eperm {
        return Ok(());
    }
    match proc_stat {
        Ok(contents) => {
            if let Some(state @ ('Z' | 'X')) = parse_proc_stat_state(&contents) {
                return Err(format!(
                    "process {pid} is no longer running (state {state})"
                ));
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            if proc_self_exists {
                return Err(format!("process {pid} is no longer running"));
            }
        }
        Err(_) => {}
    }
    Ok(())
}

/// Checks whether a process with the given `pid` is currently alive using `kill(pid, 0)`
/// and, on Linux, `/proc/{pid}/stat` to reject unreaped zombie (`'Z'`) or dead (`'X'`) processes.
///
/// Returns `Ok(())` if the process exists and is not zombie/dead (including when `EPERM`
/// indicates insufficient permissions to signal it), or `Err(...)` if `pid` is invalid
/// (`0`/overflow), no longer exists, or is in zombie/dead state.
pub fn is_process_alive(pid: u32) -> Result<(), String> {
    if pid == 0 {
        return Err("invalid PID 0".to_string());
    }
    let raw_pid =
        libc::pid_t::try_from(pid).map_err(|_| format!("invalid PID {pid}: out of pid_t range"))?;

    // SAFETY: `kill(pid, 0)` performs existence/permission checking only and sends no signal.
    let rc = unsafe { libc::kill(raw_pid, 0) };
    if rc != 0 {
        let err = io::Error::last_os_error();
        match err.raw_os_error() {
            Some(libc::EPERM) => return Ok(()),
            Some(libc::ESRCH) => return Err(format!("process {pid} is no longer running")),
            _ => return Err(format!("failed to inspect process {pid}: {err}")),
        }
    }

    #[cfg(target_os = "linux")]
    {
        evaluate_proc_stat_result(
            pid,
            false,
            fs::read_to_string(format!("/proc/{pid}/stat")),
            Path::new("/proc/self").exists(),
        )?;
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn peer_pid(stream: &UnixStream) -> Result<u32, IpcClientError> {
    use std::mem::size_of;
    use std::os::fd::AsRawFd;

    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = size_of::<libc::ucred>() as libc::socklen_t;

    // SAFETY: `cred` is a valid mutable `libc::ucred` buffer of size `len`, and `stream` owns a
    // valid open Unix domain socket file descriptor.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast::<libc::c_void>(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(IpcClientError::Io(io::Error::last_os_error()));
    }
    if len != size_of::<libc::ucred>() as libc::socklen_t || cred.pid <= 0 {
        return Err(IpcClientError::Io(io::Error::new(
            ErrorKind::InvalidData,
            format!("SO_PEERCRED returned invalid peer PID {}", cred.pid),
        )));
    }
    Ok(cred.pid as u32)
}

fn send_request_with_timeout_and_pid(
    socket_path: &Path,
    command: IpcCommand,
    io_timeout: Duration,
    expected_pid: Option<u32>,
) -> Result<IpcResponse, IpcClientError> {
    let mut stream = UnixStream::connect(socket_path)?;

    #[cfg(target_os = "linux")]
    if let Some(expected) = expected_pid {
        let actual = peer_pid(&stream)?;
        if actual != expected {
            return Err(IpcClientError::PeerPidMismatch { expected, actual });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = expected_pid;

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

fn send_request_with_timeout(
    socket_path: &Path,
    command: IpcCommand,
    io_timeout: Duration,
) -> Result<IpcResponse, IpcClientError> {
    send_request_with_timeout_and_pid(socket_path, command, io_timeout, None)
}

/// Sends a single newline-delimited JSON v1 request to `socket_path` and parses the response.
pub fn send_request(
    socket_path: &Path,
    command: IpcCommand,
) -> Result<IpcResponse, IpcClientError> {
    send_request_with_timeout(socket_path, command, DEFAULT_IO_TIMEOUT)
}

/// Polls `IpcCommand::GetState` until `wayland_display` is reported as a non-empty string,
/// optionally requiring the Unix socket peer PID (`SO_PEERCRED` on Linux) to match `expected_pid`.
///
/// Invokes `check_alive` before each poll attempt, after any peer-PID mismatch, and once more
/// after readiness is observed. Returns `Err(IpcClientError::CompositorExited(_))` immediately if
/// `check_alive` fails, or `Err(IpcClientError::Timeout)` if `timeout` elapses before readiness.
pub fn wait_for_compositor_ready_for_pid<F>(
    socket_path: &Path,
    expected_pid: Option<u32>,
    timeout: Duration,
    poll_interval: Duration,
    mut check_alive: F,
) -> Result<String, IpcClientError>
where
    F: FnMut() -> Result<(), String>,
{
    let deadline = Instant::now() + timeout;

    loop {
        if let Err(reason) = check_alive() {
            return Err(IpcClientError::CompositorExited(reason));
        }

        let now = Instant::now();
        let remaining = deadline.saturating_duration_since(now);
        let io_timeout = remaining
            .min(DEFAULT_IO_TIMEOUT)
            .max(Duration::from_millis(1));

        match send_request_with_timeout_and_pid(
            socket_path,
            IpcCommand::GetState,
            io_timeout,
            expected_pid,
        ) {
            Ok(IpcResponse::Ok {
                payload: IpcPayload::State(snapshot),
                ..
            }) => {
                if let Some(display) = snapshot.wayland_display {
                    let trimmed = display.trim();
                    if !trimmed.is_empty() {
                        if let Err(reason) = check_alive() {
                            return Err(IpcClientError::CompositorExited(reason));
                        }
                        return Ok(trimmed.to_string());
                    }
                }
            }
            Err(IpcClientError::PeerPidMismatch { .. }) => {
                if let Err(reason) = check_alive() {
                    return Err(IpcClientError::CompositorExited(reason));
                }
            }
            _ => {}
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

/// Polls `IpcCommand::GetState` until `wayland_display` is reported as a non-empty string,
/// invoking `check_alive` before each poll attempt and once more after readiness is observed.
///
/// Returns `Err(IpcClientError::CompositorExited(_))` immediately if `check_alive` fails, or
/// `Err(IpcClientError::Timeout)` if `timeout` elapses before readiness is observed.
pub fn wait_for_compositor_ready_while<F>(
    socket_path: &Path,
    timeout: Duration,
    poll_interval: Duration,
    check_alive: F,
) -> Result<String, IpcClientError>
where
    F: FnMut() -> Result<(), String>,
{
    wait_for_compositor_ready_for_pid(socket_path, None, timeout, poll_interval, check_alive)
}

/// Polls `IpcCommand::GetState` until `wayland_display` is reported as a non-empty string.
///
/// Returns `Err(IpcClientError::Timeout)` if `timeout` elapses before readiness is observed.
pub fn wait_for_compositor_ready(
    socket_path: &Path,
    timeout: Duration,
    poll_interval: Duration,
) -> Result<String, IpcClientError> {
    wait_for_compositor_ready_for_pid(socket_path, None, timeout, poll_interval, || Ok(()))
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

    #[test]
    fn wait_for_compositor_ready_while_aborts_immediately_when_process_exits() {
        let temp_dir = unique_temp_dir("ipc-exited");
        let missing_sock_path = temp_dir.join("missing.sock");

        let started = Instant::now();
        let err = wait_for_compositor_ready_while(
            &missing_sock_path,
            Duration::from_secs(10),
            Duration::from_millis(50),
            || Err("exited with status 1".to_string()),
        )
        .expect_err("expected immediate CompositorExited error");
        let elapsed = started.elapsed();

        assert!(
            elapsed < Duration::from_secs(1),
            "expected fast abort (<1s), took {elapsed:?}"
        );
        match err {
            IpcClientError::CompositorExited(msg) => {
                assert!(
                    msg.contains("exited with status 1"),
                    "unexpected exit message: {msg}"
                );
            }
            other => panic!("expected CompositorExited, got {other:?}"),
        }

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn wait_for_compositor_ready_while_rejects_preexisting_socket_when_child_died() {
        let temp_dir = unique_temp_dir("ipc-preexisting");
        let sock_path = temp_dir.join("compositor.sock");
        let listener = UnixListener::bind(&sock_path).expect("failed to bind mock Unix socket");

        let server = thread::spawn(move || {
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
                    wayland_display: Some("wayland-9".to_string()),
                }),
            };
            let mut encoded = serde_json::to_vec(&resp).expect("serialize response failed");
            encoded.push(b'\n');
            stream.write_all(&encoded).expect("write response failed");
            stream.flush().expect("flush response failed");
        });

        let mut checks = 0usize;
        let err = wait_for_compositor_ready_while(
            &sock_path,
            Duration::from_secs(2),
            Duration::from_millis(10),
            || {
                checks += 1;
                if checks == 1 {
                    Ok(())
                } else {
                    Err("exited with status 2".to_string())
                }
            },
        )
        .expect_err("expected post-ready liveness check to reject preexisting socket");

        assert_eq!(checks, 2);
        match err {
            IpcClientError::CompositorExited(msg) => {
                assert!(
                    msg.contains("exited with status 2"),
                    "unexpected exit message: {msg}"
                );
            }
            other => panic!("expected CompositorExited, got {other:?}"),
        }

        server.join().expect("mock IPC server thread panicked");
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn wait_for_compositor_ready_for_pid_rejects_foreign_peer_and_succeeds_for_matching_pid() {
        use std::process::Command;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;

        let temp_dir = unique_temp_dir("ipc-peercred");
        let sock_path = temp_dir.join("compositor.sock");
        let listener = UnixListener::bind(&sock_path).expect("failed to bind mock Unix socket");
        listener
            .set_nonblocking(true)
            .expect("failed to set nonblocking listener");

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let server = thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        let mut reader =
                            BufReader::new(stream.try_clone().expect("clone stream failed"));
                        let mut line = String::new();
                        let Ok(n) = reader.read_line(&mut line) else {
                            continue;
                        };
                        if n == 0 {
                            // Client dropped connection immediately on SO_PEERCRED mismatch.
                            continue;
                        }
                        let req: IpcRequest =
                            serde_json::from_str(line.trim()).expect("invalid IpcRequest JSON");
                        assert_eq!(req.version, IPC_PROTOCOL_VERSION);
                        assert_eq!(req.command, IpcCommand::GetState);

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
                                wayland_display: Some("wayland-4".to_string()),
                            }),
                        };
                        let mut encoded =
                            serde_json::to_vec(&resp).expect("serialize response failed");
                        encoded.push(b'\n');
                        let _ = stream.write_all(&encoded);
                        let _ = stream.flush();
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(err) => panic!("mock IPC server accept failed: {err}"),
                }
            }
        });

        // 1. Matching PID (this test process) succeeds and reads wayland-4.
        let display = wait_for_compositor_ready_for_pid(
            &sock_path,
            Some(std::process::id()),
            Duration::from_secs(2),
            Duration::from_millis(10),
            || Ok(()),
        )
        .expect("expected readiness to succeed for matching peer PID");
        assert_eq!(display, "wayland-4");

        // 2. Foreign expected PID (delayed-exit child) must NOT accept GetState from this process's
        //    listener; once the child exits, wait_for_compositor_ready_for_pid fails with
        //    CompositorExited in < 2s.
        let mut child = Command::new("sh")
            .args(["-c", "sleep 0.1; exit 1"])
            .spawn()
            .expect("failed to spawn delayed-exit child");
        let child_pid = child.id();

        let started = Instant::now();
        let err = wait_for_compositor_ready_for_pid(
            &sock_path,
            Some(child_pid),
            Duration::from_secs(5),
            Duration::from_millis(15),
            || match child.try_wait() {
                Ok(None) => Ok(()),
                Ok(Some(status)) => Err(format!("exited with status {status}")),
                Err(err) => Err(format!("failed to inspect child: {err}")),
            },
        )
        .expect_err("expected foreign peer listener to be rejected until child exited");
        let elapsed = started.elapsed();

        assert!(
            elapsed < Duration::from_secs(2),
            "expected failure in <2s, took {elapsed:?}"
        );
        assert!(
            matches!(err, IpcClientError::CompositorExited(_)),
            "expected CompositorExited, got {err:?}"
        );

        stop.store(true, Ordering::Relaxed);
        server.join().expect("mock IPC server thread panicked");
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn ensure_socket_not_in_use_handles_missing_stale_live_and_non_socket() {
        use std::os::unix::fs::symlink;

        let temp_dir = unique_temp_dir("ipc-socket-probe");

        // Missing path -> Ok(())
        let missing = temp_dir.join("missing.sock");
        ensure_socket_not_in_use(&missing).expect("missing socket path should be allowed");

        // Regular file -> SocketInUse without unlinking
        let reg_file = temp_dir.join("regular.sock");
        fs::write(&reg_file, "sentinel").expect("failed to write regular file");
        let reg_err = ensure_socket_not_in_use(&reg_file)
            .expect_err("regular file must be rejected as SocketInUse");
        assert!(matches!(reg_err, IpcClientError::SocketInUse(_)));
        assert!(reg_file.exists(), "regular file must not be unlinked");

        // Symlink -> SocketInUse without unlinking
        let sym_path = temp_dir.join("symlink.sock");
        symlink(&reg_file, &sym_path).expect("failed to create symlink");
        let sym_err = ensure_socket_not_in_use(&sym_path).expect_err("symlink must be rejected");
        assert!(matches!(sym_err, IpcClientError::SocketInUse(_)));
        assert!(
            fs::symlink_metadata(&sym_path)
                .expect("symlink metadata")
                .file_type()
                .is_symlink(),
            "symlink must not be unlinked"
        );

        // Live Unix socket -> SocketInUse without unlinking
        let live_path = temp_dir.join("live.sock");
        let listener = UnixListener::bind(&live_path).expect("failed to bind live socket");
        let live_err =
            ensure_socket_not_in_use(&live_path).expect_err("live socket must be rejected");
        assert!(matches!(live_err, IpcClientError::SocketInUse(_)));
        assert!(live_path.exists(), "live socket must not be unlinked");

        // Dropping listener leaves a stale socket -> Ok(())
        drop(listener);
        ensure_socket_not_in_use(&live_path).expect("stale socket should be allowed");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn is_process_alive_validates_self_zero_and_exited_child() {
        use std::process::Command;

        assert!(is_process_alive(std::process::id()).is_ok());
        assert!(is_process_alive(0).is_err());

        let mut child = Command::new("true").spawn().expect("failed to spawn true");
        let pid = child.id();
        let _ = child.wait();
        assert!(is_process_alive(pid).is_err());
    }

    #[test]
    fn parse_proc_stat_state_handles_spaces_and_parentheses_in_comm() {
        assert_eq!(
            parse_proc_stat_state("1234 (my (app) 1) Z 1000 1234"),
            Some('Z')
        );
        assert_eq!(parse_proc_stat_state("42 (tycho) S 1"), Some('S'));
        assert_eq!(parse_proc_stat_state("99 (dead) X 1"), Some('X'));
        assert_eq!(parse_proc_stat_state("malformed"), None);
    }

    #[test]
    fn is_process_alive_eperm_succeeds_under_hidepid2() {
        assert!(
            evaluate_proc_stat_result(4242, true, Err(io::Error::from(ErrorKind::NotFound)), true)
                .is_ok(),
            "EPERM must succeed even when /proc/<pid>/stat returns ENOENT under hidepid=2"
        );
        assert!(
            evaluate_proc_stat_result(4242, false, Ok("4242 (tycho) Z 1 4242".to_string()), true,)
                .is_err(),
            "zombie state 'Z' must still be rejected when kill_eperm is false"
        );
        assert!(
            evaluate_proc_stat_result(4242, false, Ok("4242 (tycho) X 1 4242".to_string()), true,)
                .is_err(),
            "dead state 'X' must still be rejected when kill_eperm is false"
        );
        assert!(
            evaluate_proc_stat_result(4242, false, Err(io::Error::from(ErrorKind::NotFound)), true)
                .is_err(),
            "missing /proc/<pid>/stat must still be rejected when /proc/self exists and kill_eperm is false"
        );
        assert!(
            evaluate_proc_stat_result(
                4242,
                false,
                Err(io::Error::from(ErrorKind::NotFound)),
                false,
            )
            .is_ok(),
            "missing /proc/<pid>/stat should succeed when /proc/self does not exist"
        );
        assert!(
            evaluate_proc_stat_result(4242, false, Ok("4242 (tycho) S 1 4242".to_string()), true,)
                .is_ok(),
            "running process state 'S' should succeed"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn is_process_alive_rejects_unreaped_zombie_child() {
        use std::process::Command;

        let mut child = Command::new("true").spawn().expect("failed to spawn true");
        let pid = child.id();
        let stat_path = format!("/proc/{pid}/stat");

        let wait_deadline = Instant::now() + Duration::from_secs(2);
        let mut entered_zombie = false;
        while Instant::now() < wait_deadline {
            if let Ok(contents) = fs::read_to_string(&stat_path) {
                if parse_proc_stat_state(&contents) == Some('Z') {
                    entered_zombie = true;
                    break;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            entered_zombie,
            "expected child pid {pid} to enter Linux zombie state 'Z'"
        );

        assert!(
            is_process_alive(pid).is_err(),
            "expected is_process_alive({pid}) to reject unreaped zombie child"
        );

        let temp_dir = unique_temp_dir("ipc-zombie-ready");
        let missing_sock = temp_dir.join("missing-compositor.sock");
        let start = Instant::now();
        let err = wait_for_compositor_ready_for_pid(
            &missing_sock,
            Some(pid),
            Duration::from_millis(1500),
            Duration::from_millis(20),
            || is_process_alive(pid),
        )
        .expect_err("expected CompositorExited for unreaped zombie child");
        let elapsed = start.elapsed();

        assert!(
            elapsed < Duration::from_millis(1000),
            "expected fast failure (<1000ms), took {elapsed:?}"
        );
        assert!(
            matches!(err, IpcClientError::CompositorExited(_)),
            "expected CompositorExited, got {err:?}"
        );

        let _ = child.wait();
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
