pub mod sni;
pub mod ui;

pub use sni::{
    context_menu_sni_item, secondary_activate_sni_item, select_best_icon_pixmap,
    spawn_sni_watcher_with_notify, SniIconPixmap,
};

use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use chrono::Local;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version of the `tycho-bar` snapshot JSON contract.
pub const BAR_CONTRACT_VERSION: u32 = 1;

/// Current version of the `TYCHO_COMPOSITOR_SOCK` newline-delimited JSON protocol.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// Environment variable pointing to the active `tycho-compositor` Unix socket.
pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";

/// Maximum permitted length (in bytes) for a single newline-delimited IPC frame.
pub const MAX_IPC_LINE_BYTES: usize = 65_536;

/// Narrow-width threshold (in logical pixels) used for compact label formatting.
pub const MIN_BAR_WIDTH_PX: u32 = 800;

/// Default bar height in logical pixels.
pub const DEFAULT_BAR_HEIGHT_PX: i32 = 30;

/// Minimum permitted bar height in logical pixels.
pub const MIN_BAR_HEIGHT_PX: i32 = 20;

/// Maximum permitted bar height in logical pixels.
pub const MAX_BAR_HEIGHT_PX: i32 = 64;

/// System-wide default configuration path for `tycho-bar`.
pub const SYSTEM_BAR_CONFIG_PATH: &str = "/etc/tycho/bar.toml";

const IPC_TIMEOUT: Duration = Duration::from_secs(2);
const NARROW_MAX_TITLE_CHARS: usize = 18;
const NARROW_MAX_SSID_CHARS: usize = 12;
const WIDE_MAX_SSID_CHARS: usize = 32;

/// Structured error type for `tycho-bar` operations.
#[derive(Debug, Error)]
pub enum BarError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("JSON serialization/deserialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("D-Bus error: {0}")]
    Dbus(String),
    #[error("compositor IPC error ({code}): {message}")]
    IpcError { code: String, message: String },
    #[error("IPC frame exceeded maximum size of {MAX_IPC_LINE_BYTES} bytes")]
    FrameTooLarge,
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
    #[error("validation error: {0}")]
    Validation(String),
}

/// Edge position of the status bar panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarPosition {
    #[default]
    Top,
    Bottom,
}

/// Persistent configuration for `tycho-bar`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarConfig {
    pub position: BarPosition,
    pub height_px: i32,
    pub clock_format: String,
    pub refresh_interval_ms: u64,
    pub audio_ctl_command: String,
    pub network_ctl_command: String,
    pub power_session_command: String,
    pub slot_launch_command: String,
    pub control_command: String,
    pub show_sni_tray: bool,
    pub max_title_chars: usize,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            position: BarPosition::Top,
            height_px: DEFAULT_BAR_HEIGHT_PX,
            clock_format: "%a %b %d  %H:%M".to_owned(),
            refresh_interval_ms: 2000,
            audio_ctl_command: "tycho-audio-ctl".to_owned(),
            network_ctl_command: "tycho-network-ctl".to_owned(),
            power_session_command: "tycho-power-session".to_owned(),
            slot_launch_command: "tycho-slot-launch".to_owned(),
            control_command: "tycho-control".to_owned(),
            show_sni_tray: true,
            max_title_chars: 48,
        }
    }
}

impl BarConfig {
    /// Parses and validates a [`BarConfig`] from a TOML string.
    pub fn from_toml_str(input: &str) -> Result<Self, BarError> {
        let config: Self = toml::from_str(input)?;
        config.validate()?;
        Ok(config)
    }

    /// Loads and validates a [`BarConfig`] from a TOML file on disk.
    pub fn load_from_path(path: &Path) -> Result<Self, BarError> {
        let raw = fs::read_to_string(path)?;
        Self::from_toml_str(&raw)
    }

    /// Validates all configuration bounds and required command fields.
    pub fn validate(&self) -> Result<(), BarError> {
        if !(MIN_BAR_HEIGHT_PX..=MAX_BAR_HEIGHT_PX).contains(&self.height_px) {
            return Err(BarError::Validation(format!(
                "height_px must be within {MIN_BAR_HEIGHT_PX}..={MAX_BAR_HEIGHT_PX}, got {}",
                self.height_px
            )));
        }
        if self.refresh_interval_ms < 250 {
            return Err(BarError::Validation(format!(
                "refresh_interval_ms must be >= 250, got {}",
                self.refresh_interval_ms
            )));
        }
        if self.max_title_chars < 8 {
            return Err(BarError::Validation(format!(
                "max_title_chars must be >= 8, got {}",
                self.max_title_chars
            )));
        }
        if self.clock_format.trim().is_empty() {
            return Err(BarError::Validation(
                "clock_format must not be empty".to_owned(),
            ));
        }
        if chrono::format::StrftimeItems::new(&self.clock_format)
            .any(|item| matches!(item, chrono::format::Item::Error))
        {
            return Err(BarError::Validation(format!(
                "clock_format contains invalid strftime specifier: `{}`",
                self.clock_format
            )));
        }
        for (name, value) in [
            ("audio_ctl_command", self.audio_ctl_command.as_str()),
            ("network_ctl_command", self.network_ctl_command.as_str()),
            ("power_session_command", self.power_session_command.as_str()),
            ("slot_launch_command", self.slot_launch_command.as_str()),
            ("control_command", self.control_command.as_str()),
        ] {
            if value.trim().is_empty() {
                return Err(BarError::Validation(format!("{name} must not be empty")));
            }
        }
        Ok(())
    }
}

/// Resolves the effective [`BarConfig`] using explicit paths for deterministic testing.
///
/// Precedence:
/// 1. `explicit` (`--config <PATH>`): must exist and parse cleanly.
/// 2. `user_path` (`${XDG_CONFIG_HOME:-$HOME/.config}/tycho/bar.toml`): loaded if present as a file.
/// 3. `system_path` (`/etc/tycho/bar.toml`): loaded if present as a file.
/// 4. [`BarConfig::default()`].
///
/// Any malformed TOML or invalid bounds in a selected or auto-discovered file returns `Err`.
pub fn load_effective_bar_config_with_paths(
    explicit: Option<&Path>,
    user_path: Option<&Path>,
    system_path: &Path,
) -> Result<BarConfig, BarError> {
    if let Some(path) = explicit {
        return BarConfig::load_from_path(path);
    }
    if let Some(path) = user_path {
        if path.is_file() {
            return BarConfig::load_from_path(path);
        }
    }
    if system_path.is_file() {
        return BarConfig::load_from_path(system_path);
    }
    Ok(BarConfig::default())
}

fn default_user_bar_config_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("tycho").join("bar.toml"));
        }
    }
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| {
            PathBuf::from(home)
                .join(".config")
                .join("tycho")
                .join("bar.toml")
        })
}

/// Resolves the effective [`BarConfig`] using `--config`, user XDG config, `/etc/tycho/bar.toml`,
/// or built-in defaults.
pub fn load_effective_bar_config(explicit: Option<&Path>) -> Result<BarConfig, BarError> {
    let user_path = default_user_bar_config_path();
    load_effective_bar_config_with_paths(
        explicit,
        user_path.as_deref(),
        Path::new(SYSTEM_BAR_CONFIG_PATH),
    )
}

/// Summary of a single compositor workspace rendered in the bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceItem {
    pub index: u32,
    pub active: bool,
    pub window_count: usize,
}

/// Audio status indicator aggregated from `tycho-audio-ctl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioIndicator {
    pub volume_pct: u16,
    pub muted: bool,
    pub node_description: Option<String>,
}

/// Network and Bluetooth indicator aggregated from `tycho-network-ctl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkIndicator {
    pub connected: bool,
    pub wifi_ssid: Option<String>,
    pub link_summary: String,
    pub bluetooth_powered: bool,
}

/// Active power profile indicator aggregated from `tycho-power-session`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerIndicator {
    pub profile: String,
}

/// Full status snapshot collected for one bar refresh cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarSnapshot {
    pub version: u32,
    pub workspaces: Vec<WorkspaceItem>,
    pub active_workspace: u32,
    pub focused_app_id: Option<String>,
    pub clock_text: String,
    pub audio: Option<AudioIndicator>,
    pub network: Option<NetworkIndicator>,
    pub power: Option<PowerIndicator>,
    pub tray_items: Vec<sni::SniItemSummary>,
    pub compositor_connected: bool,
}

/// Quick-access actions launched from bar buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuickAction {
    Launcher,
    NetworkSettings,
    BluetoothTui,
    AudioMixer,
    SystemMonitor,
    PowerMenu,
}

/// Abstraction over compositor IPC and external subsystem CLIs for deterministic testing.
pub trait BarBackend {
    fn query_compositor(&self) -> Result<(Vec<WorkspaceItem>, u32, Option<String>), BarError>;
    fn switch_workspace(&self, index: u32) -> Result<(), BarError>;
    fn query_audio(&self) -> Result<AudioIndicator, BarError>;
    fn toggle_audio_mute(&self) -> Result<AudioIndicator, BarError>;
    fn query_network(&self) -> Result<NetworkIndicator, BarError>;
    fn query_power_profile(&self) -> Result<PowerIndicator, BarError>;
    fn cycle_power_profile(&self) -> Result<PowerIndicator, BarError>;
    fn launch_quick_action(&self, action: QuickAction) -> Result<(), BarError>;
}

/// Live OS backend bridging `tycho-compositor` IPC and Tycho subsystem CLIs.
#[derive(Debug, Clone)]
pub struct SystemBarBackend {
    pub config: BarConfig,
    pub compositor_socket: Option<PathBuf>,
}

impl SystemBarBackend {
    /// Creates a new backend using `TYCHO_COMPOSITOR_SOCK` for compositor IPC.
    #[must_use]
    pub fn new(config: BarConfig) -> Self {
        Self {
            config,
            compositor_socket: None,
        }
    }

    /// Creates a new backend with an explicit compositor Unix socket path override.
    #[must_use]
    pub fn with_compositor_socket(config: BarConfig, compositor_socket: Option<PathBuf>) -> Self {
        Self {
            config,
            compositor_socket,
        }
    }

    fn resolve_compositor_socket(&self) -> Result<PathBuf, BarError> {
        if let Some(path) = &self.compositor_socket {
            return Ok(path.clone());
        }
        match std::env::var_os(IPC_SOCKET_ENV) {
            Some(val) if !val.is_empty() => Ok(PathBuf::from(val)),
            _ => Err(BarError::Validation(format!(
                "{IPC_SOCKET_ENV} is not set and no compositor socket override was provided"
            ))),
        }
    }

    fn send_ipc(&self, command: WireIpcCommand) -> Result<WireIpcPayload, BarError> {
        let socket_path = self.resolve_compositor_socket()?;
        let mut stream = UnixStream::connect(&socket_path)?;
        stream.set_read_timeout(Some(IPC_TIMEOUT))?;
        stream.set_write_timeout(Some(IPC_TIMEOUT))?;

        let request = WireIpcRequest {
            version: IPC_PROTOCOL_VERSION,
            command,
        };
        let mut payload = serde_json::to_vec(&request)?;
        if payload.len() > MAX_IPC_LINE_BYTES {
            return Err(BarError::FrameTooLarge);
        }
        payload.push(b'\n');
        stream.write_all(&payload)?;
        stream.flush()?;

        let reader = BufReader::new(stream);
        let mut limited = reader.take((MAX_IPC_LINE_BYTES + 2) as u64);
        let mut line = String::new();
        let bytes_read = limited.read_line(&mut line)?;
        if bytes_read == 0 {
            return Err(BarError::Io(io::Error::new(
                ErrorKind::UnexpectedEof,
                "IPC server closed connection before responding",
            )));
        }
        if line.len() > MAX_IPC_LINE_BYTES + 1
            || (!line.ends_with('\n') && line.len() > MAX_IPC_LINE_BYTES)
        {
            return Err(BarError::FrameTooLarge);
        }

        let response: WireIpcResponse = serde_json::from_str(&line)?;
        match response {
            WireIpcResponse::Ok { version, payload } => {
                if version != IPC_PROTOCOL_VERSION {
                    return Err(BarError::IpcError {
                        code: "version_mismatch".to_owned(),
                        message: format!(
                            "expected IPC protocol v{IPC_PROTOCOL_VERSION}, got v{version}"
                        ),
                    });
                }
                Ok(payload)
            }
            WireIpcResponse::Error { code, message, .. } => {
                Err(BarError::IpcError { code, message })
            }
        }
    }

    fn run_json_command(&self, program: &str, args: &[&str]) -> Result<String, BarError> {
        let output = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|source| BarError::CommandSpawn {
                program: program.to_owned(),
                source,
            })?;

        if !output.status.success() {
            let mut full_cmd = program.to_owned();
            for arg in args {
                full_cmd.push(' ');
                full_cmd.push_str(arg);
            }
            return Err(BarError::CommandFailed {
                command: full_cmd,
                code: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

impl BarBackend for SystemBarBackend {
    fn query_compositor(&self) -> Result<(Vec<WorkspaceItem>, u32, Option<String>), BarError> {
        let workspaces_payload = self.send_ipc(WireIpcCommand::GetWorkspaces)?;
        let workspaces = match workspaces_payload {
            WireIpcPayload::Workspaces(items) => items
                .into_iter()
                .map(|ws| WorkspaceItem {
                    index: ws.index,
                    active: ws.active,
                    window_count: ws.window_count,
                })
                .collect(),
            other => {
                return Err(BarError::IpcError {
                    code: "unexpected_payload".to_owned(),
                    message: format!("expected Workspaces payload, got {other:?}"),
                });
            }
        };

        let state_payload = self.send_ipc(WireIpcCommand::GetState)?;
        let state = match state_payload {
            WireIpcPayload::State(snapshot) => snapshot,
            other => {
                return Err(BarError::IpcError {
                    code: "unexpected_payload".to_owned(),
                    message: format!("expected State payload, got {other:?}"),
                });
            }
        };

        Ok((workspaces, state.active_workspace, state.focused_app_id))
    }

    fn switch_workspace(&self, index: u32) -> Result<(), BarError> {
        let payload = self.send_ipc(WireIpcCommand::SwitchWorkspace { index })?;
        match payload {
            WireIpcPayload::GeometryCommits(commits) if commits.is_array() => Ok(()),
            WireIpcPayload::Ack => Ok(()),
            other => Err(BarError::IpcError {
                code: "unexpected_payload".to_owned(),
                message: format!("expected GeometryCommits or Ack payload, got {other:?}"),
            }),
        }
    }

    fn query_audio(&self) -> Result<AudioIndicator, BarError> {
        let stdout = self.run_json_command(&self.config.audio_ctl_command, &["status"])?;
        let parsed: WireAudioStatus = serde_json::from_str(&stdout)?;
        Ok(AudioIndicator {
            volume_pct: parsed.volume_pct,
            muted: parsed.muted,
            node_description: parsed.node_description,
        })
    }

    fn toggle_audio_mute(&self) -> Result<AudioIndicator, BarError> {
        let stdout = self.run_json_command(&self.config.audio_ctl_command, &["toggle-mute"])?;
        let parsed: WireAudioStatus = serde_json::from_str(&stdout)?;
        Ok(AudioIndicator {
            volume_pct: parsed.volume_pct,
            muted: parsed.muted,
            node_description: parsed.node_description,
        })
    }

    fn query_network(&self) -> Result<NetworkIndicator, BarError> {
        let stdout = self.run_json_command(&self.config.network_ctl_command, &["status"])?;
        let parsed: WireNetworkSnapshot = serde_json::from_str(&stdout)?;
        let wifi_ssid = parsed
            .active_ssid
            .map(|ssid| ssid.trim().to_owned())
            .filter(|ssid| !ssid.is_empty());
        let active_link = parsed.links.iter().find(|link| {
            link.link_type != "loopback"
                && (link.operational_state == "routable" || link.operational_state == "degraded")
        });
        let connected = wifi_ssid.is_some() || active_link.is_some();
        let link_summary = if let Some(ref ssid) = wifi_ssid {
            ssid.clone()
        } else if let Some(link) = active_link {
            format!("{}: {}", link.name, link.operational_state)
        } else {
            "offline".to_owned()
        };

        Ok(NetworkIndicator {
            connected,
            wifi_ssid,
            link_summary,
            bluetooth_powered: parsed.bluetooth.powered,
        })
    }

    fn query_power_profile(&self) -> Result<PowerIndicator, BarError> {
        let stdout =
            self.run_json_command(&self.config.power_session_command, &["--profile", "get"])?;
        let parsed: WirePowerProfileStatus = serde_json::from_str(&stdout)?;
        Ok(PowerIndicator {
            profile: parsed.profile,
        })
    }

    fn cycle_power_profile(&self) -> Result<PowerIndicator, BarError> {
        let stdout =
            self.run_json_command(&self.config.power_session_command, &["--profile", "cycle"])?;
        let parsed: WirePowerProfileStatus = serde_json::from_str(&stdout)?;
        Ok(PowerIndicator {
            profile: parsed.profile,
        })
    }

    fn launch_quick_action(&self, action: QuickAction) -> Result<(), BarError> {
        let (program, args): (&str, &[&str]) = match action {
            QuickAction::Launcher => (&self.config.slot_launch_command, &["launcher"]),
            QuickAction::NetworkSettings => (&self.config.control_command, &["gui"]),
            QuickAction::BluetoothTui => (
                &self.config.slot_launch_command,
                &["--in-terminal", "bluetooth"],
            ),
            QuickAction::AudioMixer => (
                &self.config.slot_launch_command,
                &["--in-terminal", "mixer"],
            ),
            QuickAction::SystemMonitor => (
                &self.config.slot_launch_command,
                &["--in-terminal", "system_monitor"],
            ),
            QuickAction::PowerMenu => (&self.config.power_session_command, &["--menu"]),
        };

        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|source| BarError::CommandSpawn {
                program: program.to_owned(),
                source,
            })?;
        Ok(())
    }
}

/// Formats `dt` using `format_str` without panicking, falling back to `"%H:%M"` on invalid specifiers.
#[must_use]
pub fn format_clock_at<Tz: chrono::TimeZone>(dt: chrono::DateTime<Tz>, format_str: &str) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let mut out = String::new();
    if std::fmt::Write::write_fmt(&mut out, format_args!("{}", dt.format(format_str))).is_ok() {
        return out;
    }
    let mut fallback = String::new();
    let _ = std::fmt::Write::write_fmt(&mut fallback, format_args!("{}", dt.format("%H:%M")));
    fallback
}

/// Formats the current local time using `format_str` without panicking, falling back to `"%H:%M"`.
#[must_use]
pub fn format_clock_safe(format_str: &str) -> String {
    format_clock_at(Local::now(), format_str)
}

/// Formats the dedicated Bluetooth button label from an optional [`NetworkIndicator`].
#[must_use]
pub fn format_bluetooth_label(network: Option<&NetworkIndicator>) -> &'static str {
    match network {
        Some(net) if net.bluetooth_powered => "BT On",
        Some(_) => "BT Off",
        None => "BT",
    }
}

/// Collects a full [`BarSnapshot`], degrading any offline subsystem independently.
pub fn collect_bar_snapshot<B: BarBackend>(
    backend: &B,
    config: &BarConfig,
    tray_items: Vec<sni::SniItemSummary>,
    clock_text: String,
) -> BarSnapshot {
    let (workspaces, active_workspace, focused_app_id, compositor_connected) =
        match backend.query_compositor() {
            Ok((workspaces, active_workspace, focused_app_id)) => {
                (workspaces, active_workspace, focused_app_id, true)
            }
            Err(_) => (Vec::new(), 0, None, false),
        };

    let audio = backend.query_audio().ok();
    let network = backend.query_network().ok();
    let power = backend.query_power_profile().ok();
    let tray_items = if config.show_sni_tray {
        tray_items
    } else {
        Vec::new()
    };
    let clock_text = if clock_text.is_empty() {
        format_clock_safe(&config.clock_format)
    } else {
        clock_text
    };

    BarSnapshot {
        version: BAR_CONTRACT_VERSION,
        workspaces,
        active_workspace,
        focused_app_id,
        clock_text,
        audio,
        network,
        power,
        tray_items,
        compositor_connected,
    }
}

/// Sanitizes ASCII control characters and truncates `text` to at most `max_chars` Unicode scalars.
///
/// Appends `"..."` when truncation occurs and `max_chars >= 4`.
#[must_use]
pub fn truncate_label(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let sanitized: String = text.chars().filter(|ch| !ch.is_ascii_control()).collect();
    let total_chars = sanitized.chars().count();
    if total_chars <= max_chars {
        return sanitized;
    }
    if max_chars >= 4 {
        let mut out: String = sanitized.chars().take(max_chars - 3).collect();
        out.push_str("...");
        out
    } else {
        sanitized.chars().take(max_chars).collect()
    }
}

/// Formatted bar text labels ready for GTK 4 rendering or headless status output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarRenderedLabels {
    pub workspaces_summary: String,
    pub focused_title: String,
    pub clock: String,
    pub network: String,
    pub audio: String,
    pub power: String,
    pub tray_summary: String,
}

/// Formats a [`BarSnapshot`] into bounded text labels adapted to `width_px`.
#[must_use]
pub fn format_bar_summary(
    snapshot: &BarSnapshot,
    width_px: u32,
    max_title_chars: usize,
) -> BarRenderedLabels {
    let narrow = width_px <= MIN_BAR_WIDTH_PX;

    let workspaces_summary = if !snapshot.compositor_connected || snapshot.workspaces.is_empty() {
        "WS --".to_owned()
    } else {
        snapshot
            .workspaces
            .iter()
            .map(|ws| {
                if ws.active {
                    format!("[{}]", ws.index)
                } else {
                    ws.index.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };

    let title_cap = if narrow {
        max_title_chars.min(NARROW_MAX_TITLE_CHARS)
    } else {
        max_title_chars
    };
    let focused_title = snapshot
        .focused_app_id
        .as_deref()
        .map(|title| truncate_label(title, title_cap))
        .unwrap_or_default();

    let clock = truncate_label(&snapshot.clock_text, if narrow { 24 } else { 48 });

    let ssid_cap = if narrow {
        NARROW_MAX_SSID_CHARS
    } else {
        WIDE_MAX_SSID_CHARS
    };
    let network = match &snapshot.network {
        None => "Net: --".to_owned(),
        Some(net) if !net.connected => "Net: Off".to_owned(),
        Some(net) => {
            let label = match &net.wifi_ssid {
                Some(ssid) => truncate_label(ssid, ssid_cap),
                None => truncate_label(&net.link_summary, ssid_cap),
            };
            format!("Net: {label}")
        }
    };

    let audio = match &snapshot.audio {
        None => "Vol: --".to_owned(),
        Some(aud) if aud.muted => "Vol: Mute".to_owned(),
        Some(aud) => format!("Vol: {}%", aud.volume_pct),
    };

    let power = match &snapshot.power {
        None => "Pwr: --".to_owned(),
        Some(pwr) => {
            let normalized = pwr.profile.trim().to_ascii_lowercase();
            match normalized.as_str() {
                "performance" => {
                    if narrow {
                        "Perf".to_owned()
                    } else {
                        "Performance".to_owned()
                    }
                }
                "balanced" => {
                    if narrow {
                        "Bal".to_owned()
                    } else {
                        "Balanced".to_owned()
                    }
                }
                "power-saver" | "power saver" | "low-power" => {
                    if narrow {
                        "Save".to_owned()
                    } else {
                        "Power Saver".to_owned()
                    }
                }
                _ => truncate_label(&pwr.profile, if narrow { 8 } else { 20 }),
            }
        }
    };

    let tray_summary = if snapshot.tray_items.is_empty() {
        "Tray: 0".to_owned()
    } else {
        format!("Tray: {}", snapshot.tray_items.len())
    };

    BarRenderedLabels {
        workspaces_summary,
        focused_title,
        clock,
        network,
        audio,
        power,
        tray_summary,
    }
}

// --- Private wire DTOs matching tycho-compositor, audio-media, network, and power-session ---

#[derive(Debug, Serialize)]
struct WireIpcRequest {
    version: u32,
    command: WireIpcCommand,
}

#[derive(Debug, Serialize)]
enum WireIpcCommand {
    GetState,
    GetWorkspaces,
    SwitchWorkspace { index: u32 },
}

#[derive(Debug, Deserialize)]
struct WireWorkspaceSummary {
    index: u32,
    active: bool,
    window_count: usize,
}

#[derive(Debug, Deserialize)]
struct WireCompositorStateSnapshot {
    active_workspace: u32,
    focused_app_id: Option<String>,
}

#[derive(Debug, Deserialize)]
enum WireIpcPayload {
    Ack,
    State(WireCompositorStateSnapshot),
    Workspaces(Vec<WireWorkspaceSummary>),
    GeometryCommits(serde_json::Value),
}

#[derive(Debug, Deserialize)]
enum WireIpcResponse {
    Ok {
        version: u32,
        payload: WireIpcPayload,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Deserialize)]
struct WireAudioStatus {
    volume_pct: u16,
    muted: bool,
    node_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireNetworkLink {
    name: String,
    link_type: String,
    operational_state: String,
}

#[derive(Debug, Deserialize)]
struct WireBluetoothStatus {
    powered: bool,
}

#[derive(Debug, Deserialize)]
struct WireNetworkSnapshot {
    links: Vec<WireNetworkLink>,
    active_ssid: Option<String>,
    bluetooth: WireBluetoothStatus,
}

#[derive(Debug, Deserialize)]
struct WirePowerProfileStatus {
    profile: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("tycho-bar-{label}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("failed to create temp test directory");
        dir
    }

    #[test]
    fn bar_snapshot_graceful_degradation_and_ipc_round_trip() {
        let dir = unique_temp_dir("ipc-round-trip");
        let sock_path = dir.join("tycho-compositor.sock");
        let listener = UnixListener::bind(&sock_path).expect("bind test IPC UnixListener");

        let switched_to = Arc::new(AtomicUsize::new(0));
        let switched_clone = Arc::clone(&switched_to);

        let server_thread = thread::spawn(move || {
            // Serve 3 requests: GetWorkspaces, GetState, SwitchWorkspace { index: 2 }.
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().expect("accept IPC client");
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut line = String::new();
                reader.read_line(&mut line).expect("read IPC request");
                let req: serde_json::Value =
                    serde_json::from_str(&line).expect("parse IPC request JSON");
                assert_eq!(req["version"], IPC_PROTOCOL_VERSION);

                let response = if req["command"] == "GetWorkspaces" {
                    serde_json::json!({
                        "Ok": {
                            "version": IPC_PROTOCOL_VERSION,
                            "payload": {
                                "Workspaces": [
                                    {"index": 1, "active": true, "window_count": 2, "focused_window": 10},
                                    {"index": 2, "active": false, "window_count": 0, "focused_window": null}
                                ]
                            }
                        }
                    })
                } else if req["command"] == "GetState" {
                    serde_json::json!({
                        "Ok": {
                            "version": IPC_PROTOCOL_VERSION,
                            "payload": {
                                "State": {
                                    "active_workspace": 1,
                                    "workspace_count": 2,
                                    "focused_window": 10,
                                    "focused_app_id": "rio",
                                    "output_width": 2560,
                                    "output_height": 1440
                                }
                            }
                        }
                    })
                } else if let Some(idx) = req["command"]["SwitchWorkspace"]["index"].as_u64() {
                    switched_clone.store(idx as usize, Ordering::SeqCst);
                    serde_json::json!({
                        "Ok": {
                            "version": IPC_PROTOCOL_VERSION,
                            "payload": {
                                "GeometryCommits": [
                                    [10, idx, {"x": 0, "y": 0, "width": 2560, "height": 1410}]
                                ]
                            }
                        }
                    })
                } else {
                    panic!("unexpected IPC command: {req}");
                };

                let mut out = serde_json::to_vec(&response).expect("serialize IPC response");
                out.push(b'\n');
                stream.write_all(&out).expect("write IPC response");
                stream.flush().expect("flush IPC response");
            }
        });

        let config = BarConfig {
            audio_ctl_command: "/nonexistent/tycho-audio-ctl".to_owned(),
            network_ctl_command: "/nonexistent/tycho-network-ctl".to_owned(),
            power_session_command: "/nonexistent/tycho-power-session".to_owned(),
            ..BarConfig::default()
        };
        config.validate().expect("config should validate");

        let backend = SystemBarBackend::with_compositor_socket(config.clone(), Some(sock_path));
        let tray_items = vec![sni::SniItemSummary {
            service: "org.example.Tray".to_owned(),
            object_path: "/StatusNotifierItem".to_owned(),
            id: "tray-1".to_owned(),
            title: "Example".to_owned(),
            icon_name: "emblem-default".to_owned(),
            icon_pixmap: None,
            status: sni::SniStatus::Active,
        }];

        let snapshot = collect_bar_snapshot(
            &backend,
            &config,
            tray_items.clone(),
            "Tue Dec 08  22:15".to_owned(),
        );
        assert_eq!(snapshot.version, BAR_CONTRACT_VERSION);
        assert!(snapshot.compositor_connected);
        assert_eq!(snapshot.active_workspace, 1);
        assert_eq!(snapshot.focused_app_id.as_deref(), Some("rio"));
        assert_eq!(snapshot.workspaces.len(), 2);
        assert_eq!(snapshot.workspaces[0].window_count, 2);
        assert!(snapshot.audio.is_none());
        assert!(snapshot.network.is_none());
        assert!(snapshot.power.is_none());
        assert_eq!(snapshot.tray_items, tray_items);

        backend
            .switch_workspace(2)
            .expect("switch_workspace should succeed");
        assert_eq!(switched_to.load(Ordering::SeqCst), 2);

        server_thread.join().expect("IPC server thread finished");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bar_narrow_width_and_long_text_formatting() {
        let long_title = "a".repeat(120);
        let long_ssid = "CorpGuestWiFiNetwork".repeat(4); // 80 chars
        let workspaces: Vec<WorkspaceItem> = (1..=9)
            .map(|idx| WorkspaceItem {
                index: idx,
                active: idx == 3,
                window_count: usize::from(idx == 3),
            })
            .collect();

        let snapshot = BarSnapshot {
            version: BAR_CONTRACT_VERSION,
            workspaces,
            active_workspace: 3,
            focused_app_id: Some(format!("{long_title}\n\t")),
            clock_text: "Tue Dec 08  22:15".to_owned(),
            audio: Some(AudioIndicator {
                volume_pct: 65,
                muted: false,
                node_description: Some("Built-in Audio".to_owned()),
            }),
            network: Some(NetworkIndicator {
                connected: true,
                wifi_ssid: Some(long_ssid.clone()),
                link_summary: long_ssid,
                bluetooth_powered: true,
            }),
            power: Some(PowerIndicator {
                profile: "power-saver".to_owned(),
            }),
            tray_items: vec![sni::SniItemSummary {
                service: "org.example.Tray".to_owned(),
                object_path: "/StatusNotifierItem".to_owned(),
                id: "tray".to_owned(),
                title: "Tray".to_owned(),
                icon_name: "icon".to_owned(),
                icon_pixmap: None,
                status: sni::SniStatus::Active,
            }],
            compositor_connected: true,
        };

        // Narrow width (800px = MIN_BAR_WIDTH_PX)
        let narrow = format_bar_summary(&snapshot, MIN_BAR_WIDTH_PX, 48);
        assert!(narrow.focused_title.chars().count() <= 18);
        assert!(narrow.focused_title.ends_with("..."));
        assert!(!narrow.focused_title.contains('\n'));
        assert_eq!(narrow.power, "Save");
        assert_eq!(narrow.audio, "Vol: 65%");
        assert!(narrow.network.contains("..."));
        // SSID portion compacted to <= 12 chars: "Net: " (5) + <=12 + " BT" (3) => <= 20 chars
        assert!(narrow.network.chars().count() <= 20);
        assert!(narrow.workspaces_summary.contains("[3]"));
        assert!(narrow.workspaces_summary.contains('9'));
        assert_eq!(narrow.tray_summary, "Tray: 1");

        // Wide width (2560px)
        let wide = format_bar_summary(&snapshot, 2560, 48);
        assert_eq!(wide.focused_title.chars().count(), 48);
        assert!(wide.focused_title.ends_with("..."));
        assert_eq!(wide.power, "Power Saver");
        assert!(wide.network.chars().count() > narrow.network.chars().count());

        // Offline subsystem fallbacks
        let offline = BarSnapshot {
            version: BAR_CONTRACT_VERSION,
            workspaces: Vec::new(),
            active_workspace: 0,
            focused_app_id: None,
            clock_text: "Tue Dec 08  22:15".to_owned(),
            audio: None,
            network: None,
            power: None,
            tray_items: Vec::new(),
            compositor_connected: false,
        };
        let offline_labels = format_bar_summary(&offline, MIN_BAR_WIDTH_PX, 48);
        assert_eq!(offline_labels.network, "Net: --");
        assert_eq!(offline_labels.audio, "Vol: --");
        assert_eq!(offline_labels.power, "Pwr: --");
        assert_eq!(offline_labels.workspaces_summary, "WS --");
        assert_eq!(offline_labels.tray_summary, "Tray: 0");
    }

    #[test]
    fn bar_config_validation_rejects_out_of_bounds_values() {
        assert!(BarConfig::from_toml_str("height_px = 10").is_err());
        assert!(BarConfig::from_toml_str("height_px = 99").is_err());
        assert!(BarConfig::from_toml_str("refresh_interval_ms = 100").is_err());
        assert!(BarConfig::from_toml_str("max_title_chars = 4").is_err());
        let valid = BarConfig::from_toml_str("position = \"bottom\"\nheight_px = 36")
            .expect("valid TOML should parse");
        assert_eq!(valid.position, BarPosition::Bottom);
        assert_eq!(valid.height_px, 36);
    }

    #[test]
    fn bar_clock_format_validation_and_safe_formatting() {
        assert!(matches!(
            BarConfig::from_toml_str("clock_format = \"%Q\""),
            Err(BarError::Validation(_))
        ));
        assert!(matches!(
            BarConfig::from_toml_str("clock_format = \"bad %\""),
            Err(BarError::Validation(_))
        ));

        let valid = BarConfig::from_toml_str("clock_format = \"%Y-%m-%d %H:%M\"")
            .expect("valid strftime clock_format should pass validation");
        assert_eq!(valid.clock_format, "%Y-%m-%d %H:%M");

        let dt = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 12, 9, 14, 5, 0)
            .single()
            .expect("valid fixed UTC datetime");
        assert_eq!(format_clock_at(dt, "%Y-%m-%d %H:%M"), "2026-12-09 14:05");
        assert_eq!(format_clock_at(dt, "%Q"), "14:05");
        assert_eq!(format_clock_at(dt, "bad %"), "14:05");
    }

    #[test]
    fn bar_config_effective_load_precedence_and_default_file_parses() {
        let shipped = BarConfig::from_toml_str(include_str!("../config/bar.toml"))
            .expect("shipped config/bar.toml should parse and validate");
        assert_eq!(shipped, BarConfig::default());

        let dir = unique_temp_dir("config-precedence");
        let explicit_path = dir.join("explicit.toml");
        let user_path = dir.join("user.toml");
        let system_path = dir.join("system.toml");
        let missing_path = dir.join("does-not-exist.toml");

        // 1. Neither user nor system exists -> built-in default.
        let from_default =
            load_effective_bar_config_with_paths(None, Some(&user_path), &system_path)
                .expect("fallback to default should succeed");
        assert_eq!(from_default, BarConfig::default());

        // 2. System config present -> loaded when user config is absent.
        fs::write(&system_path, "position = \"bottom\"\nheight_px = 34\n")
            .expect("write system config");
        let from_system =
            load_effective_bar_config_with_paths(None, Some(&user_path), &system_path)
                .expect("system config should load");
        assert_eq!(from_system.position, BarPosition::Bottom);
        assert_eq!(from_system.height_px, 34);

        // 3. User config present -> overrides system config.
        fs::write(&user_path, "position = \"top\"\nheight_px = 38\n").expect("write user config");
        let from_user = load_effective_bar_config_with_paths(None, Some(&user_path), &system_path)
            .expect("user config should override system config");
        assert_eq!(from_user.position, BarPosition::Top);
        assert_eq!(from_user.height_px, 38);

        // 4. Explicit config -> overrides user and system config.
        fs::write(&explicit_path, "position = \"bottom\"\nheight_px = 42\n")
            .expect("write explicit config");
        let from_explicit = load_effective_bar_config_with_paths(
            Some(&explicit_path),
            Some(&user_path),
            &system_path,
        )
        .expect("explicit config should override user and system config");
        assert_eq!(from_explicit.position, BarPosition::Bottom);
        assert_eq!(from_explicit.height_px, 42);

        // 5. Missing explicit path -> error (never silently falls back).
        let missing_err = load_effective_bar_config_with_paths(
            Some(&missing_path),
            Some(&user_path),
            &system_path,
        );
        assert!(matches!(missing_err, Err(BarError::Io(_))));

        // 6. Malformed auto-loaded user TOML -> error (never silently falls back).
        fs::write(&user_path, "height_px = [not-an-int\n").expect("write malformed user config");
        let malformed_err =
            load_effective_bar_config_with_paths(None, Some(&user_path), &system_path);
        assert!(matches!(malformed_err, Err(BarError::Toml(_))));

        // 7. Out-of-bounds auto-loaded system config -> validation error.
        fs::remove_file(&user_path).expect("remove user config");
        fs::write(&system_path, "height_px = 999\n").expect("write invalid bounds system config");
        let bounds_err = load_effective_bar_config_with_paths(None, Some(&user_path), &system_path);
        assert!(matches!(bounds_err, Err(BarError::Validation(_))));

        let _ = fs::remove_dir_all(&dir);
    }
}
