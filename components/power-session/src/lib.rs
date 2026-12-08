pub mod actions;
pub mod ui;

use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use actions::{
    parse_brightnessctl_machine_output, send_exit_session, ActionRunner, HardwareKey, PowerAction,
    PowerActionDescriptor, PowerDispatcher, PowerProfile, PowerProfileBackendKind,
    PowerProfileStatus, SystemActionRunner, IPC_PROTOCOL_VERSION, IPC_SOCKET_ENV,
    MAX_IPC_LINE_BYTES, POWER_PROFILE_CONTRACT_VERSION,
};

/// Current version of the `OsdEnvelope` JSON contract consumed by `osd`.
pub const OSD_EVENT_VERSION: u32 = 1;

const TOGGLE_IO_TIMEOUT: Duration = Duration::from_secs(2);
const TOGGLE_READ_TIMEOUT: Duration = Duration::from_millis(250);

/// Typed OSD payload emitted by hardware key handlers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OsdEvent {
    Volume { volume_pct: u16, muted: bool },
    MicMute { muted: bool },
    Brightness { brightness_pct: u16 },
    Media { action: String },
    CapsLock { active: bool },
    PowerProfile { profile: PowerProfile },
}

impl OsdEvent {
    /// Wraps this event in a versioned [`OsdEnvelope`].
    pub fn into_envelope(self) -> OsdEnvelope {
        OsdEnvelope::new(self)
    }
}

/// Versioned JSON envelope emitted to stdout for `osd` consumers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsdEnvelope {
    pub version: u32,
    pub event: OsdEvent,
}

impl OsdEnvelope {
    /// Creates a new versioned envelope using [`OSD_EVENT_VERSION`].
    pub fn new(event: OsdEvent) -> Self {
        Self {
            version: OSD_EVENT_VERSION,
            event,
        }
    }
}

/// Errors produced by `tycho-power-session` operations.
#[derive(Debug, Error)]
pub enum PowerError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML configuration error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("existing path `{0}` is not a Unix domain socket")]
    NotASocket(PathBuf),
    #[error("missing compositor IPC socket path (`{IPC_SOCKET_ENV}`)")]
    MissingCompositorSocket,
    #[error("slot `{0}` is not configured")]
    SlotUnconfigured(&'static str),
    #[error("configured command for `{0}` is empty")]
    EmptyCommand(&'static str),
    #[error("compositor IPC frame exceeds maximum length of {MAX_IPC_LINE_BYTES} bytes")]
    FrameTooLarge,
    #[error("compositor IPC error ({code}): {message}")]
    CompositorIpcError { code: String, message: String },
    #[error("failed to spawn `{program}`: {source}")]
    CommandSpawn {
        program: String,
        #[source]
        source: io::Error,
    },
    #[error("`{command}` exited with status {code:?}: {stderr}")]
    CommandFailed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("failed to parse external command output: {0}")]
    ParseOutput(String),
}

/// Configuration schema for `tycho-power-session`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PowerSessionConfig {
    pub lock_command: Vec<String>,
    pub full_power_menu_command: Option<Vec<String>>,
    pub audio_ctl_command: String,
    pub brightness_ctl_command: String,
    pub player_ctl_command: String,
    pub volume_step_pct: u16,
    pub volume_max_pct: u16,
    pub brightness_step_pct: u16,
    pub lid_close_action: PowerAction,
    pub power_profile_backend: PowerProfileBackendKind,
    pub power_profiles_ctl_command: String,
    pub platform_profile_sysfs_path: PathBuf,
    pub platform_profile_choices_sysfs_path: PathBuf,
}

impl Default for PowerSessionConfig {
    fn default() -> Self {
        Self {
            lock_command: vec!["swaylock".to_owned(), "-f".to_owned()],
            full_power_menu_command: None,
            audio_ctl_command: "tycho-audio-ctl".to_owned(),
            brightness_ctl_command: "brightnessctl".to_owned(),
            player_ctl_command: "playerctl".to_owned(),
            volume_step_pct: 5,
            volume_max_pct: 150,
            brightness_step_pct: 5,
            lid_close_action: PowerAction::Suspend,
            power_profile_backend: PowerProfileBackendKind::Auto,
            power_profiles_ctl_command: "powerprofilesctl".to_owned(),
            platform_profile_sysfs_path: PathBuf::from("/sys/firmware/acpi/platform_profile"),
            platform_profile_choices_sysfs_path: PathBuf::from(
                "/sys/firmware/acpi/platform_profile_choices",
            ),
        }
    }
}

impl PowerSessionConfig {
    /// Parses a TOML string into a [`PowerSessionConfig`].
    pub fn from_toml_str(input: &str) -> Result<Self, PowerError> {
        Ok(toml::from_str(input)?)
    }

    /// Reads and parses a TOML configuration file from disk.
    pub fn load_from_path(path: &Path) -> Result<Self, PowerError> {
        let content = fs::read_to_string(path)?;
        Self::from_toml_str(&content)
    }
}

/// RAII guard owning a hardened `0o600` single-instance toggle Unix domain socket.
pub struct ToggleGuard {
    socket_path: PathBuf,
    shutdown: Arc<AtomicBool>,
    listener_thread: Option<JoinHandle<()>>,
}

impl ToggleGuard {
    /// Returns the path of the owned toggle Unix domain socket.
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

impl Drop for ToggleGuard {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if UnixStream::connect(&self.socket_path).is_ok() {
            if let Some(handle) = self.listener_thread.take() {
                let _ = handle.join();
            }
        }
        if let Ok(meta) = fs::symlink_metadata(&self.socket_path) {
            if meta.file_type().is_socket() {
                let _ = fs::remove_file(&self.socket_path);
            }
        }
    }
}

/// Acquires a single-instance toggle socket at `socket_path` or signals the running instance.
///
/// - If an active listener already holds `socket_path`, writes `"toggle\n"` and returns `Ok(None)`.
/// - If `socket_path` exists and is a stale socket (`ConnectionRefused`), verifies via
///   `fs::symlink_metadata` that it is a Unix domain socket before unlinking and rebinding.
/// - Refuses to unlink regular files, directories, or symlinks (`Err(PowerError::NotASocket(_))`).
/// - Sets permissions `0o600` on the bound socket and spawns a listener thread invoking `on_toggle`.
pub fn acquire_or_toggle<F>(
    socket_path: &Path,
    on_toggle: F,
) -> Result<Option<ToggleGuard>, PowerError>
where
    F: Fn() + Send + 'static,
{
    match fs::symlink_metadata(socket_path) {
        Ok(meta) => {
            if !meta.file_type().is_socket() {
                return Err(PowerError::NotASocket(socket_path.to_path_buf()));
            }
            match UnixStream::connect(socket_path) {
                Ok(mut stream) => {
                    stream.set_write_timeout(Some(TOGGLE_IO_TIMEOUT))?;
                    stream.write_all(b"toggle\n")?;
                    stream.flush()?;
                    return Ok(None);
                }
                Err(err) if err.kind() == ErrorKind::ConnectionRefused => {
                    let refreshed = fs::symlink_metadata(socket_path)?;
                    if !refreshed.file_type().is_socket() {
                        return Err(PowerError::NotASocket(socket_path.to_path_buf()));
                    }
                    fs::remove_file(socket_path)?;
                }
                Err(err) => return Err(PowerError::Io(err)),
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(PowerError::Io(err)),
    }

    let listener = UnixListener::bind(socket_path)?;
    if let Err(err) = fs::set_permissions(socket_path, fs::Permissions::from_mode(0o600)) {
        let _ = fs::remove_file(socket_path);
        return Err(PowerError::Io(err));
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_flag = Arc::clone(&shutdown);
    let listener_thread = thread::spawn(move || {
        for incoming in listener.incoming() {
            if shutdown_flag.load(Ordering::SeqCst) {
                break;
            }
            match incoming {
                Ok(mut stream) => {
                    let _ = stream.set_read_timeout(Some(TOGGLE_READ_TIMEOUT));
                    let mut buf = [0u8; 64];
                    let _ = stream.read(&mut buf);
                    if shutdown_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    on_toggle();
                }
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });

    Ok(Some(ToggleGuard {
        socket_path: socket_path.to_path_buf(),
        shutdown,
        listener_thread: Some(listener_thread),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::mpsc;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tycho-power-session-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn toggle_socket_signals_running_instance_and_rejects_regular_files() {
        let dir = unique_temp_dir("toggle");
        let sock_path = dir.join("power-session.sock");

        let (tx, rx) = mpsc::channel();
        let guard = acquire_or_toggle(&sock_path, move || {
            let _ = tx.send(());
        })
        .expect("acquire toggle socket")
        .expect("first instance owns guard");

        let mode = fs::symlink_metadata(guard.socket_path())
            .expect("stat bound socket")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        let second = acquire_or_toggle(&sock_path, || {}).expect("toggle running instance");
        assert!(second.is_none());

        rx.recv_timeout(Duration::from_secs(2))
            .expect("first instance callback triggered by second call");

        drop(guard);
        assert!(!sock_path.exists());

        let regular_file = dir.join("not-a-socket.txt");
        fs::write(&regular_file, "preserve me").expect("write regular file");
        let err = acquire_or_toggle(&regular_file, || {})
            .err()
            .expect("regular file must be rejected");
        assert!(matches!(err, PowerError::NotASocket(ref p) if p == &regular_file));
        assert_eq!(
            fs::read_to_string(&regular_file).expect("regular file untouched"),
            "preserve me"
        );

        let link_path = dir.join("link-to-file.sock");
        symlink(&regular_file, &link_path).expect("create symlink");
        let link_err = acquire_or_toggle(&link_path, || {})
            .err()
            .expect("symlink must be rejected");
        assert!(matches!(link_err, PowerError::NotASocket(ref p) if p == &link_path));
        assert!(fs::symlink_metadata(&link_path).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_defaults_and_osd_envelope_round_trip() {
        let cfg = PowerSessionConfig::from_toml_str("").expect("empty TOML uses defaults");
        assert_eq!(cfg, PowerSessionConfig::default());
        assert_eq!(cfg.lock_command, vec!["swaylock", "-f"]);
        assert_eq!(cfg.full_power_menu_command, None);
        assert_eq!(cfg.lid_close_action, PowerAction::Suspend);

        let envelope = OsdEvent::Volume {
            volume_pct: 80,
            muted: false,
        }
        .into_envelope();
        let json = serde_json::to_string(&envelope).expect("serialize OsdEnvelope");
        assert!(json.contains("\"version\":1"));
        assert!(json.contains("\"kind\":\"volume\""));
        let decoded: OsdEnvelope = serde_json::from_str(&json).expect("deserialize OsdEnvelope");
        assert_eq!(decoded, envelope);

        let profile_envelope = OsdEvent::PowerProfile {
            profile: PowerProfile::PowerSaver,
        }
        .into_envelope();
        let profile_json =
            serde_json::to_string(&profile_envelope).expect("serialize PowerProfile OsdEnvelope");
        assert_eq!(
            profile_json,
            r#"{"version":1,"event":{"kind":"power_profile","profile":"power-saver"}}"#
        );
        let decoded_profile: OsdEnvelope =
            serde_json::from_str(&profile_json).expect("deserialize PowerProfile OsdEnvelope");
        assert_eq!(decoded_profile, profile_envelope);
    }
}
