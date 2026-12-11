pub mod rust_ui;
pub mod ui;

use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current version of the `OsdEnvelope` JSON contract emitted by `power-session`.
pub const OSD_EVENT_VERSION: u32 = 1;

/// Current version of the `TYCHO_COMPOSITOR_SOCK` newline-delimited JSON protocol.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// Environment variable pointing to the active `tycho-compositor` Unix domain socket.
pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";

/// Maximum permitted length (in bytes) for a single newline-delimited OSD JSON frame.
pub const MAX_OSD_LINE_BYTES: usize = 16_384;

/// Minimum OSD pill width in logical pixels.
pub const MIN_OSD_WIDTH_PX: i32 = 240;

/// Default auto-hide timeout in milliseconds.
pub const DEFAULT_HIDE_TIMEOUT_MS: u64 = 1500;

/// Minimum permitted auto-hide timeout in milliseconds.
pub const MIN_HIDE_TIMEOUT_MS: u64 = 250;

/// Default system-wide configuration file path for `tycho-osd`.
pub const DEFAULT_SYSTEM_CONFIG_PATH: &str = "/etc/tycho/osd.toml";

const SOCKET_IO_TIMEOUT: Duration = Duration::from_secs(2);

/// Errors produced by `tycho-osd` operations.
#[derive(Debug, Error)]
pub enum OsdError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML configuration error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("unsupported OSD envelope version {0} (expected {OSD_EVENT_VERSION})")]
    UnsupportedVersion(u32),
    #[error("OSD frame exceeds maximum length of {MAX_OSD_LINE_BYTES} bytes")]
    FrameTooLarge,
    #[error("existing path `{0}` is not a Unix domain socket")]
    NotASocket(PathBuf),
    #[error("OSD socket `{0}` is already in use by an active listener")]
    SocketInUse(PathBuf),
    #[error("validation error: {0}")]
    Validation(String),
}

/// Typed OSD payload wire-compatible with `power-session`'s `OsdEvent` schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OsdEvent {
    Volume { volume_pct: u16, muted: bool },
    MicMute { muted: bool },
    Brightness { brightness_pct: u16 },
    Media { action: String },
    CapsLock { active: bool },
    NumLock { active: bool },
    PowerProfile { profile: String },
}

impl OsdEvent {
    /// Wraps this event in a versioned [`OsdEnvelope`].
    #[must_use]
    pub fn into_envelope(self) -> OsdEnvelope {
        OsdEnvelope::new(self)
    }
}

/// Versioned JSON envelope consumed by `tycho-osd`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsdEnvelope {
    pub version: u32,
    pub event: OsdEvent,
}

impl OsdEnvelope {
    /// Creates a new versioned envelope using [`OSD_EVENT_VERSION`].
    #[must_use]
    pub fn new(event: OsdEvent) -> Self {
        Self {
            version: OSD_EVENT_VERSION,
            event,
        }
    }
}

/// Parses and validates a single newline-delimited `OsdEnvelope` JSON line.
///
/// Enforces [`MAX_OSD_LINE_BYTES`] and [`OSD_EVENT_VERSION`].
pub fn parse_osd_envelope_line(line: &str) -> Result<OsdEnvelope, OsdError> {
    if line.len() > MAX_OSD_LINE_BYTES {
        return Err(OsdError::FrameTooLarge);
    }

    let envelope: OsdEnvelope = serde_json::from_str(line.trim())?;
    if envelope.version != OSD_EVENT_VERSION {
        return Err(OsdError::UnsupportedVersion(envelope.version));
    }

    Ok(envelope)
}

#[derive(Debug, Deserialize)]
enum CompositorEventWire {
    ModifiersChanged {
        caps_lock: bool,
        #[serde(default)]
        num_lock: bool,
    },
}

/// Tracks `tycho-compositor` `IpcEvent::ModifiersChanged` events and emits Caps Lock OSD
/// envelopes only when `caps_lock` actually changes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CapsLockTracker {
    last_caps_lock: bool,
}

impl CapsLockTracker {
    /// Creates a tracker with initial `caps_lock = false`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            last_caps_lock: false,
        }
    }

    /// Creates a tracker seeded with a known initial `caps_lock` state.
    #[must_use]
    pub const fn with_initial(caps_lock: bool) -> Self {
        Self {
            last_caps_lock: caps_lock,
        }
    }

    /// Returns the last observed `caps_lock` state.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.last_caps_lock
    }

    /// Consumes a single JSON line from `tycho-compositor` IPC `SubscribeEvents`.
    ///
    /// Returns `Some(OsdEnvelope)` only when a `ModifiersChanged` event flips `caps_lock`.
    /// Ignores `num_lock`-only updates, unrelated IPC events, and malformed/oversized lines.
    pub fn handle_compositor_event_line(&mut self, line: &str) -> Option<OsdEnvelope> {
        if line.len() > MAX_OSD_LINE_BYTES {
            return None;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let parsed: CompositorEventWire = serde_json::from_str(trimmed).ok()?;
        let CompositorEventWire::ModifiersChanged { caps_lock, .. } = parsed;

        if caps_lock == self.last_caps_lock {
            return None;
        }

        self.last_caps_lock = caps_lock;
        Some(OsdEnvelope::new(OsdEvent::CapsLock { active: caps_lock }))
    }
}

/// Tracks `tycho-compositor` `IpcEvent::ModifiersChanged` events and emits Caps Lock and
/// Num Lock OSD envelopes strictly on state transitions.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ModifierLockTracker {
    caps_lock: bool,
    num_lock: bool,
}

impl ModifierLockTracker {
    /// Creates a tracker with initial `caps_lock = false` and `num_lock = false`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            caps_lock: false,
            num_lock: false,
        }
    }

    /// Creates a tracker seeded with known initial `caps_lock` and `num_lock` states.
    #[must_use]
    pub const fn with_initial(caps_lock: bool, num_lock: bool) -> Self {
        Self {
            caps_lock,
            num_lock,
        }
    }

    /// Returns the last observed `caps_lock` state.
    #[must_use]
    pub const fn caps_lock(&self) -> bool {
        self.caps_lock
    }

    /// Returns the last observed `num_lock` state.
    #[must_use]
    pub const fn num_lock(&self) -> bool {
        self.num_lock
    }

    /// Consumes a single JSON line from `tycho-compositor` IPC `SubscribeEvents`.
    ///
    /// Returns `CapsLock` and/or `NumLock` envelopes strictly on state transitions,
    /// ignoring unchanged states, unrelated IPC events, and oversized/malformed lines.
    pub fn handle_compositor_event_line(&mut self, line: &str) -> Vec<OsdEnvelope> {
        if line.len() > MAX_OSD_LINE_BYTES {
            return Vec::new();
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }

        let Ok(parsed) = serde_json::from_str::<CompositorEventWire>(trimmed) else {
            return Vec::new();
        };
        let CompositorEventWire::ModifiersChanged {
            caps_lock,
            num_lock,
        } = parsed;

        let mut envelopes = Vec::new();
        if caps_lock != self.caps_lock {
            self.caps_lock = caps_lock;
            envelopes.push(OsdEnvelope::new(OsdEvent::CapsLock { active: caps_lock }));
        }
        if num_lock != self.num_lock {
            self.num_lock = num_lock;
            envelopes.push(OsdEnvelope::new(OsdEvent::NumLock { active: num_lock }));
        }
        envelopes
    }
}

/// Configuration for `tycho-osd`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OsdConfig {
    pub hide_timeout_ms: u64,
    pub width_px: i32,
    pub margin_bottom_px: i32,
    pub subscribe_compositor_ipc: bool,
    pub socket_path: Option<PathBuf>,
}

impl Default for OsdConfig {
    fn default() -> Self {
        Self {
            hide_timeout_ms: DEFAULT_HIDE_TIMEOUT_MS,
            width_px: 260,
            margin_bottom_px: 64,
            subscribe_compositor_ipc: true,
            socket_path: None,
        }
    }
}

impl OsdConfig {
    /// Parses a TOML string into a validated [`OsdConfig`].
    pub fn from_toml_str(input: &str) -> Result<Self, OsdError> {
        let config: Self = toml::from_str(input)?;
        config.validate()?;
        Ok(config)
    }

    /// Reads and parses a TOML configuration file from disk.
    pub fn load_from_path(path: &Path) -> Result<Self, OsdError> {
        let content = fs::read_to_string(path)?;
        Self::from_toml_str(&content)
    }

    /// Validates configuration invariants.
    pub fn validate(&self) -> Result<(), OsdError> {
        if self.hide_timeout_ms < MIN_HIDE_TIMEOUT_MS {
            return Err(OsdError::Validation(format!(
                "hide_timeout_ms ({}) must be >= {MIN_HIDE_TIMEOUT_MS}",
                self.hide_timeout_ms
            )));
        }
        if self.width_px < MIN_OSD_WIDTH_PX {
            return Err(OsdError::Validation(format!(
                "width_px ({}) must be >= {MIN_OSD_WIDTH_PX}",
                self.width_px
            )));
        }
        if self.margin_bottom_px < 0 {
            return Err(OsdError::Validation(format!(
                "margin_bottom_px ({}) must be >= 0",
                self.margin_bottom_px
            )));
        }
        Ok(())
    }
}

fn default_user_config_path() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|val| !val.is_empty()) {
        return Some(PathBuf::from(xdg).join("tycho").join("osd.toml"));
    }
    env::var_os("HOME")
        .filter(|val| !val.is_empty())
        .map(|home| {
            PathBuf::from(home)
                .join(".config")
                .join("tycho")
                .join("osd.toml")
        })
}

/// Loads effective [`OsdConfig`] with deterministic path precedence:
/// `explicit > user_path > system_path > OsdConfig::default()`.
pub fn load_effective_osd_config_with_paths(
    explicit: Option<&Path>,
    user_path: Option<&Path>,
    system_path: &Path,
) -> Result<OsdConfig, OsdError> {
    if let Some(path) = explicit {
        return OsdConfig::load_from_path(path);
    }

    if let Some(path) = user_path {
        match OsdConfig::load_from_path(path) {
            Ok(cfg) => return Ok(cfg),
            Err(OsdError::Io(err)) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }

    match OsdConfig::load_from_path(system_path) {
        Ok(cfg) => Ok(cfg),
        Err(OsdError::Io(err)) if err.kind() == ErrorKind::NotFound => {
            let cfg = OsdConfig::default();
            cfg.validate()?;
            Ok(cfg)
        }
        Err(err) => Err(err),
    }
}

/// Loads effective [`OsdConfig`] using standard paths:
/// `explicit > ${XDG_CONFIG_HOME:-$HOME/.config}/tycho/osd.toml > /etc/tycho/osd.toml > OsdConfig::default()`.
pub fn load_effective_osd_config(explicit: Option<&Path>) -> Result<OsdConfig, OsdError> {
    let user_path = default_user_config_path();
    load_effective_osd_config_with_paths(
        explicit,
        user_path.as_deref(),
        Path::new(DEFAULT_SYSTEM_CONFIG_PATH),
    )
}

/// Deterministic auto-hide state machine for the active transient OSD event.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OsdDisplayState {
    active_event: Option<OsdEvent>,
    hide_deadline_ms: Option<u64>,
}

impl OsdDisplayState {
    /// Creates an empty, hidden OSD display state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active_event: None,
            hide_deadline_ms: None,
        }
    }

    /// Instantly replaces any active event and resets the hide deadline.
    pub fn apply_event(&mut self, event: OsdEvent, now_ms: u64, timeout_ms: u64) -> &OsdEvent {
        self.hide_deadline_ms = Some(now_ms.saturating_add(timeout_ms));
        self.active_event.insert(event)
    }

    /// Returns the currently displayed event, if any.
    #[must_use]
    pub fn active_event(&self) -> Option<&OsdEvent> {
        self.active_event.as_ref()
    }

    /// Returns the active hide deadline timestamp in milliseconds, if visible.
    #[must_use]
    pub const fn hide_deadline_ms(&self) -> Option<u64> {
        self.hide_deadline_ms
    }

    /// Clears the active event if `now_ms` has reached or passed the hide deadline.
    ///
    /// Returns `true` when an active event was expired and hidden.
    pub fn tick_expire(&mut self, now_ms: u64) -> bool {
        let expired = self.active_event.is_some()
            && self
                .hide_deadline_ms
                .is_some_and(|deadline| now_ms >= deadline);
        if expired {
            self.active_event = None;
            self.hide_deadline_ms = None;
        }
        expired
    }
}

/// Reads a single `\n`-terminated UTF-8 line from `reader` without exceeding `max_bytes`.
pub(crate) fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Option<String>, OsdError> {
    let mut buf = Vec::new();
    let mut overflowed = false;

    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if overflowed {
                return Err(OsdError::FrameTooLarge);
            }
            if buf.is_empty() {
                return Ok(None);
            }
            break;
        }

        if let Some(newline_pos) = available.iter().position(|&b| b == b'\n') {
            if !overflowed {
                let chunk = &available[..newline_pos];
                if buf.len().saturating_add(chunk.len()) > max_bytes {
                    overflowed = true;
                } else {
                    buf.extend_from_slice(chunk);
                }
            }
            reader.consume(newline_pos + 1);
            if overflowed {
                return Err(OsdError::FrameTooLarge);
            }
            break;
        }

        let len = available.len();
        if !overflowed {
            if buf.len().saturating_add(len) > max_bytes {
                overflowed = true;
                buf.clear();
            } else {
                buf.extend_from_slice(available);
            }
        }
        reader.consume(len);
    }

    if buf.last() == Some(&b'\r') {
        buf.pop();
    }

    let line = String::from_utf8(buf)
        .map_err(|err| OsdError::Validation(format!("invalid UTF-8 OSD line: {err}")))?;
    Ok(Some(line))
}

/// Hardened `0o600` Unix domain socket server accepting newline-delimited `OsdEnvelope` JSON.
pub struct OsdSocketServer {
    listener: UnixListener,
    socket_path: PathBuf,
}

impl OsdSocketServer {
    /// Binds a hardened `0o600` Unix domain socket at `socket_path`.
    ///
    /// - Refuses regular files, directories, and symlinks (`OsdError::NotASocket`).
    /// - Rejects an already-active listener (`OsdError::SocketInUse`).
    /// - Unlinks only stale sockets returning `ConnectionRefused` after re-checking
    ///   `symlink_metadata().file_type().is_socket()`.
    /// - Sets permissions `0o600` on the bound socket.
    pub fn bind(socket_path: &Path) -> Result<Self, OsdError> {
        match fs::symlink_metadata(socket_path) {
            Ok(meta) => {
                if !meta.file_type().is_socket() {
                    return Err(OsdError::NotASocket(socket_path.to_path_buf()));
                }
                match UnixStream::connect(socket_path) {
                    Ok(_) => return Err(OsdError::SocketInUse(socket_path.to_path_buf())),
                    Err(err) if err.kind() == ErrorKind::ConnectionRefused => {
                        let refreshed = fs::symlink_metadata(socket_path)?;
                        if !refreshed.file_type().is_socket() {
                            return Err(OsdError::NotASocket(socket_path.to_path_buf()));
                        }
                        fs::remove_file(socket_path)?;
                    }
                    Err(err) => return Err(OsdError::Io(err)),
                }
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(OsdError::Io(err)),
        }

        if let Some(parent) = socket_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }

        let listener = UnixListener::bind(socket_path)?;
        fs::set_permissions(socket_path, fs::Permissions::from_mode(0o600))?;

        Ok(Self {
            listener,
            socket_path: socket_path.to_path_buf(),
        })
    }

    /// Returns the filesystem path of the bound socket.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Accepts a single client connection and decodes one `OsdEnvelope` JSON line.
    pub fn accept_one_line(&self) -> Result<OsdEnvelope, OsdError> {
        let (stream, _) = self.listener.accept()?;
        stream.set_read_timeout(Some(SOCKET_IO_TIMEOUT))?;
        let mut reader = BufReader::new(stream);
        match read_bounded_line(&mut reader, MAX_OSD_LINE_BYTES)? {
            Some(line) => parse_osd_envelope_line(&line),
            None => Err(OsdError::Validation(
                "client closed connection without sending an OSD envelope".to_owned(),
            )),
        }
    }

    /// Spawns a background reader thread that accepts connections and forwards decoded
    /// [`OsdEnvelope`] frames to `on_envelope`.
    pub fn spawn_reader<F>(self, on_envelope: F) -> OsdSocketHandle
    where
        F: Fn(OsdEnvelope) + Send + 'static,
    {
        let socket_path = self.socket_path.clone();
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_thread = Arc::clone(&shutdown);

        let handle = thread::spawn(move || {
            for incoming in self.listener.incoming() {
                if shutdown_thread.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = incoming else {
                    continue;
                };
                let _ = stream.set_read_timeout(Some(SOCKET_IO_TIMEOUT));
                let mut reader = BufReader::new(stream);
                while let Ok(Some(line)) = read_bounded_line(&mut reader, MAX_OSD_LINE_BYTES) {
                    if line.trim().is_empty() {
                        continue;
                    }
                    if let Ok(envelope) = parse_osd_envelope_line(&line) {
                        on_envelope(envelope);
                    }
                }
            }
        });

        OsdSocketHandle {
            socket_path,
            shutdown,
            thread: Some(handle),
        }
    }
}

impl Drop for OsdSocketServer {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.socket_path) {
            if meta.file_type().is_socket() {
                let _ = fs::remove_file(&self.socket_path);
            }
        }
    }
}

/// RAII handle for a running background [`OsdSocketServer`] reader loop.
pub struct OsdSocketHandle {
    socket_path: PathBuf,
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl OsdSocketHandle {
    /// Returns the filesystem path of the active socket.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

impl Drop for OsdSocketHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.socket_path);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        if let Ok(meta) = fs::symlink_metadata(&self.socket_path) {
            if meta.file_type().is_socket() {
                let _ = fs::remove_file(&self.socket_path);
            }
        }
    }
}

/// Transmits a validated [`OsdEnvelope`] as a single JSON line to a running `tycho-osd` socket.
pub fn send_osd_envelope(socket_path: &Path, envelope: &OsdEnvelope) -> Result<(), OsdError> {
    if envelope.version != OSD_EVENT_VERSION {
        return Err(OsdError::UnsupportedVersion(envelope.version));
    }

    let mut payload = serde_json::to_string(envelope)?;
    if payload.len() > MAX_OSD_LINE_BYTES {
        return Err(OsdError::FrameTooLarge);
    }
    payload.push('\n');

    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_write_timeout(Some(SOCKET_IO_TIMEOUT))?;
    stream.write_all(payload.as_bytes())?;
    stream.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osd_envelope_wire_compat_caps_lock_dedup_and_expiry() {
        // 1. Exact power-session JSON wire compatibility (including power-saver and >100% volume).
        let profile_env = parse_osd_envelope_line(
            r#"{"version":1,"event":{"kind":"power_profile","profile":"power-saver"}}"#,
        )
        .expect("power_profile envelope must decode");
        assert_eq!(
            profile_env,
            OsdEnvelope::new(OsdEvent::PowerProfile {
                profile: "power-saver".to_owned(),
            })
        );

        let vol_env = parse_osd_envelope_line(
            r#"{"version":1,"event":{"kind":"volume","volume_pct":125,"muted":false}}"#,
        )
        .expect("volume envelope must decode");
        assert_eq!(
            vol_env,
            OsdEnvelope::new(OsdEvent::Volume {
                volume_pct: 125,
                muted: false,
            })
        );

        let mic_env =
            parse_osd_envelope_line(r#"{"version":1,"event":{"kind":"mic_mute","muted":true}}"#)
                .expect("mic_mute envelope must decode");
        assert_eq!(mic_env, OsdEnvelope::new(OsdEvent::MicMute { muted: true }));

        let bright_env = parse_osd_envelope_line(
            r#"{"version":1,"event":{"kind":"brightness","brightness_pct":80}}"#,
        )
        .expect("brightness envelope must decode");
        assert_eq!(
            bright_env,
            OsdEnvelope::new(OsdEvent::Brightness { brightness_pct: 80 })
        );

        let media_env = parse_osd_envelope_line(
            r#"{"version":1,"event":{"kind":"media","action":"play-pause"}}"#,
        )
        .expect("media envelope must decode");
        assert_eq!(
            media_env,
            OsdEnvelope::new(OsdEvent::Media {
                action: "play-pause".to_owned(),
            })
        );

        // 2. Reject unsupported version and oversized frames.
        let bad_ver =
            parse_osd_envelope_line(r#"{"version":2,"event":{"kind":"caps_lock","active":true}}"#);
        assert!(matches!(bad_ver, Err(OsdError::UnsupportedVersion(2))));

        let oversized = format!(
            r#"{{"version":1,"event":{{"kind":"media","action":"{}"}}}}"#,
            "x".repeat(MAX_OSD_LINE_BYTES + 32)
        );
        assert!(matches!(
            parse_osd_envelope_line(&oversized),
            Err(OsdError::FrameTooLarge)
        ));

        // 3. CapsLockTracker ignores num_lock-only changes and unrelated events, emits on transitions.
        let mut tracker = CapsLockTracker::new();
        assert_eq!(
            tracker.handle_compositor_event_line(r#"{"WorkspaceChanged":{"active":2}}"#),
            None
        );
        assert_eq!(
            tracker.handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":false,"num_lock":true}}"#
            ),
            None
        );
        assert_eq!(
            tracker.handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":true,"num_lock":true}}"#
            ),
            Some(OsdEnvelope::new(OsdEvent::CapsLock { active: true }))
        );
        // Flipping num_lock while caps_lock stays true emits nothing.
        assert_eq!(
            tracker.handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":true,"num_lock":false}}"#
            ),
            None
        );
        assert_eq!(
            tracker.handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":false,"num_lock":false}}"#
            ),
            Some(OsdEnvelope::new(OsdEvent::CapsLock { active: false }))
        );

        // 4. OsdDisplayState instant replacement, deadline reset, and auto-hide expiry.
        let mut state = OsdDisplayState::new();
        assert_eq!(state.active_event(), None);
        assert!(!state.tick_expire(100));

        state.apply_event(
            OsdEvent::Volume {
                volume_pct: 50,
                muted: false,
            },
            1_000,
            1_500,
        );
        assert_eq!(state.hide_deadline_ms(), Some(2_500));
        assert!(!state.tick_expire(2_499));

        // Instant replacement resets deadline to 2_000 + 1_500 = 3_500.
        state.apply_event(OsdEvent::Brightness { brightness_pct: 90 }, 2_000, 1_500);
        assert_eq!(
            state.active_event(),
            Some(&OsdEvent::Brightness { brightness_pct: 90 })
        );
        assert_eq!(state.hide_deadline_ms(), Some(3_500));
        assert!(!state.tick_expire(2_600));
        assert!(state.tick_expire(3_500));
        assert_eq!(state.active_event(), None);
        assert!(!state.tick_expire(3_600));
    }

    #[test]
    fn osd_config_validation_rules() {
        let default_cfg = OsdConfig::default();
        assert!(default_cfg.validate().is_ok());
        assert_eq!(default_cfg.hide_timeout_ms, DEFAULT_HIDE_TIMEOUT_MS);
        assert!(default_cfg.width_px >= MIN_OSD_WIDTH_PX);

        let bad_timeout = OsdConfig::from_toml_str("hide_timeout_ms = 100");
        assert!(matches!(bad_timeout, Err(OsdError::Validation(_))));

        let bad_width = OsdConfig::from_toml_str("width_px = 180");
        assert!(matches!(bad_width, Err(OsdError::Validation(_))));
    }

    #[test]
    fn modifier_lock_tracker_emits_caps_and_num_lock_and_config_autoload() {
        use std::time::{SystemTime, UNIX_EPOCH};

        // 1. NumLock wire envelope decoding.
        let num_on =
            parse_osd_envelope_line(r#"{"version":1,"event":{"kind":"num_lock","active":true}}"#)
                .expect("num_lock envelope must decode");
        assert_eq!(num_on, OsdEnvelope::new(OsdEvent::NumLock { active: true }));

        let num_off =
            parse_osd_envelope_line(r#"{"version":1,"event":{"kind":"num_lock","active":false}}"#)
                .expect("num_lock off envelope must decode");
        assert_eq!(
            num_off,
            OsdEnvelope::new(OsdEvent::NumLock { active: false })
        );

        // 2. ModifierLockTracker transitions, simultaneous flips, dedup, and malformed/unrelated lines.
        let mut tracker = ModifierLockTracker::new();
        assert!(!tracker.caps_lock());
        assert!(!tracker.num_lock());

        assert!(tracker
            .handle_compositor_event_line(r#"{"WorkspaceChanged":{"active":2}}"#)
            .is_empty());
        assert!(tracker
            .handle_compositor_event_line("not-json-at-all")
            .is_empty());
        assert!(tracker
            .handle_compositor_event_line(&"x".repeat(MAX_OSD_LINE_BYTES + 1))
            .is_empty());
        assert!(tracker
            .handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":false,"num_lock":false}}"#
            )
            .is_empty());

        // Flip num_lock only.
        assert_eq!(
            tracker.handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":false,"num_lock":true}}"#
            ),
            vec![OsdEnvelope::new(OsdEvent::NumLock { active: true })]
        );
        assert!(!tracker.caps_lock());
        assert!(tracker.num_lock());

        // Duplicate event emits nothing.
        assert!(tracker
            .handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":false,"num_lock":true}}"#
            )
            .is_empty());

        // Flip caps_lock only.
        assert_eq!(
            tracker.handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":true,"num_lock":true}}"#
            ),
            vec![OsdEnvelope::new(OsdEvent::CapsLock { active: true })]
        );
        assert!(tracker.caps_lock());
        assert!(tracker.num_lock());

        // Flip both together.
        assert_eq!(
            tracker.handle_compositor_event_line(
                r#"{"ModifiersChanged":{"caps_lock":false,"num_lock":false}}"#
            ),
            vec![
                OsdEnvelope::new(OsdEvent::CapsLock { active: false }),
                OsdEnvelope::new(OsdEvent::NumLock { active: false }),
            ]
        );
        assert!(!tracker.caps_lock());
        assert!(!tracker.num_lock());

        // Seeded initial state.
        let seeded = ModifierLockTracker::with_initial(true, true);
        assert!(seeded.caps_lock());
        assert!(seeded.num_lock());

        // 3. Shipped config/osd.toml parses cleanly.
        let shipped = OsdConfig::from_toml_str(include_str!("../config/osd.toml"))
            .expect("shipped config/osd.toml must parse");
        assert_eq!(shipped.hide_timeout_ms, DEFAULT_HIDE_TIMEOUT_MS);
        assert_eq!(shipped.width_px, 260);
        assert_eq!(shipped.margin_bottom_px, 64);
        assert!(shipped.subscribe_compositor_ipc);

        // 4. load_effective_osd_config_with_paths precedence: explicit > user > system > default.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            env::temp_dir().join(format!("tycho-osd-cfg-test-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp config dir");

        let explicit_path = dir.join("explicit.toml");
        let user_path = dir.join("user.toml");
        let system_path = dir.join("system.toml");

        // All missing -> default.
        let from_default =
            load_effective_osd_config_with_paths(None, Some(&user_path), &system_path)
                .expect("fallback to default");
        assert_eq!(from_default, OsdConfig::default());

        // System present -> system.
        fs::write(&system_path, "hide_timeout_ms = 2000\nwidth_px = 280\n")
            .expect("write system config");
        let from_system =
            load_effective_osd_config_with_paths(None, Some(&user_path), &system_path)
                .expect("load system config");
        assert_eq!(from_system.hide_timeout_ms, 2000);
        assert_eq!(from_system.width_px, 280);

        // User + system present -> user wins.
        fs::write(&user_path, "hide_timeout_ms = 1800\nwidth_px = 300\n")
            .expect("write user config");
        let from_user = load_effective_osd_config_with_paths(None, Some(&user_path), &system_path)
            .expect("load user config");
        assert_eq!(from_user.hide_timeout_ms, 1800);
        assert_eq!(from_user.width_px, 300);

        // Explicit + user + system present -> explicit wins.
        fs::write(&explicit_path, "hide_timeout_ms = 900\nwidth_px = 320\n")
            .expect("write explicit config");
        let from_explicit = load_effective_osd_config_with_paths(
            Some(&explicit_path),
            Some(&user_path),
            &system_path,
        )
        .expect("load explicit config");
        assert_eq!(from_explicit.hide_timeout_ms, 900);
        assert_eq!(from_explicit.width_px, 320);

        let _ = fs::remove_dir_all(&dir);
    }
}
