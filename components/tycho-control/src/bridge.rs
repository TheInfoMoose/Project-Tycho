use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::compiler::load_effective_slots;
use crate::slots::SlotRegistry;
use crate::{ControlError, CONTROL_CONTRACT_VERSION};

/// Environment variable pointing to the active `tycho-compositor` Unix socket.
pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";

/// Wire protocol version for `tycho-compositor` IPC frames.
pub const COMPOSITOR_IPC_VERSION: u32 = 1;

/// Maximum permitted length (in bytes) for a single newline-delimited compositor IPC frame.
pub const MAX_IPC_LINE_BYTES: usize = 65_536;

/// Read and write timeout for compositor IPC socket operations.
const IPC_TIMEOUT: Duration = Duration::from_secs(2);

/// Maximum permitted audio volume percentage (matches `tycho-audio-ctl` 150% ceiling).
const MAX_AUDIO_VOLUME_PCT: u16 = 150;

/// Environment override keys honored by `tycho-input-apply` that must be scrubbed
/// when applying a live `input.conf` file so stale session exports never revert it.
pub const INPUT_OVERRIDE_ENV_VARS: [&str; 13] = [
    "TYCHO_XKB_RULES",
    "TYCHO_XKB_MODEL",
    "TYCHO_XKB_LAYOUT",
    "TYCHO_XKB_VARIANT",
    "TYCHO_XKB_OPTIONS",
    "TYCHO_KB_REPEAT_DELAY_MS",
    "TYCHO_KB_REPEAT_RATE",
    "TYCHO_POINTER_ACCEL_PROFILE",
    "TYCHO_POINTER_ACCEL_SPEED",
    "TYCHO_POINTER_NATURAL_SCROLL",
    "TYCHO_TOUCHPAD_TAP_TO_CLICK",
    "TYCHO_IME_ENABLE",
    "TYCHO_IME_BACKEND",
];

fn default_vrr_mode() -> String {
    "off".to_string()
}

fn default_vrr_support() -> String {
    "not-supported".to_string()
}

/// Live display output geometry and VRR/tearing state reported by `tycho-compositor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayOutputView {
    pub name: String,
    pub width: u32,
    pub height: u32,
    #[serde(default = "default_vrr_mode")]
    pub vrr_mode: String,
    #[serde(default = "default_vrr_support")]
    pub vrr_support: String,
    #[serde(default)]
    pub vrr_enabled: bool,
    #[serde(default)]
    pub allow_tearing: bool,
    #[serde(default)]
    pub tearing_supported: bool,
    #[serde(default)]
    pub tearing_active: bool,
}

/// Live PipeWire/WirePlumber audio sink state reported by `tycho-audio-ctl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioStatusView {
    pub volume_pct: u16,
    pub muted: bool,
    #[serde(default)]
    pub node_name: Option<String>,
    #[serde(default)]
    pub node_description: Option<String>,
}

/// Active and available power profiles reported by `tycho-power-session`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerProfileView {
    pub active: String,
    #[serde(default)]
    pub available: Vec<String>,
    #[serde(default)]
    pub backend: String,
}

/// Summarized network and Bluetooth status reported by `tycho-network-ctl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkSummaryView {
    #[serde(default)]
    pub active_ssid: Option<String>,
    #[serde(default)]
    pub link_count: usize,
    #[serde(default)]
    pub bluetooth_powered: bool,
    #[serde(default)]
    pub bluetooth_tui: String,
}

/// Installed VPN profile names reported by `tycho-network-ctl vpn list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpnProfilesView {
    #[serde(default)]
    pub wireguard: Vec<String>,
    #[serde(default)]
    pub openvpn: Vec<String>,
}

/// Summarized sharing and remote-desktop service status reported by `tycho-sharing-ctl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharingSummaryView {
    #[serde(default)]
    pub mdns_active: bool,
    #[serde(default)]
    pub wsdd_active: bool,
    #[serde(default)]
    pub remote_desktop_slot: String,
    #[serde(default)]
    pub remote_desktop_active: bool,
    #[serde(default)]
    pub ssh_active: bool,
    #[serde(default)]
    pub smb_active: bool,
}

/// Aggregated, gracefully degraded snapshot across all Project-Tycho subsystems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlSnapshot {
    pub version: u32,
    pub outputs: Vec<DisplayOutputView>,
    pub audio: Option<AudioStatusView>,
    pub power_profile: Option<PowerProfileView>,
    pub network: Option<NetworkSummaryView>,
    pub vpn_profiles: Option<VpnProfilesView>,
    pub sharing: Option<SharingSummaryView>,
    pub slots: SlotRegistry,
    pub warnings: Vec<String>,
}

/// Process-isolated subsystem control interface consumed by `tycho-control` CLI and UIs.
pub trait ControlBackend {
    fn snapshot(&self, config_dir: &Path) -> ControlSnapshot;
    fn set_output_vrr(&self, output: Option<&str>, mode: &str) -> Result<(), ControlError>;
    fn set_output_tearing(
        &self,
        output: Option<&str>,
        allow_tearing: bool,
    ) -> Result<(), ControlError>;
    fn set_audio_volume(&self, pct: u16) -> Result<AudioStatusView, ControlError>;
    fn toggle_audio_mute(&self) -> Result<AudioStatusView, ControlError>;
    fn set_power_profile(&self, profile: &str) -> Result<PowerProfileView, ControlError>;
    fn apply_input_config(&self, config_path: &Path) -> Result<(), ControlError>;
    fn set_bluetooth_power(&self, powered: bool) -> Result<(), ControlError>;
    fn import_vpn_file(&self, kind: &str, profile: &str, path: &Path) -> Result<(), ControlError>;
    fn set_sharing_mdns(&self, enabled: bool) -> Result<(), ControlError>;
    fn set_sharing_service(&self, unit: &str, enable: bool) -> Result<(), ControlError>;
    fn plan_sharing_firewall(&self, sharing_config: &Path) -> Result<String, ControlError>;
    fn apply_sharing_firewall(
        &self,
        sharing_config: &Path,
        confirmed: bool,
    ) -> Result<(), ControlError>;
}

/// Live subsystem backend communicating strictly over `TYCHO_COMPOSITOR_SOCK` and versioned CLIs.
#[derive(Debug, Clone)]
pub struct SystemControlBackend {
    pub compositor_socket: Option<PathBuf>,
    pub audio_bin: PathBuf,
    pub power_bin: PathBuf,
    pub input_bin: PathBuf,
    pub network_bin: PathBuf,
    pub sharing_bin: PathBuf,
}

impl Default for SystemControlBackend {
    fn default() -> Self {
        let compositor_socket = std::env::var_os(IPC_SOCKET_ENV)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        Self {
            compositor_socket,
            audio_bin: PathBuf::from("tycho-audio-ctl"),
            power_bin: PathBuf::from("tycho-power-session"),
            input_bin: PathBuf::from("tycho-input-apply"),
            network_bin: PathBuf::from("tycho-network-ctl"),
            sharing_bin: PathBuf::from("tycho-sharing-ctl"),
        }
    }
}

impl SystemControlBackend {
    pub fn new() -> Self {
        Self::default()
    }

    fn resolve_compositor_socket(&self) -> Result<PathBuf, ControlError> {
        if let Some(path) = &self.compositor_socket {
            return Ok(path.clone());
        }
        std::env::var_os(IPC_SOCKET_ENV)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| {
                ControlError::Ipc(format!(
                    "{IPC_SOCKET_ENV} is not set and no compositor socket path was configured"
                ))
            })
    }

    fn send_compositor_request(
        &self,
        command: CompositorIpcCommand<'_>,
    ) -> Result<CompositorIpcPayload, ControlError> {
        let socket_path = self.resolve_compositor_socket()?;
        let mut stream = UnixStream::connect(&socket_path).map_err(|err| {
            ControlError::Ipc(format!(
                "failed to connect to compositor socket '{}': {err}",
                socket_path.display()
            ))
        })?;
        stream
            .set_read_timeout(Some(IPC_TIMEOUT))
            .map_err(|err| ControlError::Ipc(format!("failed to set IPC read timeout: {err}")))?;
        stream
            .set_write_timeout(Some(IPC_TIMEOUT))
            .map_err(|err| ControlError::Ipc(format!("failed to set IPC write timeout: {err}")))?;

        let req = CompositorIpcRequest {
            version: COMPOSITOR_IPC_VERSION,
            command,
        };
        let mut encoded = serde_json::to_string(&req)?;
        encoded.push('\n');
        if encoded.len() > MAX_IPC_LINE_BYTES {
            return Err(ControlError::Ipc(format!(
                "compositor IPC request exceeds {MAX_IPC_LINE_BYTES} byte limit"
            )));
        }

        stream.write_all(encoded.as_bytes()).map_err(|err| {
            ControlError::Ipc(format!("failed to write compositor IPC request: {err}"))
        })?;
        stream.flush().map_err(|err| {
            ControlError::Ipc(format!("failed to flush compositor IPC request: {err}"))
        })?;

        let mut reader = BufReader::new(&stream).take((MAX_IPC_LINE_BYTES + 1) as u64);
        let mut line = Vec::new();
        let read_bytes = reader.read_until(b'\n', &mut line).map_err(|err| {
            ControlError::Ipc(format!("failed to read compositor IPC response: {err}"))
        })?;

        if read_bytes == 0 {
            return Err(ControlError::Ipc(
                "compositor IPC closed connection without sending a response".to_string(),
            ));
        }
        if line.len() > MAX_IPC_LINE_BYTES {
            return Err(ControlError::Ipc(format!(
                "compositor IPC response exceeded {MAX_IPC_LINE_BYTES} byte line limit"
            )));
        }

        let response_str = std::str::from_utf8(&line).map_err(|err| {
            ControlError::Ipc(format!("compositor IPC response is not valid UTF-8: {err}"))
        })?;
        let response: CompositorIpcResponse = serde_json::from_str(response_str.trim())?;
        match response {
            CompositorIpcResponse::Ok { version, payload } => {
                if version != COMPOSITOR_IPC_VERSION {
                    return Err(ControlError::Ipc(format!(
                        "unsupported compositor IPC response version {version} (expected {COMPOSITOR_IPC_VERSION})"
                    )));
                }
                Ok(payload)
            }
            CompositorIpcResponse::Error {
                version,
                code,
                message,
            } => Err(ControlError::Ipc(format!(
                "compositor IPC error (v{version}, {code}): {message}"
            ))),
        }
    }

    fn query_outputs(&self) -> Result<Vec<DisplayOutputView>, ControlError> {
        match self.send_compositor_request(CompositorIpcCommand::GetOutputs)? {
            CompositorIpcPayload::Outputs(outputs) => Ok(outputs),
            other => Err(ControlError::Ipc(format!(
                "unexpected compositor IPC payload for GetOutputs: {other:?}"
            ))),
        }
    }

    fn run_command(
        mut cmd: Command,
        program: String,
        args: &[&str],
    ) -> Result<String, ControlError> {
        let output = cmd.output().map_err(|source| ControlError::CommandSpawn {
            program: program.clone(),
            source,
        })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let command = if args.is_empty() {
                program
            } else {
                format!("{program} {}", args.join(" "))
            };
            return Err(ControlError::CommandFailed {
                command,
                code: output.status.code(),
                stderr,
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn run_cli(
        &self,
        bin: &Path,
        args: &[&str],
        envs: &[(&str, &Path)],
    ) -> Result<String, ControlError> {
        let program = bin.display().to_string();
        let mut cmd = Command::new(bin);
        cmd.args(args);
        for (key, val) in envs {
            cmd.env(key, val);
        }
        Self::run_command(cmd, program, args)
    }

    fn build_input_apply_command(&self, config_path: &Path) -> Command {
        let mut cmd = Command::new(&self.input_bin);
        for key in INPUT_OVERRIDE_ENV_VARS {
            cmd.env_remove(key);
        }
        cmd.env("TYCHO_INPUT_CONFIG", config_path);
        cmd
    }

    fn query_audio(&self) -> Result<AudioStatusView, ControlError> {
        let stdout = self.run_cli(&self.audio_bin, &["status"], &[])?;
        Ok(serde_json::from_str(stdout.trim())?)
    }

    fn query_power_profile(&self) -> Result<PowerProfileView, ControlError> {
        let stdout = self.run_cli(&self.power_bin, &["--profile", "get"], &[])?;
        let wire: WirePowerProfileStatus = serde_json::from_str(stdout.trim())?;
        Ok(wire.into())
    }

    fn query_network(&self) -> Result<NetworkSummaryView, ControlError> {
        let stdout = self.run_cli(&self.network_bin, &["status"], &[])?;
        let wire: WireNetworkSnapshot = serde_json::from_str(stdout.trim())?;
        Ok(wire.into())
    }

    fn query_vpn_profiles(&self) -> Result<VpnProfilesView, ControlError> {
        let stdout = self.run_cli(&self.network_bin, &["vpn", "list"], &[])?;
        Ok(serde_json::from_str(stdout.trim())?)
    }

    fn query_sharing(&self) -> Result<SharingSummaryView, ControlError> {
        let stdout = self.run_cli(&self.sharing_bin, &["status"], &[])?;
        let wire: WireSharingSnapshot = serde_json::from_str(stdout.trim())?;
        Ok(wire.into())
    }
}

/// Validates and builds the argv for `tycho-sharing-ctl firewall apply`.
///
/// Refuses to produce an apply command unless `confirmed == true`.
pub fn build_sharing_firewall_apply_args(
    sharing_config: &Path,
    confirmed: bool,
) -> Result<Vec<String>, ControlError> {
    if !confirmed {
        return Err(ControlError::Validation(
            "applying sharing firewall rules requires explicit confirmation (confirmed = true)"
                .to_string(),
        ));
    }
    let config_str = validate_path_arg("sharing_config", sharing_config)?;
    Ok(vec![
        "firewall".to_string(),
        "apply".to_string(),
        "--config".to_string(),
        config_str,
        "--confirm".to_string(),
    ])
}

fn validate_optional_output(output: Option<&str>) -> Result<(), ControlError> {
    if let Some(name) = output {
        if name.is_empty()
            || name
                .chars()
                .any(|c| c.is_whitespace() || c.is_ascii_control())
        {
            return Err(ControlError::Validation(format!(
                "invalid output name '{name}'"
            )));
        }
    }
    Ok(())
}

fn validate_vrr_mode(mode: &str) -> Result<(), ControlError> {
    if !matches!(mode, "off" | "on" | "fullscreen-only") {
        return Err(ControlError::Validation(format!(
            "invalid VRR mode '{mode}' (expected one of: off, on, fullscreen-only)"
        )));
    }
    Ok(())
}

fn validate_power_profile(profile: &str) -> Result<(), ControlError> {
    if !matches!(profile, "performance" | "balanced" | "power-saver") {
        return Err(ControlError::Validation(format!(
            "invalid power profile '{profile}' (expected one of: performance, balanced, power-saver)"
        )));
    }
    Ok(())
}

fn validate_vpn_kind(kind: &str) -> Result<(), ControlError> {
    if !matches!(kind, "wireguard" | "openvpn") {
        return Err(ControlError::Validation(format!(
            "invalid VPN kind '{kind}' (expected 'wireguard' or 'openvpn')"
        )));
    }
    Ok(())
}

fn validate_vpn_profile_name(profile: &str) -> Result<(), ControlError> {
    if profile.is_empty() || profile.len() > 64 {
        return Err(ControlError::Validation(format!(
            "VPN profile name '{profile}' must be 1..=64 bytes"
        )));
    }
    if profile.starts_with('-') {
        return Err(ControlError::Validation(format!(
            "VPN profile name '{profile}' cannot start with '-'"
        )));
    }
    if !profile
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(ControlError::Validation(format!(
            "VPN profile name '{profile}' must contain only ASCII alphanumeric, '_', or '-'"
        )));
    }
    Ok(())
}

fn validate_path_arg(label: &str, path: &Path) -> Result<String, ControlError> {
    let raw = path
        .to_str()
        .ok_or_else(|| ControlError::Validation(format!("{label} path must be valid UTF-8")))?;
    if raw.trim().is_empty() || raw.chars().any(|c| c == '\0' || c.is_ascii_control()) {
        return Err(ControlError::Validation(format!(
            "{label} path cannot be empty or contain control characters"
        )));
    }
    Ok(raw.to_string())
}

fn validate_unit_name(unit: &str) -> Result<(), ControlError> {
    if unit.is_empty()
        || unit.starts_with('-')
        || unit
            .chars()
            .any(|c| c.is_whitespace() || c.is_ascii_control())
    {
        return Err(ControlError::Validation(format!(
            "invalid systemd unit name '{unit}'"
        )));
    }
    Ok(())
}

impl ControlBackend for SystemControlBackend {
    fn snapshot(&self, config_dir: &Path) -> ControlSnapshot {
        let mut warnings = Vec::new();

        let outputs = match self.query_outputs() {
            Ok(outputs) => outputs,
            Err(err) => {
                warnings.push(format!("compositor: {err}"));
                Vec::new()
            }
        };

        let audio = match self.query_audio() {
            Ok(audio) => Some(audio),
            Err(err) => {
                warnings.push(format!("audio: {err}"));
                None
            }
        };

        let power_profile = match self.query_power_profile() {
            Ok(profile) => Some(profile),
            Err(err) => {
                warnings.push(format!("power: {err}"));
                None
            }
        };

        let network = match self.query_network() {
            Ok(network) => Some(network),
            Err(err) => {
                warnings.push(format!("network: {err}"));
                None
            }
        };

        let vpn_profiles = match self.query_vpn_profiles() {
            Ok(vpn) => Some(vpn),
            Err(err) => {
                warnings.push(format!("vpn: {err}"));
                None
            }
        };

        let sharing = match self.query_sharing() {
            Ok(sharing) => Some(sharing),
            Err(err) => {
                warnings.push(format!("sharing: {err}"));
                None
            }
        };

        let slots = match load_effective_slots(config_dir) {
            Ok(slots) => slots,
            Err(err) => {
                warnings.push(format!("slots: {err}"));
                SlotRegistry::default()
            }
        };

        ControlSnapshot {
            version: CONTROL_CONTRACT_VERSION,
            outputs,
            audio,
            power_profile,
            network,
            vpn_profiles,
            sharing,
            slots,
            warnings,
        }
    }

    fn set_output_vrr(&self, output: Option<&str>, mode: &str) -> Result<(), ControlError> {
        validate_optional_output(output)?;
        validate_vrr_mode(mode)?;
        match self.send_compositor_request(CompositorIpcCommand::SetOutputVrr { output, mode })? {
            CompositorIpcPayload::Ack => Ok(()),
            other => Err(ControlError::Ipc(format!(
                "unexpected compositor IPC payload for SetOutputVrr: {other:?}"
            ))),
        }
    }

    fn set_output_tearing(
        &self,
        output: Option<&str>,
        allow_tearing: bool,
    ) -> Result<(), ControlError> {
        validate_optional_output(output)?;
        match self.send_compositor_request(CompositorIpcCommand::SetOutputTearing {
            output,
            allow_tearing,
        })? {
            CompositorIpcPayload::Ack => Ok(()),
            other => Err(ControlError::Ipc(format!(
                "unexpected compositor IPC payload for SetOutputTearing: {other:?}"
            ))),
        }
    }

    fn set_audio_volume(&self, pct: u16) -> Result<AudioStatusView, ControlError> {
        if pct > MAX_AUDIO_VOLUME_PCT {
            return Err(ControlError::Validation(format!(
                "audio volume {pct}% exceeds maximum permitted {MAX_AUDIO_VOLUME_PCT}%"
            )));
        }
        let pct_str = pct.to_string();
        let stdout = self.run_cli(&self.audio_bin, &["set", &pct_str], &[])?;
        Ok(serde_json::from_str(stdout.trim())?)
    }

    fn toggle_audio_mute(&self) -> Result<AudioStatusView, ControlError> {
        let stdout = self.run_cli(&self.audio_bin, &["toggle-mute"], &[])?;
        Ok(serde_json::from_str(stdout.trim())?)
    }

    fn set_power_profile(&self, profile: &str) -> Result<PowerProfileView, ControlError> {
        validate_power_profile(profile)?;
        let stdout = self.run_cli(&self.power_bin, &["--profile", "set", profile], &[])?;
        let wire: WirePowerProfileStatus = serde_json::from_str(stdout.trim())?;
        Ok(wire.into())
    }

    fn apply_input_config(&self, config_path: &Path) -> Result<(), ControlError> {
        let _ = validate_path_arg("input_config", config_path)?;
        let cmd = self.build_input_apply_command(config_path);
        let program = self.input_bin.display().to_string();
        Self::run_command(cmd, program, &[])?;
        Ok(())
    }

    fn set_bluetooth_power(&self, powered: bool) -> Result<(), ControlError> {
        let state = if powered { "on" } else { "off" };
        self.run_cli(&self.network_bin, &["bt", "power", state], &[])?;
        Ok(())
    }

    fn import_vpn_file(&self, kind: &str, profile: &str, path: &Path) -> Result<(), ControlError> {
        validate_vpn_kind(kind)?;
        validate_vpn_profile_name(profile)?;
        let path_str = validate_path_arg("vpn_file", path)?;
        self.run_cli(
            &self.network_bin,
            &["vpn", "import-file", kind, profile, &path_str],
            &[],
        )?;
        Ok(())
    }

    fn set_sharing_mdns(&self, enabled: bool) -> Result<(), ControlError> {
        let state = if enabled { "on" } else { "off" };
        self.run_cli(&self.sharing_bin, &["set-mdns", state], &[])?;
        Ok(())
    }

    fn set_sharing_service(&self, unit: &str, enable: bool) -> Result<(), ControlError> {
        validate_unit_name(unit)?;
        let action = if enable { "enable" } else { "disable" };
        self.run_cli(&self.sharing_bin, &["service", unit, action], &[])?;
        Ok(())
    }

    fn plan_sharing_firewall(&self, sharing_config: &Path) -> Result<String, ControlError> {
        let config_str = validate_path_arg("sharing_config", sharing_config)?;
        self.run_cli(
            &self.sharing_bin,
            &["firewall", "plan", "--config", &config_str],
            &[],
        )
    }

    fn apply_sharing_firewall(
        &self,
        sharing_config: &Path,
        confirmed: bool,
    ) -> Result<(), ControlError> {
        let args = build_sharing_firewall_apply_args(sharing_config, confirmed)?;
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.run_cli(&self.sharing_bin, &arg_refs, &[])?;
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct CompositorIpcRequest<'a> {
    version: u32,
    command: CompositorIpcCommand<'a>,
}

#[derive(Debug, Serialize)]
enum CompositorIpcCommand<'a> {
    GetOutputs,
    SetOutputVrr {
        output: Option<&'a str>,
        mode: &'a str,
    },
    SetOutputTearing {
        output: Option<&'a str>,
        allow_tearing: bool,
    },
}

#[derive(Debug, Deserialize)]
enum CompositorIpcPayload {
    Outputs(Vec<DisplayOutputView>),
    Ack,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
enum CompositorIpcResponse {
    Ok {
        version: u32,
        payload: CompositorIpcPayload,
    },
    Error {
        version: u32,
        code: String,
        message: String,
    },
}

#[derive(Debug, Deserialize)]
struct WirePowerProfileStatus {
    profile: String,
    #[serde(default)]
    available: Vec<String>,
    #[serde(default)]
    backend: String,
}

impl From<WirePowerProfileStatus> for PowerProfileView {
    fn from(wire: WirePowerProfileStatus) -> Self {
        Self {
            active: wire.profile,
            available: wire.available,
            backend: wire.backend,
        }
    }
}

#[derive(Debug, Deserialize)]
struct WireNetworkLink {}

#[derive(Debug, Deserialize)]
struct WireBluetoothStatus {
    #[serde(default)]
    powered: bool,
    #[serde(default)]
    tui_command: String,
}

#[derive(Debug, Deserialize)]
struct WireNetworkSnapshot {
    #[serde(default)]
    links: Vec<WireNetworkLink>,
    #[serde(default)]
    active_ssid: Option<String>,
    bluetooth: WireBluetoothStatus,
}

impl From<WireNetworkSnapshot> for NetworkSummaryView {
    fn from(wire: WireNetworkSnapshot) -> Self {
        Self {
            active_ssid: wire.active_ssid,
            link_count: wire.links.len(),
            bluetooth_powered: wire.bluetooth.powered,
            bluetooth_tui: wire.bluetooth.tui_command,
        }
    }
}

#[derive(Debug, Deserialize)]
struct WireServiceStatus {
    #[serde(default)]
    active: bool,
}

#[derive(Debug, Deserialize)]
struct WireSharingSnapshot {
    #[serde(default)]
    mdns_active: bool,
    wsdd: WireServiceStatus,
    #[serde(default)]
    remote_desktop_slot: String,
    #[serde(default)]
    remote_desktop_active: bool,
    sshd: WireServiceStatus,
    smbd: WireServiceStatus,
}

impl From<WireSharingSnapshot> for SharingSummaryView {
    fn from(wire: WireSharingSnapshot) -> Self {
        Self {
            mdns_active: wire.mdns_active,
            wsdd_active: wire.wsdd.active,
            remote_desktop_slot: wire.remote_desktop_slot,
            remote_desktop_active: wire.remote_desktop_active,
            ssh_active: wire.sshd.active,
            smb_active: wire.smbd.active,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let pid = std::process::id();
        let seq = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tycho-control-bridge-{label}-{pid}-{seq}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn bridge_compositor_ipc_roundtrip_and_snapshot_graceful_degradation() {
        let dir = temp_dir("ipc");
        let sock_path = dir.join("compositor.sock");
        let listener = UnixListener::bind(&sock_path).expect("bind mock compositor socket");

        let server = thread::spawn(move || {
            let mut received = Vec::new();
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().expect("accept IPC client");
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut line = String::new();
                reader.read_line(&mut line).expect("read request line");
                let req: serde_json::Value =
                    serde_json::from_str(line.trim()).expect("parse request JSON");
                assert_eq!(req["version"], 1);
                received.push(req.clone());

                let reply = if req["command"] == "GetOutputs" {
                    serde_json::json!({
                        "Ok": {
                            "version": 1,
                            "payload": {
                                "Outputs": [{
                                    "name": "DP-1",
                                    "width": 5120,
                                    "height": 1440,
                                    "usable_area": { "x": 0, "y": 32, "width": 5120, "height": 1408 },
                                    "vrr_mode": "fullscreen-only",
                                    "vrr_support": "supported",
                                    "vrr_enabled": true,
                                    "allow_tearing": true,
                                    "tearing_supported": true,
                                    "tearing_active": false
                                }]
                            }
                        }
                    })
                } else {
                    serde_json::json!({
                        "Ok": {
                            "version": 1,
                            "payload": "Ack"
                        }
                    })
                };

                let mut encoded = serde_json::to_string(&reply).expect("serialize reply");
                encoded.push('\n');
                stream
                    .write_all(encoded.as_bytes())
                    .expect("write reply line");
                stream.flush().expect("flush reply");
            }
            received
        });

        let missing_bin = dir.join("nonexistent-subsystem-bin");
        let backend = SystemControlBackend {
            compositor_socket: Some(sock_path.clone()),
            audio_bin: missing_bin.clone(),
            power_bin: missing_bin.clone(),
            input_bin: missing_bin.clone(),
            network_bin: missing_bin.clone(),
            sharing_bin: missing_bin,
        };

        let snapshot = backend.snapshot(&dir);
        assert_eq!(snapshot.version, CONTROL_CONTRACT_VERSION);
        assert_eq!(snapshot.outputs.len(), 1);
        assert_eq!(snapshot.outputs[0].name, "DP-1");
        assert_eq!(snapshot.outputs[0].width, 5120);
        assert_eq!(snapshot.outputs[0].height, 1440);
        assert_eq!(snapshot.outputs[0].vrr_mode, "fullscreen-only");
        assert_eq!(snapshot.outputs[0].vrr_support, "supported");
        assert!(snapshot.outputs[0].vrr_enabled);
        assert!(snapshot.outputs[0].allow_tearing);
        assert!(snapshot.outputs[0].tearing_supported);
        assert!(!snapshot.outputs[0].tearing_active);

        assert_eq!(snapshot.slots, SlotRegistry::default());
        assert!(snapshot.audio.is_none());
        assert!(snapshot.power_profile.is_none());
        assert!(snapshot.network.is_none());
        assert!(snapshot.vpn_profiles.is_none());
        assert!(snapshot.sharing.is_none());
        assert!(!snapshot.warnings.is_empty());
        assert!(snapshot.warnings.len() >= 5);

        backend
            .set_output_vrr(Some("DP-1"), "fullscreen-only")
            .expect("set_output_vrr should succeed");
        backend
            .set_output_tearing(Some("DP-1"), true)
            .expect("set_output_tearing should succeed");

        // Validation errors do not hit the socket
        assert!(matches!(
            backend.set_output_vrr(Some("DP-1"), "invalid-mode"),
            Err(ControlError::Validation(_))
        ));

        let received = server.join().expect("mock compositor thread");
        assert_eq!(received.len(), 3);
        assert_eq!(received[0]["command"], "GetOutputs");
        assert_eq!(
            received[1]["command"],
            serde_json::json!({
                "SetOutputVrr": {
                    "output": "DP-1",
                    "mode": "fullscreen-only"
                }
            })
        );
        assert_eq!(
            received[2]["command"],
            serde_json::json!({
                "SetOutputTearing": {
                    "output": "DP-1",
                    "allow_tearing": true
                }
            })
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bridge_firewall_apply_enforces_explicit_confirmation() {
        let dir = temp_dir("firewall");
        let sharing_config = dir.join("sharing.toml");

        let backend = SystemControlBackend {
            compositor_socket: None,
            audio_bin: dir.join("missing"),
            power_bin: dir.join("missing"),
            input_bin: dir.join("missing"),
            network_bin: dir.join("missing"),
            sharing_bin: dir.join("missing-sharing-ctl"),
        };

        // Must fail with Validation before spawning any process
        let err = backend
            .apply_sharing_firewall(&sharing_config, false)
            .expect_err("unconfirmed firewall apply must fail");
        assert!(matches!(err, ControlError::Validation(_)));

        // Command builder for confirmed = true produces exact argv
        let args = build_sharing_firewall_apply_args(&sharing_config, true)
            .expect("confirmed firewall apply args");
        assert_eq!(
            args,
            vec![
                "firewall".to_string(),
                "apply".to_string(),
                "--config".to_string(),
                sharing_config.display().to_string(),
                "--confirm".to_string(),
            ]
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_input_config_scrubs_inherited_tycho_input_env_vars() {
        use std::collections::HashMap;
        use std::ffi::{OsStr, OsString};
        use std::os::unix::fs::PermissionsExt;

        struct EnvRestoreGuard(Vec<(&'static str, Option<OsString>)>);
        impl Drop for EnvRestoreGuard {
            fn drop(&mut self) {
                for (key, prev) in &self.0 {
                    match prev {
                        Some(val) => std::env::set_var(key, val),
                        None => std::env::remove_var(key),
                    }
                }
            }
        }

        let dir = temp_dir("input-env-scrub");
        let config_path = dir.join("input.conf");
        fs::write(&config_path, "TYCHO_XKB_LAYOUT=\"us\"\n").expect("write mock input.conf");
        let dump_path = dir.join("observed-config-path");
        let mock_bin = dir.join("mock-input-apply");

        let mut script = String::from("#!/bin/sh\nset -eu\n");
        for key in INPUT_OVERRIDE_ENV_VARS {
            script.push_str(&format!(
                "if [ -n \"${{{key}+x}}\" ]; then echo \"leaked:{key}\" >&2; exit 11; fi\n"
            ));
        }
        script.push_str(&format!(
            "printf '%s' \"${{TYCHO_INPUT_CONFIG:-}}\" > '{}'\n",
            dump_path.display()
        ));
        fs::write(&mock_bin, script).expect("write mock input_bin script");
        let mut perms = fs::metadata(&mock_bin)
            .expect("stat mock input_bin")
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&mock_bin, perms).expect("chmod mock input_bin");

        let backend = SystemControlBackend {
            compositor_socket: None,
            audio_bin: dir.join("missing"),
            power_bin: dir.join("missing"),
            input_bin: mock_bin,
            network_bin: dir.join("missing"),
            sharing_bin: dir.join("missing"),
        };

        // Verify Command::get_envs explicitly removes every key in INPUT_OVERRIDE_ENV_VARS
        // and sets TYCHO_INPUT_CONFIG to config_path.
        let cmd = backend.build_input_apply_command(&config_path);
        let env_map: HashMap<&OsStr, Option<&OsStr>> = cmd.get_envs().collect();
        for key in INPUT_OVERRIDE_ENV_VARS {
            assert_eq!(
                env_map.get(OsStr::new(key)),
                Some(&None),
                "expected Command to explicitly env_remove {key}"
            );
        }
        assert_eq!(
            env_map.get(OsStr::new("TYCHO_INPUT_CONFIG")),
            Some(&Some(config_path.as_os_str()))
        );

        // Export all 13 override vars in the parent process and verify the child script
        // observes all 13 unset while receiving TYCHO_INPUT_CONFIG.
        let saved: Vec<(&'static str, Option<OsString>)> = INPUT_OVERRIDE_ENV_VARS
            .iter()
            .map(|&key| (key, std::env::var_os(key)))
            .collect();
        let _guard = EnvRestoreGuard(saved);
        for key in INPUT_OVERRIDE_ENV_VARS {
            std::env::set_var(key, "stale-session-override");
        }

        backend
            .apply_input_config(&config_path)
            .expect("apply_input_config should scrub inherited TYCHO_* input env vars");

        let observed = fs::read_to_string(&dump_path).expect("read observed TYCHO_INPUT_CONFIG");
        assert_eq!(observed, config_path.display().to_string());

        let _ = fs::remove_dir_all(&dir);
    }
}
