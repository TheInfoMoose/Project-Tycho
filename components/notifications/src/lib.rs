pub mod ui;

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zbus::fdo;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

/// Contract version for `tycho-notifications` control IPC and config schema.
pub const NOTIFICATIONS_CONTRACT_VERSION: u32 = 1;

/// Well-known D-Bus bus name for the Freedesktop Notifications specification.
pub const DBUS_BUS_NAME: &str = "org.freedesktop.Notifications";

/// Well-known D-Bus object path for the Freedesktop Notifications specification.
pub const DBUS_OBJECT_PATH: &str = "/org/freedesktop/Notifications";

/// Server name reported by `GetServerInformation`.
pub const SERVER_NAME: &str = "tycho-notifications";

/// Server vendor reported by `GetServerInformation`.
pub const SERVER_VENDOR: &str = "Project-Tycho";

/// Freedesktop Desktop Notifications specification version supported.
pub const SERVER_SPEC_VERSION: &str = "1.2";

/// Minimum supported notification card width in logical pixels.
pub const MIN_CARD_WIDTH_PX: i32 = 320;

/// Maximum accepted width or height in pixels for Freedesktop `image-data` hints.
pub const MAX_IMAGE_DATA_DIM: i32 = 512;

/// Maximum single-line JSON request frame size accepted on the control Unix socket.
pub const MAX_CONTROL_LINE_BYTES: usize = 16_384;

/// Maximum single-line JSON response frame size accepted from the control Unix socket.
pub const MAX_CONTROL_RESPONSE_BYTES: usize = 524_288;

const CONTROL_IO_TIMEOUT: Duration = Duration::from_secs(2);

/// Structured errors returned by `tycho-notifications`.
#[derive(Debug, Error)]
pub enum NotificationError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML configuration error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("D-Bus error: {0}")]
    Dbus(String),
    #[error("path is not a Unix domain socket: {0}")]
    NotASocket(PathBuf),
    #[error("control socket is already in use by an active daemon: {0}")]
    SocketInUse(PathBuf),
    #[error("control frame exceeds maximum allowed size")]
    FrameTooLarge,
    #[error("validation error: {0}")]
    Validation(String),
}

/// Notification urgency levels defined by `org.freedesktop.Notifications`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Urgency {
    Low = 0,
    #[default]
    Normal = 1,
    Critical = 2,
}

impl Urgency {
    /// Converts a raw freedesktop urgency byte (`0`, `1`, `2`) into [`Urgency`].
    #[must_use]
    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Low,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }

    /// Parses an `urgency` hint from a D-Bus `zvariant::Value`.
    #[must_use]
    pub fn from_hint_value(value: &Value<'_>) -> Self {
        match value {
            Value::U8(v) => Self::from_u8(*v),
            Value::I16(v) => Self::from_i64(i64::from(*v)),
            Value::U16(v) => Self::from_u64(u64::from(*v)),
            Value::I32(v) => Self::from_i64(i64::from(*v)),
            Value::U32(v) => Self::from_u64(u64::from(*v)),
            Value::I64(v) => Self::from_i64(*v),
            Value::U64(v) => Self::from_u64(*v),
            _ => Self::Normal,
        }
    }

    fn from_i64(value: i64) -> Self {
        match value {
            0 => Self::Low,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }

    fn from_u64(value: u64) -> Self {
        match value {
            0 => Self::Low,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }
}

/// Reason codes emitted with the `NotificationClosed` D-Bus signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum CloseReason {
    Expired = 1,
    DismissedByUser = 2,
    ClosedByCall = 3,
    Undefined = 4,
}

impl CloseReason {
    /// Returns the Freedesktop specification numeric close reason code.
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// Interactive action pair attached to a notification card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationAction {
    pub key: String,
    pub label: String,
}

/// Normalized RGBA8 image payload decoded from a Freedesktop `image-data`/`icon_data` hint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationImageData {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

fn unwrap_hint_value<'a>(mut value: &'a Value<'a>) -> &'a Value<'a> {
    while let Value::Value(inner) = value {
        value = inner;
    }
    value
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

/// Parses a Freedesktop 1.2 `image-data` / legacy `icon_data` `(iiibiiay)` hint into tight RGBA8 bytes.
#[must_use]
pub fn parse_image_data_hint(value: &Value<'_>) -> Option<NotificationImageData> {
    let Value::Structure(structure) = unwrap_hint_value(value) else {
        return None;
    };
    let fields = structure.fields();
    if fields.len() != 7 {
        return None;
    }

    let (
        Value::I32(width),
        Value::I32(height),
        Value::I32(rowstride),
        Value::Bool(has_alpha),
        Value::I32(bits_per_sample),
        Value::I32(channels),
        Value::Array(data_arr),
    ) = (
        &fields[0], &fields[1], &fields[2], &fields[3], &fields[4], &fields[5], &fields[6],
    )
    else {
        return None;
    };

    let width = *width;
    let height = *height;
    let rowstride = *rowstride;
    let has_alpha = *has_alpha;
    let bits_per_sample = *bits_per_sample;
    let channels = *channels;

    if !(1..=MAX_IMAGE_DATA_DIM).contains(&width) || !(1..=MAX_IMAGE_DATA_DIM).contains(&height) {
        return None;
    }
    if bits_per_sample != 8 {
        return None;
    }
    if !((channels == 3 && !has_alpha) || (channels == 4 && has_alpha)) {
        return None;
    }

    let width_u = usize::try_from(width).ok()?;
    let height_u = usize::try_from(height).ok()?;
    let rowstride_u = usize::try_from(rowstride).ok()?;
    let channels_u = usize::try_from(channels).ok()?;
    let row_bytes = width_u.checked_mul(channels_u)?;
    if rowstride_u < row_bytes {
        return None;
    }
    let required_len = (height_u - 1)
        .checked_mul(rowstride_u)?
        .checked_add(row_bytes)?;

    let mut data = Vec::with_capacity(data_arr.len());
    for item in data_arr.iter() {
        let Value::U8(byte) = item else {
            return None;
        };
        data.push(*byte);
    }
    if data.len() < required_len {
        return None;
    }

    let rgba_len = width_u.checked_mul(height_u)?.checked_mul(4)?;
    let mut rgba = Vec::with_capacity(rgba_len);
    for row in 0..height_u {
        let start = row * rowstride_u;
        let row_slice = &data[start..start + row_bytes];
        if channels_u == 4 {
            rgba.extend_from_slice(row_slice);
        } else {
            let (pixels, _) = row_slice.as_chunks::<3>();
            for &[r, g, b] in pixels {
                rgba.extend_from_slice(&[r, g, b, 0xff]);
            }
        }
    }

    Some(NotificationImageData {
        width,
        height,
        rgba,
    })
}

/// Parses a Freedesktop 1.2 `image-path` / legacy `image_path` hint, stripping `file://` URIs
/// (percent-decoding valid UTF-8 sequences) and removing control characters.
#[must_use]
pub fn parse_image_path_hint(value: &Value<'_>) -> Option<String> {
    let Value::Str(raw) = unwrap_hint_value(value) else {
        return None;
    };
    let cleaned: String = raw.as_str().chars().filter(|ch| !ch.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }

    let decoded = match trimmed.strip_prefix("file://") {
        Some(stripped) => percent_decode_utf8(stripped),
        None => trimmed.to_owned(),
    };

    let sanitized: String = decoded.chars().filter(|ch| !ch.is_control()).collect();
    let final_path = sanitized.trim();
    (!final_path.is_empty()).then(|| final_path.to_owned())
}

/// Incoming notification payload submitted to [`NotificationStore::notify`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifyRequest {
    pub app_name: String,
    pub replaces_id: u32,
    pub app_icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_data: Option<NotificationImageData>,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    pub urgency: Urgency,
    pub expire_timeout_ms: i32,
}

/// Stored notification record tracked in active popups and bounded history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationRecord {
    pub id: u32,
    pub app_name: String,
    pub app_icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_data: Option<NotificationImageData>,
    pub summary: String,
    pub body: String,
    pub actions: Vec<NotificationAction>,
    pub urgency: Urgency,
    pub expire_timeout_ms: Option<u64>,
    pub created_at_ms: u64,
    pub expires_at_ms: Option<u64>,
}

/// Configuration for `tycho-notifications`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationsConfig {
    pub default_timeout_ms: u64,
    pub low_timeout_ms: u64,
    pub critical_timeout_ms: Option<u64>,
    pub max_visible: usize,
    pub max_history: usize,
    pub card_width_px: i32,
    pub margin_top_px: i32,
    pub margin_right_px: i32,
    pub dnd_suppress_non_critical: bool,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            default_timeout_ms: 5_000,
            low_timeout_ms: 3_000,
            critical_timeout_ms: None,
            max_visible: 5,
            max_history: 50,
            card_width_px: 340,
            margin_top_px: 8,
            margin_right_px: 8,
            dnd_suppress_non_critical: true,
        }
    }
}

impl NotificationsConfig {
    /// Parses and validates configuration from a TOML string.
    pub fn from_toml_str(raw: &str) -> Result<Self, NotificationError> {
        let cfg: Self = toml::from_str(raw)?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Loads and validates configuration from a TOML file on disk.
    pub fn load_from_path(path: &Path) -> Result<Self, NotificationError> {
        let raw = fs::read_to_string(path)?;
        Self::from_toml_str(&raw)
    }

    /// Validates all configuration bounds.
    pub fn validate(&self) -> Result<(), NotificationError> {
        if self.max_visible < 1 {
            return Err(NotificationError::Validation(
                "max_visible must be at least 1".to_owned(),
            ));
        }
        if self.max_history < 1 {
            return Err(NotificationError::Validation(
                "max_history must be at least 1".to_owned(),
            ));
        }
        if self.card_width_px < MIN_CARD_WIDTH_PX {
            return Err(NotificationError::Validation(format!(
                "card_width_px ({}) must be at least {MIN_CARD_WIDTH_PX}",
                self.card_width_px
            )));
        }
        if self.margin_top_px < 0 {
            return Err(NotificationError::Validation(
                "margin_top_px must be non-negative".to_owned(),
            ));
        }
        if self.margin_right_px < 0 {
            return Err(NotificationError::Validation(
                "margin_right_px must be non-negative".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Pure, deterministic state machine for active notifications, DND, and bounded history.
#[derive(Debug, Clone)]
pub struct NotificationStore {
    config: NotificationsConfig,
    next_id: u32,
    dnd: bool,
    history_drawer_open: bool,
    active: Vec<NotificationRecord>,
    history: Vec<NotificationRecord>,
}

impl NotificationStore {
    /// Creates a new empty notification store with the given validated config.
    #[must_use]
    pub fn new(config: NotificationsConfig) -> Self {
        Self {
            config,
            next_id: 1,
            dnd: false,
            history_drawer_open: false,
            active: Vec::new(),
            history: Vec::new(),
        }
    }

    /// Returns a reference to the store's active configuration.
    #[must_use]
    pub fn config(&self) -> &NotificationsConfig {
        &self.config
    }

    fn allocate_id(&mut self) -> u32 {
        let id = if self.next_id == 0 { 1 } else { self.next_id };
        self.next_id = id.wrapping_add(1);
        if self.next_id == 0 {
            self.next_id = 1;
        }
        id
    }

    fn resolve_timeout_ms(&self, urgency: Urgency, expire_timeout_ms: i32) -> Option<u64> {
        if expire_timeout_ms < 0 {
            match urgency {
                Urgency::Low => {
                    (self.config.low_timeout_ms > 0).then_some(self.config.low_timeout_ms)
                }
                Urgency::Normal => {
                    (self.config.default_timeout_ms > 0).then_some(self.config.default_timeout_ms)
                }
                Urgency::Critical => self.config.critical_timeout_ms.filter(|&ms| ms > 0),
            }
        } else if expire_timeout_ms == 0 {
            None
        } else {
            Some(expire_timeout_ms as u64)
        }
    }

    fn parse_actions(raw: &[String]) -> Vec<NotificationAction> {
        let (pairs, _remainder) = raw.as_chunks::<2>();
        pairs
            .iter()
            .map(|[key, label]| NotificationAction {
                key: key.clone(),
                label: label.clone(),
            })
            .collect()
    }

    fn push_history(&mut self, mut record: NotificationRecord) {
        record.image_data = None;
        self.history.retain(|entry| entry.id != record.id);
        self.history.push(record);
        if self.history.len() > self.config.max_history {
            let overflow = self.history.len() - self.config.max_history;
            self.history.drain(..overflow);
        }
    }

    /// Inserts or replaces a notification at `now_ms`, returning `(id, popup_visible)`.
    pub fn notify(&mut self, req: NotifyRequest, now_ms: u64) -> (u32, bool) {
        let existing_idx = if req.replaces_id > 0 {
            self.active
                .iter()
                .position(|item| item.id == req.replaces_id)
        } else {
            None
        };

        let id = match existing_idx {
            Some(_) => req.replaces_id,
            None => self.allocate_id(),
        };

        let expire_timeout_ms = self.resolve_timeout_ms(req.urgency, req.expire_timeout_ms);
        let expires_at_ms = expire_timeout_ms.map(|ms| now_ms.saturating_add(ms));
        let actions = Self::parse_actions(&req.actions);

        let record = NotificationRecord {
            id,
            app_name: req.app_name,
            app_icon: req.app_icon,
            image_path: req.image_path,
            image_data: req.image_data,
            summary: req.summary,
            body: req.body,
            actions,
            urgency: req.urgency,
            expire_timeout_ms,
            created_at_ms: now_ms,
            expires_at_ms,
        };

        self.push_history(record.clone());

        let suppressed = self.dnd
            && self.config.dnd_suppress_non_critical
            && record.urgency != Urgency::Critical;

        if suppressed {
            if let Some(idx) = existing_idx {
                self.active.remove(idx);
            }
            return (id, false);
        }

        if let Some(idx) = existing_idx {
            self.active[idx] = record;
        } else {
            self.active.push(record);
        }

        (id, true)
    }

    /// Closes an active notification by `id`, returning `Some((id, reason))` if found.
    pub fn close(&mut self, id: u32, reason: CloseReason) -> Option<(u32, CloseReason)> {
        let idx = self.active.iter().position(|item| item.id == id)?;
        self.active.remove(idx);
        Some((id, reason))
    }

    /// Closes all active notifications with `reason`.
    pub fn close_all(&mut self, reason: CloseReason) -> Vec<(u32, CloseReason)> {
        self.active
            .drain(..)
            .map(|item| (item.id, reason))
            .collect()
    }

    /// Expires all active notifications whose `expires_at_ms <= now_ms`.
    pub fn expire_due(&mut self, now_ms: u64) -> Vec<(u32, CloseReason)> {
        let mut expired = Vec::new();
        self.active.retain(|item| {
            if item.expires_at_ms.is_some_and(|exp| exp <= now_ms) {
                expired.push((item.id, CloseReason::Expired));
                false
            } else {
                true
            }
        });
        expired
    }

    /// Enables or disables Do Not Disturb mode.
    pub fn set_dnd(&mut self, enabled: bool) {
        self.dnd = enabled;
    }

    /// Toggles Do Not Disturb mode and returns the new state.
    pub fn toggle_dnd(&mut self) -> bool {
        self.dnd = !self.dnd;
        self.dnd
    }

    /// Returns whether Do Not Disturb mode is currently enabled.
    #[must_use]
    pub fn is_dnd(&self) -> bool {
        self.dnd
    }

    /// Returns currently visible notifications ordered `Critical` first, then newest
    /// `created_at_ms` first, capped at `config.max_visible`.
    #[must_use]
    pub fn visible_notifications(&self) -> Vec<&NotificationRecord> {
        let mut items: Vec<&NotificationRecord> = self.active.iter().collect();
        items.sort_by(|a, b| {
            let a_crit = a.urgency == Urgency::Critical;
            let b_crit = b.urgency == Urgency::Critical;
            b_crit
                .cmp(&a_crit)
                .then_with(|| b.created_at_ms.cmp(&a.created_at_ms))
                .then_with(|| b.id.cmp(&a.id))
        });
        items.truncate(self.config.max_visible);
        items
    }

    /// Returns the bounded notification history slice (oldest to newest).
    #[must_use]
    pub fn history(&self) -> &[NotificationRecord] {
        &self.history
    }

    /// Returns the earliest expiration timestamp across active notifications, if any expire.
    #[must_use]
    pub fn next_expiry_ms(&self) -> Option<u64> {
        self.active
            .iter()
            .filter_map(|item| item.expires_at_ms)
            .min()
    }

    /// Clears all archived notification history and returns the number of removed entries.
    pub fn clear_history(&mut self) -> usize {
        let count = self.history.len();
        self.history.clear();
        count
    }

    /// Toggles whether the notification history drawer is open and returns the new state.
    pub fn toggle_history_drawer(&mut self) -> bool {
        self.history_drawer_open = !self.history_drawer_open;
        self.history_drawer_open
    }

    /// Sets whether the notification history drawer is open.
    pub fn set_history_drawer_open(&mut self, open: bool) {
        self.history_drawer_open = open;
    }

    /// Returns whether the notification history drawer is currently open.
    #[must_use]
    pub fn is_history_drawer_open(&self) -> bool {
        self.history_drawer_open
    }
}

/// Returns current wall-clock Unix epoch timestamp in milliseconds.
#[must_use]
pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| dur.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

type ChangeCallback = Arc<dyn Fn() + Send + Sync>;

/// D-Bus `org.freedesktop.Notifications` service implementation backed by [`NotificationStore`].
pub struct NotificationsDbusService {
    store: Arc<Mutex<NotificationStore>>,
    on_change: ChangeCallback,
}

impl NotificationsDbusService {
    /// Creates a new D-Bus notifications service backed by `store`.
    pub fn new<F>(store: Arc<Mutex<NotificationStore>>, on_change: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        Self {
            store,
            on_change: Arc::new(on_change),
        }
    }
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl NotificationsDbusService {
    async fn get_capabilities(&self) -> Vec<String> {
        vec![
            "body".to_owned(),
            "actions".to_owned(),
            "persistence".to_owned(),
            "icon-static".to_owned(),
        ]
    }

    // Freedesktop Notifications 1.2 `Notify(susssasa{sv}i)` wire signature requires 8 arguments.
    #[expect(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> fdo::Result<u32> {
        let urgency = hints
            .get("urgency")
            .map(|owned| Urgency::from_hint_value(owned))
            .unwrap_or(Urgency::Normal);
        let image_data = hints
            .get("image-data")
            .and_then(|owned| parse_image_data_hint(owned))
            .or_else(|| {
                hints
                    .get("icon_data")
                    .and_then(|owned| parse_image_data_hint(owned))
            });
        let image_path = hints
            .get("image-path")
            .and_then(|owned| parse_image_path_hint(owned))
            .or_else(|| {
                hints
                    .get("image_path")
                    .and_then(|owned| parse_image_path_hint(owned))
            });

        let req = NotifyRequest {
            app_name,
            replaces_id,
            app_icon,
            image_path,
            image_data,
            summary,
            body,
            actions,
            urgency,
            expire_timeout_ms: expire_timeout,
        };

        let (id, _visible) = {
            let mut guard = self
                .store
                .lock()
                .map_err(|_| fdo::Error::Failed("notification store lock poisoned".to_owned()))?;
            guard.notify(req, now_epoch_ms())
        };

        (self.on_change)();
        Ok(id)
    }

    async fn close_notification(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        id: u32,
    ) -> fdo::Result<()> {
        let closed = {
            let mut guard = self
                .store
                .lock()
                .map_err(|_| fdo::Error::Failed("notification store lock poisoned".to_owned()))?;
            guard.close(id, CloseReason::ClosedByCall)
        };

        if let Some((closed_id, reason)) = closed {
            (self.on_change)();
            Self::notification_closed(&emitter, closed_id, reason.as_u32())
                .await
                .map_err(|err| fdo::Error::Failed(err.to_string()))?;
        }
        Ok(())
    }

    async fn get_server_information(&self) -> (String, String, String, String) {
        (
            SERVER_NAME.to_owned(),
            SERVER_VENDOR.to_owned(),
            env!("CARGO_PKG_VERSION").to_owned(),
            SERVER_SPEC_VERSION.to_owned(),
        )
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

/// Outbound signal command sent from the UI or control socket to the D-Bus thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbusSignalCommand {
    NotificationClosed { id: u32, reason: CloseReason },
    ActionInvoked { id: u32, action_key: String },
    Shutdown,
}

/// Handle to a running background `org.freedesktop.Notifications` D-Bus service.
pub struct DbusServiceHandle {
    tx: mpsc::Sender<DbusSignalCommand>,
    thread: Option<JoinHandle<()>>,
}

impl DbusServiceHandle {
    /// Queues a `NotificationClosed` D-Bus signal emission.
    pub fn emit_closed(&self, id: u32, reason: CloseReason) {
        let _ = self
            .tx
            .send(DbusSignalCommand::NotificationClosed { id, reason });
    }

    /// Queues an `ActionInvoked` D-Bus signal emission.
    pub fn emit_action_invoked(&self, id: u32, action_key: String) {
        let _ = self
            .tx
            .send(DbusSignalCommand::ActionInvoked { id, action_key });
    }

    /// Returns a cloneable sender for emitting D-Bus signals from other callbacks.
    #[must_use]
    pub fn signal_sender(&self) -> mpsc::Sender<DbusSignalCommand> {
        self.tx.clone()
    }
}

impl Drop for DbusServiceHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(DbusSignalCommand::Shutdown);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

/// Registers `org.freedesktop.Notifications` at `/org/freedesktop/Notifications` on the
/// session D-Bus and spawns a background thread that serves requests and emits outbound signals.
pub fn spawn_notifications_dbus<F>(
    store: Arc<Mutex<NotificationStore>>,
    on_change: F,
) -> Result<DbusServiceHandle, NotificationError>
where
    F: Fn() + Send + Sync + 'static,
{
    let service = NotificationsDbusService::new(store, on_change);
    let connection = zbus::blocking::connection::Builder::session()
        .map_err(|err| NotificationError::Dbus(err.to_string()))?
        .name(DBUS_BUS_NAME)
        .map_err(|err| NotificationError::Dbus(err.to_string()))?
        .serve_at(DBUS_OBJECT_PATH, service)
        .map_err(|err| NotificationError::Dbus(err.to_string()))?
        .build()
        .map_err(|err| NotificationError::Dbus(err.to_string()))?;

    let (tx, rx) = mpsc::channel::<DbusSignalCommand>();
    let thread = thread::spawn(move || {
        while let Ok(cmd) = rx.recv() {
            match cmd {
                DbusSignalCommand::NotificationClosed { id, reason } => {
                    let _ = connection.emit_signal(
                        None::<&str>,
                        DBUS_OBJECT_PATH,
                        DBUS_BUS_NAME,
                        "NotificationClosed",
                        &(id, reason.as_u32()),
                    );
                }
                DbusSignalCommand::ActionInvoked { id, action_key } => {
                    let _ = connection.emit_signal(
                        None::<&str>,
                        DBUS_OBJECT_PATH,
                        DBUS_BUS_NAME,
                        "ActionInvoked",
                        &(id, action_key.as_str()),
                    );
                }
                DbusSignalCommand::Shutdown => break,
            }
        }
        drop(connection);
    });

    Ok(DbusServiceHandle {
        tx,
        thread: Some(thread),
    })
}

/// Sends a test notification over the session D-Bus to `org.freedesktop.Notifications`.
pub fn send_dbus_test_notification(summary: &str, body: &str) -> Result<u32, NotificationError> {
    let connection = zbus::blocking::Connection::session()
        .map_err(|err| NotificationError::Dbus(err.to_string()))?;
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let actions: Vec<&str> = Vec::new();
    let reply = connection
        .call_method(
            Some(DBUS_BUS_NAME),
            DBUS_OBJECT_PATH,
            Some(DBUS_BUS_NAME),
            "Notify",
            &(SERVER_NAME, 0u32, "", summary, body, actions, hints, -1i32),
        )
        .map_err(|err| NotificationError::Dbus(err.to_string()))?;
    let id: u32 = reply
        .body()
        .deserialize()
        .map_err(|err| NotificationError::Dbus(err.to_string()))?;
    Ok(id)
}

/// Control request sent over the hardened `0o600` Unix domain socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum ControlRequest {
    Status,
    SetDnd { enabled: bool },
    ToggleDnd,
    DismissAll,
    History,
    ToggleHistory,
    ClearHistory,
}

/// Control response returned by [`ControlSocketServer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlResponse {
    pub ok: bool,
    pub dnd: bool,
    #[serde(default)]
    pub history_drawer_open: bool,
    pub visible_count: usize,
    pub history_count: usize,
    pub dismissed_ids: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<NotificationRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// RAII handle owning a hardened `0o600` Unix domain control socket server.
pub struct ControlSocketServer {
    socket_path: PathBuf,
    shutdown: Arc<AtomicBool>,
    listener_thread: Option<JoinHandle<()>>,
}

impl ControlSocketServer {
    /// Returns the filesystem path of the bound control socket.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Binds a hardened `0o600` Unix domain control socket at `socket_path`.
    ///
    /// - Rejects regular files, directories, and symlinks with [`NotificationError::NotASocket`].
    /// - Rejects an already-active socket listener with [`NotificationError::SocketInUse`].
    /// - Unlinks a stale Unix domain socket only after confirming `symlink_metadata().file_type().is_socket()`.
    pub fn bind<F, C>(
        socket_path: &Path,
        store: Arc<Mutex<NotificationStore>>,
        on_change: F,
        on_closed: C,
    ) -> Result<Self, NotificationError>
    where
        F: Fn() + Send + Sync + 'static,
        C: Fn(u32, CloseReason) + Send + Sync + 'static,
    {
        match fs::symlink_metadata(socket_path) {
            Ok(meta) => {
                if !meta.file_type().is_socket() {
                    return Err(NotificationError::NotASocket(socket_path.to_path_buf()));
                }
                match UnixStream::connect(socket_path) {
                    Ok(_) => {
                        return Err(NotificationError::SocketInUse(socket_path.to_path_buf()));
                    }
                    Err(err) if err.kind() == ErrorKind::ConnectionRefused => {
                        let refreshed = fs::symlink_metadata(socket_path)?;
                        if !refreshed.file_type().is_socket() {
                            return Err(NotificationError::NotASocket(socket_path.to_path_buf()));
                        }
                        fs::remove_file(socket_path)?;
                    }
                    Err(err) => return Err(NotificationError::Io(err)),
                }
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(NotificationError::Io(err)),
        }

        let listener = UnixListener::bind(socket_path)?;
        if let Err(err) = fs::set_permissions(socket_path, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(socket_path);
            return Err(NotificationError::Io(err));
        }

        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_flag = Arc::clone(&shutdown);
        let on_change = Arc::new(on_change);
        let on_closed = Arc::new(on_closed);

        let listener_thread = thread::spawn(move || {
            for incoming in listener.incoming() {
                if shutdown_flag.load(Ordering::SeqCst) {
                    break;
                }
                match incoming {
                    Ok(stream) => {
                        if shutdown_flag.load(Ordering::SeqCst) {
                            break;
                        }
                        handle_control_client(stream, &store, &*on_change, &*on_closed);
                    }
                    Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            socket_path: socket_path.to_path_buf(),
            shutdown,
            listener_thread: Some(listener_thread),
        })
    }
}

impl Drop for ControlSocketServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.socket_path);
        if let Some(handle) = self.listener_thread.take() {
            let _ = handle.join();
        }
        if let Ok(meta) = fs::symlink_metadata(&self.socket_path) {
            if meta.file_type().is_socket() {
                let _ = fs::remove_file(&self.socket_path);
            }
        }
    }
}

fn read_bounded_line<R: Read>(reader: R, max_bytes: usize) -> Result<String, NotificationError> {
    let mut limited = BufReader::new(reader.take((max_bytes + 1) as u64));
    let mut line = String::new();
    let read_bytes = limited.read_line(&mut line)?;
    if read_bytes > max_bytes {
        return Err(NotificationError::FrameTooLarge);
    }
    Ok(line)
}

fn handle_control_client<F, C>(
    mut stream: UnixStream,
    store: &Arc<Mutex<NotificationStore>>,
    on_change: &F,
    on_closed: &C,
) where
    F: Fn() + ?Sized,
    C: Fn(u32, CloseReason) + ?Sized,
{
    let _ = stream.set_read_timeout(Some(CONTROL_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CONTROL_IO_TIMEOUT));

    let response = match read_bounded_line(&stream, MAX_CONTROL_LINE_BYTES) {
        Ok(line) => {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return;
            }
            match serde_json::from_str::<ControlRequest>(trimmed) {
                Ok(req) => process_control_request(req, store, on_change, on_closed),
                Err(err) => ControlResponse {
                    ok: false,
                    dnd: false,
                    history_drawer_open: false,
                    visible_count: 0,
                    history_count: 0,
                    dismissed_ids: Vec::new(),
                    history: Vec::new(),
                    error: Some(format!("invalid request: {err}")),
                },
            }
        }
        Err(err) => ControlResponse {
            ok: false,
            dnd: false,
            history_drawer_open: false,
            visible_count: 0,
            history_count: 0,
            dismissed_ids: Vec::new(),
            history: Vec::new(),
            error: Some(err.to_string()),
        },
    };

    if let Ok(mut encoded) = serde_json::to_string(&response) {
        encoded.push('\n');
        let _ = stream.write_all(encoded.as_bytes());
        let _ = stream.flush();
    }
}

fn process_control_request<F, C>(
    req: ControlRequest,
    store: &Arc<Mutex<NotificationStore>>,
    on_change: &F,
    on_closed: &C,
) -> ControlResponse
where
    F: Fn() + ?Sized,
    C: Fn(u32, CloseReason) + ?Sized,
{
    let mut guard = match store.lock() {
        Ok(guard) => guard,
        Err(_) => {
            return ControlResponse {
                ok: false,
                dnd: false,
                history_drawer_open: false,
                visible_count: 0,
                history_count: 0,
                dismissed_ids: Vec::new(),
                history: Vec::new(),
                error: Some("notification store lock poisoned".to_owned()),
            };
        }
    };

    let mut changed = false;
    let mut closed_events = Vec::new();
    let mut history_out = Vec::new();

    match req {
        ControlRequest::Status => {}
        ControlRequest::SetDnd { enabled } => {
            guard.set_dnd(enabled);
            changed = true;
        }
        ControlRequest::ToggleDnd => {
            guard.toggle_dnd();
            changed = true;
        }
        ControlRequest::DismissAll => {
            closed_events = guard.close_all(CloseReason::DismissedByUser);
            if !closed_events.is_empty() {
                changed = true;
            }
        }
        ControlRequest::History => {
            history_out = guard.history().to_vec();
        }
        ControlRequest::ToggleHistory => {
            guard.toggle_history_drawer();
            changed = true;
        }
        ControlRequest::ClearHistory => {
            let cleared = guard.clear_history();
            if cleared > 0 || guard.is_history_drawer_open() {
                changed = true;
            }
        }
    }

    let resp = ControlResponse {
        ok: true,
        dnd: guard.is_dnd(),
        history_drawer_open: guard.is_history_drawer_open(),
        visible_count: guard.visible_notifications().len(),
        history_count: guard.history().len(),
        dismissed_ids: closed_events.iter().map(|(id, _)| *id).collect(),
        history: history_out,
        error: None,
    };

    drop(guard);

    for (id, reason) in closed_events {
        on_closed(id, reason);
    }
    if changed {
        on_change();
    }

    resp
}

/// Sends a single [`ControlRequest`] over `socket_path` and returns the parsed [`ControlResponse`].
pub fn send_control_request(
    socket_path: &Path,
    request: &ControlRequest,
) -> Result<ControlResponse, NotificationError> {
    let meta = fs::symlink_metadata(socket_path)?;
    if !meta.file_type().is_socket() {
        return Err(NotificationError::NotASocket(socket_path.to_path_buf()));
    }

    let mut payload = serde_json::to_string(request)?;
    payload.push('\n');
    if payload.len() > MAX_CONTROL_LINE_BYTES {
        return Err(NotificationError::FrameTooLarge);
    }

    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_read_timeout(Some(CONTROL_IO_TIMEOUT))?;
    stream.set_write_timeout(Some(CONTROL_IO_TIMEOUT))?;
    stream.write_all(payload.as_bytes())?;
    stream.flush()?;

    let line = read_bounded_line(&stream, MAX_CONTROL_RESPONSE_BYTES)?;
    let response: ControlResponse = serde_json::from_str(line.trim())?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_req(summary: &str, urgency: Urgency, timeout_ms: i32) -> NotifyRequest {
        NotifyRequest {
            app_name: "TestApp".to_owned(),
            replaces_id: 0,
            app_icon: String::new(),
            image_path: None,
            image_data: None,
            summary: summary.to_owned(),
            body: "body text".to_owned(),
            actions: vec![
                "open".to_owned(),
                "Open".to_owned(),
                "dangling_key".to_owned(),
            ],
            urgency,
            expire_timeout_ms: timeout_ms,
        }
    }

    #[test]
    fn notification_store_lifecycle_replaces_urgency_expiration_and_dnd() {
        let cfg = NotificationsConfig {
            default_timeout_ms: 5_000,
            low_timeout_ms: 2_000,
            critical_timeout_ms: None,
            max_visible: 2,
            max_history: 3,
            ..NotificationsConfig::default()
        };
        cfg.validate().expect("default-derived config is valid");

        let mut store = NotificationStore::new(cfg);

        // Non-zero monotonic ID allocation & action pairing (drops unpaired trailing element).
        let (id1, vis1) = store.notify(sample_req("First low", Urgency::Low, -1), 1_000);
        assert_eq!(id1, 1);
        assert!(vis1);
        assert_eq!(store.visible_notifications()[0].actions.len(), 1);
        assert_eq!(store.visible_notifications()[0].actions[0].key, "open");
        assert_eq!(store.visible_notifications()[0].expires_at_ms, Some(3_000));

        // In-place replacement preserves ID and updates fields.
        let mut replace_req = sample_req("First replaced", Urgency::Normal, -1);
        replace_req.replaces_id = id1;
        let (rep_id, rep_vis) = store.notify(replace_req, 1_500);
        assert_eq!(rep_id, id1);
        assert!(rep_vis);
        assert_eq!(store.visible_notifications().len(), 1);
        assert_eq!(store.visible_notifications()[0].summary, "First replaced");
        assert_eq!(store.visible_notifications()[0].expires_at_ms, Some(6_500));

        // Critical-first ordering and max_visible = 2 cap.
        let (id2, vis2) = store.notify(sample_req("Normal newer", Urgency::Normal, 1_000), 2_000);
        assert_eq!(id2, 2);
        assert!(vis2);
        let (id3, vis3) = store.notify(sample_req("Critical alert", Urgency::Critical, -1), 2_100);
        assert_eq!(id3, 3);
        assert!(vis3);

        let visible = store.visible_notifications();
        assert_eq!(visible.len(), 2);
        assert_eq!(visible[0].id, id3);
        assert_eq!(visible[0].urgency, Urgency::Critical);
        assert_eq!(visible[0].expires_at_ms, None);
        assert_eq!(visible[1].id, id2);

        // Expiration removes due records and emits CloseReason::Expired.
        let expired = store.expire_due(3_000);
        assert_eq!(expired, vec![(id2, CloseReason::Expired)]);

        // Explicit close with DismissedByUser and ClosedByCall.
        assert_eq!(
            store.close(id1, CloseReason::DismissedByUser),
            Some((id1, CloseReason::DismissedByUser))
        );
        assert_eq!(store.close(id1, CloseReason::ClosedByCall), None);
        assert_eq!(
            store.close(id3, CloseReason::ClosedByCall),
            Some((id3, CloseReason::ClosedByCall))
        );
        assert!(store.visible_notifications().is_empty());

        // DND suppresses Low/Normal popups while keeping Critical visible and recording all in bounded history.
        store.set_dnd(true);
        assert!(store.is_dnd());

        let (id4, vis4) = store.notify(sample_req("Muted normal", Urgency::Normal, -1), 4_000);
        assert_eq!(id4, 4);
        assert!(!vis4);
        assert!(store.visible_notifications().is_empty());

        let (id5, vis5) = store.notify(sample_req("Muted low", Urgency::Low, -1), 4_100);
        assert_eq!(id5, 5);
        assert!(!vis5);
        assert!(store.visible_notifications().is_empty());

        let (id6, vis6) = store.notify(sample_req("Urgent override", Urgency::Critical, 0), 4_200);
        assert_eq!(id6, 6);
        assert!(vis6);
        assert_eq!(store.visible_notifications().len(), 1);
        assert_eq!(store.visible_notifications()[0].id, id6);

        // History is bounded to max_history = 3 and contains id4, id5, id6.
        let history_ids: Vec<u32> = store.history().iter().map(|r| r.id).collect();
        assert_eq!(history_ids, vec![id4, id5, id6]);
    }

    #[test]
    fn notification_control_history_large_payload_round_trip() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!(
            "tycho-notifications-history-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&temp_dir).expect("create temp test dir");
        let socket_path = temp_dir.join("control.sock");

        let cfg = NotificationsConfig::default();
        assert_eq!(cfg.max_history, 50);
        let store = Arc::new(Mutex::new(NotificationStore::new(cfg)));

        {
            let mut guard = store.lock().expect("lock store");
            for i in 0..50u32 {
                guard.notify(
                    NotifyRequest {
                        app_name: "HistoryBenchApp".to_owned(),
                        replaces_id: 0,
                        app_icon: "dialog-information".to_owned(),
                        image_path: None,
                        image_data: None,
                        summary: format!("Notification #{i:02} {}", "S".repeat(120)),
                        body: format!("Payload body #{i:02} {}", "B".repeat(280)),
                        actions: vec!["open".to_owned(), "Open".to_owned()],
                        urgency: Urgency::Normal,
                        expire_timeout_ms: -1,
                    },
                    10_000 + u64::from(i),
                );
            }
        }

        let server = ControlSocketServer::bind(&socket_path, Arc::clone(&store), || {}, |_, _| {})
            .expect("bind control socket");

        let resp = send_control_request(&socket_path, &ControlRequest::History)
            .expect("History round-trip must succeed above 16 KiB");
        assert!(resp.ok);
        assert_eq!(resp.history_count, 50);
        assert_eq!(resp.history.len(), 50);

        let serialized_len = serde_json::to_string(&resp)
            .expect("serialize history response")
            .len();
        assert!(
            serialized_len > MAX_CONTROL_LINE_BYTES,
            "expected > {MAX_CONTROL_LINE_BYTES} bytes, got {serialized_len}"
        );
        assert!(
            serialized_len < MAX_CONTROL_RESPONSE_BYTES,
            "expected < {MAX_CONTROL_RESPONSE_BYTES} bytes, got {serialized_len}"
        );

        let oversized = vec![b'x'; MAX_CONTROL_RESPONSE_BYTES + 1];
        let err = read_bounded_line(&oversized[..], MAX_CONTROL_RESPONSE_BYTES)
            .expect_err("oversized response must fail");
        assert!(matches!(err, NotificationError::FrameTooLarge));
        let err_msg = err.to_string();
        assert!(!err_msg.contains("16384") && !err_msg.contains("16_384"));

        drop(server);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn notification_replaces_id_dedups_history_and_parses_image_hints() {
        use std::sync::atomic::AtomicUsize;

        // 1. replaces_id deduplication in history + stripping image_data on archived copies.
        let mut store = NotificationStore::new(NotificationsConfig::default());
        assert_eq!(store.next_expiry_ms(), None);

        let img = NotificationImageData {
            width: 1,
            height: 1,
            rgba: vec![10, 20, 30, 255],
        };
        let mut req1 = sample_req("Download 10%", Urgency::Normal, 5_000);
        req1.app_icon = "folder-download".to_owned();
        req1.image_path = Some("/tmp/download.png".to_owned());
        req1.image_data = Some(img.clone());
        let (id1, _) = store.notify(req1, 1_000);
        assert_eq!(store.next_expiry_ms(), Some(6_000));

        let (id2, _) = store.notify(sample_req("Critical", Urgency::Critical, -1), 1_200);
        assert_eq!(store.next_expiry_ms(), Some(6_000));

        let (id3, _) = store.notify(sample_req("Quick low", Urgency::Low, 1_000), 1_500);
        assert_eq!(store.next_expiry_ms(), Some(2_500));

        // Replace id1: history should have [id2, id3, id1] with no duplicate id1.
        let mut rep = sample_req("Download 100%", Urgency::Normal, 2_000);
        rep.replaces_id = id1;
        rep.app_icon = "folder-download".to_owned();
        rep.image_path = Some("/tmp/download-done.png".to_owned());
        rep.image_data = Some(img.clone());
        let (rep_id, _) = store.notify(rep, 2_000);
        assert_eq!(rep_id, id1);

        let history_ids: Vec<u32> = store.history().iter().map(|r| r.id).collect();
        assert_eq!(history_ids, vec![id2, id3, id1]);
        let archived = store.history().last().expect("archived replacement");
        assert_eq!(archived.summary, "Download 100%");
        assert_eq!(archived.app_icon, "folder-download");
        assert_eq!(
            archived.image_path.as_deref(),
            Some("/tmp/download-done.png")
        );
        assert_eq!(archived.image_data, None);

        // Active record retains image_data.
        let active_id1 = store
            .visible_notifications()
            .into_iter()
            .find(|r| r.id == id1)
            .expect("active replaced notification");
        assert_eq!(active_id1.image_data.as_ref(), Some(&img));

        // Expire id3 and id1; only Critical (no expiry) remains -> next_expiry_ms is None.
        let _ = store.expire_due(4_500);
        assert_eq!(store.next_expiry_ms(), None);

        // clear_history empties history and returns removed count.
        assert_eq!(store.clear_history(), 3);
        assert!(store.history().is_empty());
        assert_eq!(store.clear_history(), 0);

        // 2. ToggleHistory & ClearHistory round-trip over ControlSocketServer.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!(
            "tycho-notifications-drawer-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&temp_dir).expect("create temp dir");
        let socket_path = temp_dir.join("control.sock");

        let shared_store = Arc::new(Mutex::new(store));
        shared_store
            .lock()
            .expect("lock store")
            .notify(sample_req("Archived", Urgency::Normal, -1), 5_000);

        let changes = Arc::new(AtomicUsize::new(0));
        let changes_cb = Arc::clone(&changes);
        let server = ControlSocketServer::bind(
            &socket_path,
            Arc::clone(&shared_store),
            move || {
                changes_cb.fetch_add(1, Ordering::SeqCst);
            },
            |_, _| {},
        )
        .expect("bind control socket");

        let toggle_open = send_control_request(&socket_path, &ControlRequest::ToggleHistory)
            .expect("ToggleHistory open");
        assert!(toggle_open.ok);
        assert!(toggle_open.history_drawer_open);
        assert_eq!(toggle_open.history_count, 1);
        assert_eq!(changes.load(Ordering::SeqCst), 1);

        let clear_resp = send_control_request(&socket_path, &ControlRequest::ClearHistory)
            .expect("ClearHistory");
        assert!(clear_resp.ok);
        assert!(clear_resp.history_drawer_open);
        assert_eq!(clear_resp.history_count, 0);
        assert_eq!(changes.load(Ordering::SeqCst), 2);

        let toggle_close = send_control_request(&socket_path, &ControlRequest::ToggleHistory)
            .expect("ToggleHistory close");
        assert!(toggle_close.ok);
        assert!(!toggle_close.history_drawer_open);
        assert_eq!(changes.load(Ordering::SeqCst), 3);

        // ClearHistory when history is already empty and drawer is closed does not fire on_change.
        let clear_noop = send_control_request(&socket_path, &ControlRequest::ClearHistory)
            .expect("ClearHistory noop");
        assert!(clear_noop.ok);
        assert_eq!(clear_noop.history_count, 0);
        assert_eq!(changes.load(Ordering::SeqCst), 3);

        drop(server);
        let _ = fs::remove_dir_all(&temp_dir);

        // 3. parse_image_data_hint: valid RGB (3-ch with row padding) and RGBA (4-ch).
        let rgb_tuple = Value::from((
            2i32,
            2i32,
            8i32, // rowstride 8 > 2 * 3 = 6 (2 padding bytes per row)
            false,
            8i32,
            3i32,
            vec![
                1u8, 2, 3, 4, 5, 6, 0xaa, 0xbb, // row 0 + padding
                7, 8, 9, 10, 11, 12, // row 1 (exact end without trailing padding)
            ],
        ));
        let parsed_rgb = parse_image_data_hint(&rgb_tuple).expect("valid 3-ch RGB image-data");
        assert_eq!(parsed_rgb.width, 2);
        assert_eq!(parsed_rgb.height, 2);
        assert_eq!(
            parsed_rgb.rgba,
            vec![
                1, 2, 3, 0xff, 4, 5, 6, 0xff, // row 0
                7, 8, 9, 0xff, 10, 11, 12, 0xff, // row 1
            ]
        );

        let rgba_tuple = Value::from((
            2i32,
            1i32,
            8i32,
            true,
            8i32,
            4i32,
            vec![10u8, 20, 30, 40, 50, 60, 70, 80],
        ));
        let parsed_rgba = parse_image_data_hint(&rgba_tuple).expect("valid 4-ch RGBA image-data");
        assert_eq!(parsed_rgba.width, 2);
        assert_eq!(parsed_rgba.height, 1);
        assert_eq!(parsed_rgba.rgba, vec![10, 20, 30, 40, 50, 60, 70, 80]);

        // Reject invalid dimensions, rowstride, channel/alpha mismatch, and short buffer.
        assert_eq!(
            parse_image_data_hint(&Value::from((
                0i32,
                1i32,
                4i32,
                true,
                8i32,
                4i32,
                vec![0u8; 4]
            ))),
            None
        );
        assert_eq!(
            parse_image_data_hint(&Value::from((
                MAX_IMAGE_DATA_DIM + 1,
                1i32,
                (MAX_IMAGE_DATA_DIM + 1) * 4,
                true,
                8i32,
                4i32,
                vec![0u8; ((MAX_IMAGE_DATA_DIM + 1) * 4) as usize]
            ))),
            None
        );
        assert_eq!(
            parse_image_data_hint(&Value::from((
                2i32,
                1i32,
                4i32, // rowstride < width * channels (8)
                true,
                8i32,
                4i32,
                vec![0u8; 8]
            ))),
            None
        );
        assert_eq!(
            parse_image_data_hint(&Value::from((
                1i32,
                1i32,
                4i32,
                false, // channels=4 requires has_alpha=true
                8i32,
                4i32,
                vec![0u8; 4]
            ))),
            None
        );
        assert_eq!(
            parse_image_data_hint(&Value::from((
                2i32,
                2i32,
                8i32,
                true,
                8i32,
                4i32,
                vec![0u8; 12] // need 16 bytes
            ))),
            None
        );

        // 4. parse_image_path_hint: file:// URI with %20, invalid UTF-8 fallback, theme name, empty.
        assert_eq!(
            parse_image_path_hint(&Value::from("file:///tmp/my%20icon.png\n")).as_deref(),
            Some("/tmp/my icon.png")
        );
        assert_eq!(
            parse_image_path_hint(&Value::from("file:///tmp/bad%ffname.png")).as_deref(),
            Some("/tmp/bad%ffname.png")
        );
        assert_eq!(
            parse_image_path_hint(&Value::from("  dialog-information\x07 ")).as_deref(),
            Some("dialog-information")
        );
        assert_eq!(parse_image_path_hint(&Value::from("file://")), None);
        assert_eq!(parse_image_path_hint(&Value::from(42i32)), None);
    }
}
