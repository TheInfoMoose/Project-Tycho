use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{OsdEvent, PowerError, PowerSessionConfig};

/// Current version of the `PowerProfileStatus` JSON contract.
pub const POWER_PROFILE_CONTRACT_VERSION: u32 = 1;

/// Current version of the `TYCHO_COMPOSITOR_SOCK` newline-delimited JSON protocol.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// Environment variable pointing to the active `tycho-compositor` Unix socket.
pub const IPC_SOCKET_ENV: &str = "TYCHO_COMPOSITOR_SOCK";

/// Maximum permitted length (in bytes) for a single newline-delimited IPC frame.
pub const MAX_IPC_LINE_BYTES: usize = 65_536;

const IPC_IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Power and session lifecycle actions exposed to CLI and Phase 3B GTK 4 popup UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PowerAction {
    Lock,
    Suspend,
    Logout,
    Reboot,
    Shutdown,
    FullPowerMenu,
}

impl PowerAction {
    /// All supported actions in canonical menu order.
    pub const ALL: [Self; 6] = [
        Self::Lock,
        Self::Suspend,
        Self::Logout,
        Self::Reboot,
        Self::Shutdown,
        Self::FullPowerMenu,
    ];

    /// Returns the stable CLI/config identifier for this action.
    pub const fn as_id(self) -> &'static str {
        match self {
            Self::Lock => "lock",
            Self::Suspend => "suspend",
            Self::Logout => "logout",
            Self::Reboot => "reboot",
            Self::Shutdown => "shutdown",
            Self::FullPowerMenu => "full-power-menu",
        }
    }

    /// Returns UI metadata for this action without coupling to any GUI toolkit.
    pub const fn descriptor(self) -> PowerActionDescriptor {
        match self {
            Self::Lock => PowerActionDescriptor {
                id: "lock",
                label: "Lock Screen",
                icon_name: "system-lock-screen-symbolic",
                danger: false,
            },
            Self::Suspend => PowerActionDescriptor {
                id: "suspend",
                label: "Suspend",
                icon_name: "weather-clear-night-symbolic",
                danger: false,
            },
            Self::Logout => PowerActionDescriptor {
                id: "logout",
                label: "Log Out",
                icon_name: "system-log-out-symbolic",
                danger: false,
            },
            Self::Reboot => PowerActionDescriptor {
                id: "reboot",
                label: "Reboot",
                icon_name: "system-reboot-symbolic",
                danger: true,
            },
            Self::Shutdown => PowerActionDescriptor {
                id: "shutdown",
                label: "Shut Down",
                icon_name: "system-shutdown-symbolic",
                danger: true,
            },
            Self::FullPowerMenu => PowerActionDescriptor {
                id: "full-power-menu",
                label: "Full Power Screen",
                icon_name: "view-grid-symbolic",
                danger: false,
            },
        }
    }

    /// Returns `true` when this action is destructive and should prompt for confirmation.
    pub const fn requires_confirmation(self) -> bool {
        matches!(self, Self::Suspend | Self::Reboot | Self::Shutdown)
    }

    /// Returns descriptors for every power action in canonical menu order.
    pub fn all_descriptors() -> Vec<PowerActionDescriptor> {
        Self::ALL.into_iter().map(Self::descriptor).collect()
    }
}

impl FromStr for PowerAction {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "lock" => Ok(Self::Lock),
            "suspend" => Ok(Self::Suspend),
            "logout" => Ok(Self::Logout),
            "reboot" => Ok(Self::Reboot),
            "shutdown" => Ok(Self::Shutdown),
            "full-power-menu" => Ok(Self::FullPowerMenu),
            other => Err(format!("unknown power action `{other}`")),
        }
    }
}

/// Toolkit-agnostic descriptor for rendering power actions in a shell menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PowerActionDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub icon_name: &'static str,
    pub danger: bool,
}

/// System power profile tiers per D9 (`Performance`, `Balanced`, `Power Saver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PowerProfile {
    Performance,
    Balanced,
    PowerSaver,
}

impl PowerProfile {
    /// All supported power profiles in canonical order.
    pub const ALL: [Self; 3] = [Self::Performance, Self::Balanced, Self::PowerSaver];

    /// Returns the stable CLI/config identifier for this profile.
    pub const fn as_id(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::Balanced => "balanced",
            Self::PowerSaver => "power-saver",
        }
    }

    /// Returns the human-readable UI label for this profile.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Balanced => "Balanced",
            Self::PowerSaver => "Power Saver",
        }
    }

    /// Returns the Linux ACPI `platform_profile` sysfs token for this profile.
    pub const fn as_sysfs_name(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::Balanced => "balanced",
            Self::PowerSaver => "low-power",
        }
    }

    /// Returns the next profile in canonical cycle order.
    pub const fn next(self) -> Self {
        match self {
            Self::Performance => Self::Balanced,
            Self::Balanced => Self::PowerSaver,
            Self::PowerSaver => Self::Performance,
        }
    }
}

impl FromStr for PowerProfile {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "performance" => Ok(Self::Performance),
            "balanced" => Ok(Self::Balanced),
            "power-saver" | "low-power" => Ok(Self::PowerSaver),
            other => Err(format!("unknown power profile `{other}`")),
        }
    }
}

/// Backend selection strategy for reading and setting system power profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PowerProfileBackendKind {
    #[default]
    Auto,
    PowerProfilesCtl,
    Sysfs,
}

/// Versioned JSON status payload for system power profile queries and updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerProfileStatus {
    pub version: u32,
    pub profile: PowerProfile,
    pub backend: String,
    pub available: Vec<PowerProfile>,
}

/// Hardware media, audio, brightness, lid-switch, and power-profile keys handled by `power-session`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HardwareKey {
    VolumeUp,
    VolumeDown,
    VolumeMute,
    MicMute,
    BrightnessUp,
    BrightnessDown,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    LidClose,
    PowerProfileCycle,
}

impl FromStr for HardwareKey {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "volume-up" => Ok(Self::VolumeUp),
            "volume-down" => Ok(Self::VolumeDown),
            "volume-mute" => Ok(Self::VolumeMute),
            "mic-mute" => Ok(Self::MicMute),
            "brightness-up" => Ok(Self::BrightnessUp),
            "brightness-down" => Ok(Self::BrightnessDown),
            "media-play-pause" => Ok(Self::MediaPlayPause),
            "media-next" => Ok(Self::MediaNext),
            "media-prev" => Ok(Self::MediaPrev),
            "lid-close" => Ok(Self::LidClose),
            "power-profile-cycle" => Ok(Self::PowerProfileCycle),
            other => Err(format!("unknown hardware key `{other}`")),
        }
    }
}

#[derive(Debug, Serialize)]
struct ExitSessionRequest {
    version: u32,
    command: &'static str,
}

#[derive(Debug, Deserialize)]
enum IpcResponse {
    Ok {},
    Error { code: String, message: String },
}

/// Sends `{"version":1,"command":"ExitSession"}\n` over `TYCHO_COMPOSITOR_SOCK`.
///
/// Reads a single bounded response line (`<= 65_536` bytes) and succeeds only on `IpcResponse::Ok`.
pub fn send_exit_session(socket_path: &Path) -> Result<(), PowerError> {
    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_read_timeout(Some(IPC_IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IPC_IO_TIMEOUT))?;

    let request = ExitSessionRequest {
        version: IPC_PROTOCOL_VERSION,
        command: "ExitSession",
    };
    let mut payload = serde_json::to_vec(&request)?;
    if payload.len() > MAX_IPC_LINE_BYTES {
        return Err(PowerError::FrameTooLarge);
    }
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()?;

    let mut reader = BufReader::new(stream.take((MAX_IPC_LINE_BYTES + 2) as u64));
    let mut line = String::new();
    let n = reader.read_line(&mut line)?;
    if n == 0 {
        return Err(PowerError::Io(io::Error::new(
            ErrorKind::UnexpectedEof,
            "compositor IPC server closed connection before responding",
        )));
    }
    let has_newline = line.ends_with('\n');
    let frame = line.trim_end_matches(['\r', '\n']);
    if frame.len() > MAX_IPC_LINE_BYTES || (!has_newline && line.len() > MAX_IPC_LINE_BYTES) {
        return Err(PowerError::FrameTooLarge);
    }

    match serde_json::from_str::<IpcResponse>(frame)? {
        IpcResponse::Ok { .. } => Ok(()),
        IpcResponse::Error { code, message, .. } => {
            Err(PowerError::CompositorIpcError { code, message })
        }
    }
}

#[derive(Debug, Deserialize)]
struct AudioStatusPayload {
    volume_pct: u16,
    muted: bool,
}

/// Parses `brightnessctl -m` CSV (`device,class,cur,pct%,max`) into a brightness percentage.
pub fn parse_brightnessctl_machine_output(output: &str) -> Result<u16, PowerError> {
    let line = output
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .ok_or_else(|| PowerError::ParseOutput("empty output from brightnessctl -m".to_owned()))?;

    let fields: Vec<&str> = line.split(',').collect();
    if fields.len() < 4 {
        return Err(PowerError::ParseOutput(format!(
            "expected at least 4 comma-separated fields in brightnessctl -m output `{line}`"
        )));
    }

    let pct_field = fields[3].trim();
    let numeric = pct_field.strip_suffix('%').ok_or_else(|| {
        PowerError::ParseOutput(format!(
            "missing `%` suffix in brightnessctl percentage `{pct_field}`"
        ))
    })?;

    numeric.parse::<u16>().map_err(|_| {
        PowerError::ParseOutput(format!(
            "invalid brightness percentage `{pct_field}` in `{line}`"
        ))
    })
}

/// Injectable execution boundary for external commands, compositor IPC, and sysfs I/O.
pub trait ActionRunner {
    fn run_output(&mut self, program: &str, args: &[&str]) -> Result<String, PowerError>;
    fn spawn_detached(&mut self, program: &str, args: &[&str]) -> Result<(), PowerError>;
    fn exit_compositor(&mut self, socket_path: &Path) -> Result<(), PowerError>;

    fn read_file(&mut self, path: &Path) -> Result<String, PowerError> {
        Ok(fs::read_to_string(path)?)
    }

    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), PowerError> {
        fs::write(path, content)?;
        Ok(())
    }
}

/// Production [`ActionRunner`] invoking real system binaries and Unix IPC sockets.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemActionRunner;

impl ActionRunner for SystemActionRunner {
    fn run_output(&mut self, program: &str, args: &[&str]) -> Result<String, PowerError> {
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|source| PowerError::CommandSpawn {
                program: program.to_owned(),
                source,
            })?;

        if !output.status.success() {
            let cmd = if args.is_empty() {
                program.to_owned()
            } else {
                format!("{program} {}", args.join(" "))
            };
            return Err(PowerError::CommandFailed {
                command: cmd,
                code: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn spawn_detached(&mut self, program: &str, args: &[&str]) -> Result<(), PowerError> {
        let _child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|source| PowerError::CommandSpawn {
                program: program.to_owned(),
                source,
            })?;
        Ok(())
    }

    fn exit_compositor(&mut self, socket_path: &Path) -> Result<(), PowerError> {
        send_exit_session(socket_path)
    }
}

/// Dispatches power actions and hardware keys through an injectable [`ActionRunner`].
pub struct PowerDispatcher<R: ActionRunner> {
    config: PowerSessionConfig,
    runner: R,
}

impl<R: ActionRunner> PowerDispatcher<R> {
    /// Creates a new dispatcher using `config` and `runner`.
    pub fn new(config: PowerSessionConfig, runner: R) -> Self {
        Self { config, runner }
    }

    /// Returns a reference to the active configuration.
    pub fn config(&self) -> &PowerSessionConfig {
        &self.config
    }

    /// Returns a reference to the underlying runner.
    pub fn runner(&self) -> &R {
        &self.runner
    }

    /// Consumes the dispatcher and returns the underlying runner.
    pub fn into_runner(self) -> R {
        self.runner
    }

    /// Executes a power/session lifecycle action.
    pub fn execute_action(
        &mut self,
        action: PowerAction,
        compositor_socket: Option<&Path>,
    ) -> Result<(), PowerError> {
        match action {
            PowerAction::Lock => spawn_configured_command(
                &mut self.runner,
                "lock_command",
                &self.config.lock_command,
            ),
            PowerAction::Suspend => {
                self.runner.run_output("systemctl", &["suspend"])?;
                Ok(())
            }
            PowerAction::Reboot => {
                self.runner.run_output("systemctl", &["reboot"])?;
                Ok(())
            }
            PowerAction::Shutdown => {
                self.runner.run_output("systemctl", &["poweroff"])?;
                Ok(())
            }
            PowerAction::Logout => {
                let socket_path = compositor_socket.ok_or(PowerError::MissingCompositorSocket)?;
                self.runner.exit_compositor(socket_path)
            }
            PowerAction::FullPowerMenu => {
                let Some(cmd) = self.config.full_power_menu_command.as_ref() else {
                    return Err(PowerError::SlotUnconfigured("full_power_menu"));
                };
                spawn_configured_command(&mut self.runner, "full_power_menu_command", cmd)
            }
        }
    }

    /// Handles a hardware volume, brightness, media, or lid-switch key event.
    pub fn handle_key(
        &mut self,
        key: HardwareKey,
        compositor_socket: Option<&Path>,
    ) -> Result<Option<OsdEvent>, PowerError> {
        match key {
            HardwareKey::VolumeUp => {
                let step = self.config.volume_step_pct.to_string();
                let max = self.config.volume_max_pct.to_string();
                let output = self.runner.run_output(
                    &self.config.audio_ctl_command,
                    &["up", &step, "--max", &max],
                )?;
                let status: AudioStatusPayload = serde_json::from_str(output.trim())?;
                Ok(Some(OsdEvent::Volume {
                    volume_pct: status.volume_pct,
                    muted: status.muted,
                }))
            }
            HardwareKey::VolumeDown => {
                let step = self.config.volume_step_pct.to_string();
                let max = self.config.volume_max_pct.to_string();
                let output = self.runner.run_output(
                    &self.config.audio_ctl_command,
                    &["down", &step, "--max", &max],
                )?;
                let status: AudioStatusPayload = serde_json::from_str(output.trim())?;
                Ok(Some(OsdEvent::Volume {
                    volume_pct: status.volume_pct,
                    muted: status.muted,
                }))
            }
            HardwareKey::VolumeMute => {
                let output = self
                    .runner
                    .run_output(&self.config.audio_ctl_command, &["toggle-mute"])?;
                let status: AudioStatusPayload = serde_json::from_str(output.trim())?;
                Ok(Some(OsdEvent::Volume {
                    volume_pct: status.volume_pct,
                    muted: status.muted,
                }))
            }
            HardwareKey::MicMute => {
                let output = self
                    .runner
                    .run_output(&self.config.audio_ctl_command, &["--source", "toggle-mute"])?;
                let status: AudioStatusPayload = serde_json::from_str(output.trim())?;
                Ok(Some(OsdEvent::MicMute {
                    muted: status.muted,
                }))
            }
            HardwareKey::BrightnessUp => {
                let delta = format!("{}%+", self.config.brightness_step_pct);
                self.runner
                    .run_output(&self.config.brightness_ctl_command, &["set", &delta])?;
                let csv = self
                    .runner
                    .run_output(&self.config.brightness_ctl_command, &["-m"])?;
                let brightness_pct = parse_brightnessctl_machine_output(&csv)?;
                Ok(Some(OsdEvent::Brightness { brightness_pct }))
            }
            HardwareKey::BrightnessDown => {
                let delta = format!("{}%-", self.config.brightness_step_pct);
                self.runner
                    .run_output(&self.config.brightness_ctl_command, &["set", &delta])?;
                let csv = self
                    .runner
                    .run_output(&self.config.brightness_ctl_command, &["-m"])?;
                let brightness_pct = parse_brightnessctl_machine_output(&csv)?;
                Ok(Some(OsdEvent::Brightness { brightness_pct }))
            }
            HardwareKey::MediaPlayPause => {
                self.runner
                    .run_output(&self.config.player_ctl_command, &["play-pause"])?;
                Ok(Some(OsdEvent::Media {
                    action: "play-pause".to_owned(),
                }))
            }
            HardwareKey::MediaNext => {
                self.runner
                    .run_output(&self.config.player_ctl_command, &["next"])?;
                Ok(Some(OsdEvent::Media {
                    action: "next".to_owned(),
                }))
            }
            HardwareKey::MediaPrev => {
                self.runner
                    .run_output(&self.config.player_ctl_command, &["previous"])?;
                Ok(Some(OsdEvent::Media {
                    action: "previous".to_owned(),
                }))
            }
            HardwareKey::LidClose => {
                self.execute_action(self.config.lid_close_action, compositor_socket)?;
                Ok(None)
            }
            HardwareKey::PowerProfileCycle => {
                let status = self.cycle_power_profile()?;
                Ok(Some(OsdEvent::PowerProfile {
                    profile: status.profile,
                }))
            }
        }
    }

    /// Reads the active system power profile using the configured backend strategy.
    pub fn get_power_profile(&mut self) -> Result<PowerProfileStatus, PowerError> {
        match self.config.power_profile_backend {
            PowerProfileBackendKind::PowerProfilesCtl => self.get_power_profile_ppd(),
            PowerProfileBackendKind::Sysfs => self.get_power_profile_sysfs(),
            PowerProfileBackendKind::Auto => match self.get_power_profile_ppd() {
                Ok(status) => Ok(status),
                Err(PowerError::CommandSpawn { .. } | PowerError::CommandFailed { .. }) => {
                    self.get_power_profile_sysfs()
                }
                Err(err) => Err(err),
            },
        }
    }

    /// Sets the active system power profile using the configured backend strategy.
    pub fn set_power_profile(
        &mut self,
        profile: PowerProfile,
    ) -> Result<PowerProfileStatus, PowerError> {
        match self.config.power_profile_backend {
            PowerProfileBackendKind::PowerProfilesCtl => self.set_power_profile_ppd(profile),
            PowerProfileBackendKind::Sysfs => self.set_power_profile_sysfs(profile),
            PowerProfileBackendKind::Auto => match self.set_power_profile_ppd(profile) {
                Ok(status) => Ok(status),
                Err(PowerError::CommandSpawn { .. } | PowerError::CommandFailed { .. }) => {
                    self.set_power_profile_sysfs(profile)
                }
                Err(err) => Err(err),
            },
        }
    }

    /// Cycles to the next available power profile and applies it.
    pub fn cycle_power_profile(&mut self) -> Result<PowerProfileStatus, PowerError> {
        let status = self.get_power_profile()?;
        let next = if status.available.is_empty() {
            status.profile.next()
        } else if let Some(idx) = status.available.iter().position(|&p| p == status.profile) {
            status.available[(idx + 1) % status.available.len()]
        } else {
            status.profile.next()
        };
        self.set_power_profile(next)
    }

    fn get_power_profile_ppd(&mut self) -> Result<PowerProfileStatus, PowerError> {
        let raw = self
            .runner
            .run_output(&self.config.power_profiles_ctl_command, &["get"])?;
        let profile = PowerProfile::from_str(raw.trim()).map_err(PowerError::ParseOutput)?;
        let available = self.list_power_profiles_ppd();
        Ok(PowerProfileStatus {
            version: POWER_PROFILE_CONTRACT_VERSION,
            profile,
            backend: "power-profiles-daemon".to_owned(),
            available,
        })
    }

    fn set_power_profile_ppd(
        &mut self,
        profile: PowerProfile,
    ) -> Result<PowerProfileStatus, PowerError> {
        self.runner.run_output(
            &self.config.power_profiles_ctl_command,
            &["set", profile.as_id()],
        )?;
        let available = self.list_power_profiles_ppd();
        Ok(PowerProfileStatus {
            version: POWER_PROFILE_CONTRACT_VERSION,
            profile,
            backend: "power-profiles-daemon".to_owned(),
            available,
        })
    }

    fn list_power_profiles_ppd(&mut self) -> Vec<PowerProfile> {
        let Ok(output) = self
            .runner
            .run_output(&self.config.power_profiles_ctl_command, &["list"])
        else {
            return PowerProfile::ALL.to_vec();
        };
        let parsed = parse_powerprofilesctl_list(&output);
        if parsed.is_empty() {
            PowerProfile::ALL.to_vec()
        } else {
            parsed
        }
    }

    fn get_power_profile_sysfs(&mut self) -> Result<PowerProfileStatus, PowerError> {
        let raw = self
            .runner
            .read_file(&self.config.platform_profile_sysfs_path)?;
        let profile = PowerProfile::from_str(raw.trim()).map_err(PowerError::ParseOutput)?;
        let available = self
            .read_sysfs_profile_choices()
            .filter(|list| !list.is_empty())
            .unwrap_or_else(|| PowerProfile::ALL.to_vec());
        Ok(PowerProfileStatus {
            version: POWER_PROFILE_CONTRACT_VERSION,
            profile,
            backend: "sysfs".to_owned(),
            available,
        })
    }

    fn set_power_profile_sysfs(
        &mut self,
        profile: PowerProfile,
    ) -> Result<PowerProfileStatus, PowerError> {
        let choices = self.read_sysfs_profile_choices();
        if let Some(ref supported) = choices {
            if !supported.is_empty() && !supported.contains(&profile) {
                return Err(PowerError::ParseOutput(format!(
                    "power profile `{}` is not supported by `{}`",
                    profile.as_id(),
                    self.config.platform_profile_choices_sysfs_path.display()
                )));
            }
        }
        let payload = format!("{}\n", profile.as_sysfs_name());
        match self
            .runner
            .write_file(&self.config.platform_profile_sysfs_path, &payload)
        {
            Ok(()) => {}
            Err(PowerError::Io(ref err)) if err.kind() == ErrorKind::PermissionDenied => {
                self.runner.run_output(
                    "pkexec",
                    &[
                        &self.config.platform_profile_helper_command,
                        profile.as_id(),
                    ],
                )?;
            }
            Err(err) => return Err(err),
        }
        let available = choices
            .filter(|list| !list.is_empty())
            .unwrap_or_else(|| PowerProfile::ALL.to_vec());
        Ok(PowerProfileStatus {
            version: POWER_PROFILE_CONTRACT_VERSION,
            profile,
            backend: "sysfs".to_owned(),
            available,
        })
    }

    fn read_sysfs_profile_choices(&mut self) -> Option<Vec<PowerProfile>> {
        let raw = self
            .runner
            .read_file(&self.config.platform_profile_choices_sysfs_path)
            .ok()?;
        let mut profiles = Vec::new();
        for token in raw.split_whitespace() {
            if let Ok(profile) = PowerProfile::from_str(token) {
                if !profiles.contains(&profile) {
                    profiles.push(profile);
                }
            }
        }
        Some(profiles)
    }
}

fn parse_powerprofilesctl_list(output: &str) -> Vec<PowerProfile> {
    let mut profiles = Vec::new();
    for line in output.lines() {
        let candidate = line
            .trim()
            .trim_start_matches('*')
            .trim()
            .trim_end_matches(':');
        if let Ok(profile) = PowerProfile::from_str(candidate) {
            if !profiles.contains(&profile) {
                profiles.push(profile);
            }
        }
    }
    profiles
}

fn spawn_configured_command<R: ActionRunner>(
    runner: &mut R,
    slot_name: &'static str,
    cmd: &[String],
) -> Result<(), PowerError> {
    let Some(program) = cmd.first().filter(|p| !p.trim().is_empty()) else {
        return Err(PowerError::EmptyCommand(slot_name));
    };
    let args: Vec<&str> = cmd.iter().skip(1).map(String::as_str).collect();
    runner.spawn_detached(program, &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::fs;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[derive(Debug, Default)]
    struct MockRunner {
        calls: Vec<(String, String, Vec<String>)>,
        outputs: VecDeque<Result<String, PowerError>>,
    }

    impl MockRunner {
        fn push_output(&mut self, output: impl Into<String>) {
            self.outputs.push_back(Ok(output.into()));
        }

        fn push_error(&mut self, err: PowerError) {
            self.outputs.push_back(Err(err));
        }
    }

    impl ActionRunner for MockRunner {
        fn run_output(&mut self, program: &str, args: &[&str]) -> Result<String, PowerError> {
            self.calls.push((
                "run_output".to_owned(),
                program.to_owned(),
                args.iter().map(|s| (*s).to_owned()).collect(),
            ));
            self.outputs
                .pop_front()
                .unwrap_or_else(|| Ok(String::new()))
        }

        fn spawn_detached(&mut self, program: &str, args: &[&str]) -> Result<(), PowerError> {
            self.calls.push((
                "spawn_detached".to_owned(),
                program.to_owned(),
                args.iter().map(|s| (*s).to_owned()).collect(),
            ));
            Ok(())
        }

        fn exit_compositor(&mut self, socket_path: &Path) -> Result<(), PowerError> {
            self.calls.push((
                "exit_compositor".to_owned(),
                socket_path.display().to_string(),
                Vec::new(),
            ));
            Ok(())
        }
    }

    fn unique_socket_path(label: &str) -> (PathBuf, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tycho-power-actions-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        let sock = dir.join("compositor.sock");
        (dir, sock)
    }

    #[test]
    fn logout_sends_exit_session_over_compositor_ipc_socket() {
        let (dir, sock_path) = unique_socket_path("exit-session");
        let listener = UnixListener::bind(&sock_path).expect("bind mock compositor socket");

        let server = thread::spawn(move || {
            let mut received = Vec::new();
            for response in [
                r#"{"Ok":{"version":1,"payload":"Ack"}}"#,
                r#"{"Error":{"version":1,"code":"denied","message":"session busy"}}"#,
            ] {
                let (stream, _) = listener.accept().expect("accept client");
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).expect("read request line");
                received.push(line.trim().to_owned());
                let mut stream = reader.into_inner();
                writeln!(stream, "{response}").expect("write response");
                stream.flush().expect("flush response");
            }
            received
        });

        send_exit_session(&sock_path).expect("Ok response succeeds");
        let err = send_exit_session(&sock_path).expect_err("Error response fails");
        assert!(matches!(
            err,
            PowerError::CompositorIpcError { ref code, ref message }
            if code == "denied" && message == "session busy"
        ));

        let received = server.join().expect("join mock server");
        assert_eq!(
            received,
            vec![
                r#"{"version":1,"command":"ExitSession"}"#,
                r#"{"version":1,"command":"ExitSession"}"#,
            ]
        );

        let mut dispatcher =
            PowerDispatcher::new(PowerSessionConfig::default(), MockRunner::default());
        let missing_err = dispatcher
            .execute_action(PowerAction::Logout, None)
            .expect_err("Logout without socket must fail");
        assert!(matches!(missing_err, PowerError::MissingCompositorSocket));

        let slot_err = dispatcher
            .execute_action(PowerAction::FullPowerMenu, None)
            .expect_err("FullPowerMenu without configured slot must fail");
        assert!(matches!(
            slot_err,
            PowerError::SlotUnconfigured("full_power_menu")
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hardware_volume_and_brightness_keys_emit_osd_events() {
        let mut mock = MockRunner::default();
        mock.push_output(
            r#"{"version":1,"target":"sink","volume_pct":65,"muted":false,"node_name":null,"node_description":null}"#,
        );
        mock.push_output(
            r#"{"version":1,"target":"source","volume_pct":50,"muted":true,"node_name":null,"node_description":null}"#,
        );
        mock.push_output("");
        mock.push_output("intel_backlight,backlight,400,40%,1000\n");
        mock.push_output("");
        mock.push_output("");

        let mut dispatcher = PowerDispatcher::new(PowerSessionConfig::default(), mock);

        let vol = dispatcher
            .handle_key(HardwareKey::VolumeUp, None)
            .expect("VolumeUp succeeds");
        assert_eq!(
            vol,
            Some(OsdEvent::Volume {
                volume_pct: 65,
                muted: false,
            })
        );

        let mic = dispatcher
            .handle_key(HardwareKey::MicMute, None)
            .expect("MicMute succeeds");
        assert_eq!(mic, Some(OsdEvent::MicMute { muted: true }));

        let bright = dispatcher
            .handle_key(HardwareKey::BrightnessDown, None)
            .expect("BrightnessDown succeeds");
        assert_eq!(bright, Some(OsdEvent::Brightness { brightness_pct: 40 }));

        let media = dispatcher
            .handle_key(HardwareKey::MediaPlayPause, None)
            .expect("MediaPlayPause succeeds");
        assert_eq!(
            media,
            Some(OsdEvent::Media {
                action: "play-pause".to_owned(),
            })
        );

        let lid = dispatcher
            .handle_key(HardwareKey::LidClose, None)
            .expect("LidClose succeeds");
        assert_eq!(lid, None);

        let runner = dispatcher.into_runner();
        assert_eq!(
            runner.calls,
            vec![
                (
                    "run_output".to_owned(),
                    "tycho-audio-ctl".to_owned(),
                    vec![
                        "up".to_owned(),
                        "5".to_owned(),
                        "--max".to_owned(),
                        "150".to_owned(),
                    ],
                ),
                (
                    "run_output".to_owned(),
                    "tycho-audio-ctl".to_owned(),
                    vec!["--source".to_owned(), "toggle-mute".to_owned()],
                ),
                (
                    "run_output".to_owned(),
                    "brightnessctl".to_owned(),
                    vec!["set".to_owned(), "5%-".to_owned()],
                ),
                (
                    "run_output".to_owned(),
                    "brightnessctl".to_owned(),
                    vec!["-m".to_owned()],
                ),
                (
                    "run_output".to_owned(),
                    "playerctl".to_owned(),
                    vec!["play-pause".to_owned()],
                ),
                (
                    "run_output".to_owned(),
                    "systemctl".to_owned(),
                    vec!["suspend".to_owned()],
                ),
            ]
        );
    }

    #[test]
    fn action_descriptors_have_canonical_labels_without_sway_or_cosmic() {
        let descriptors = PowerAction::all_descriptors();
        let labels: Vec<&str> = descriptors.iter().map(|d| d.label).collect();
        assert_eq!(
            labels,
            vec![
                "Lock Screen",
                "Suspend",
                "Log Out",
                "Reboot",
                "Shut Down",
                "Full Power Screen",
            ]
        );
        for desc in descriptors {
            assert!(!desc.label.to_ascii_lowercase().contains("cosmic"));
            assert!(!desc.label.to_ascii_lowercase().contains("sway"));
        }
    }

    #[test]
    fn power_profile_ppd_and_sysfs_fallback_round_trip() {
        // PowerProfile parsing, labels, sysfs names, and canonical cycling.
        assert_eq!(
            PowerProfile::from_str("performance"),
            Ok(PowerProfile::Performance)
        );
        assert_eq!(
            PowerProfile::from_str("balanced"),
            Ok(PowerProfile::Balanced)
        );
        assert_eq!(
            PowerProfile::from_str("power-saver"),
            Ok(PowerProfile::PowerSaver)
        );
        assert_eq!(
            PowerProfile::from_str("low-power"),
            Ok(PowerProfile::PowerSaver)
        );
        assert!(PowerProfile::from_str("turbo").is_err());

        assert_eq!(PowerProfile::Performance.as_id(), "performance");
        assert_eq!(PowerProfile::Balanced.as_id(), "balanced");
        assert_eq!(PowerProfile::PowerSaver.as_id(), "power-saver");
        assert_eq!(PowerProfile::Performance.label(), "Performance");
        assert_eq!(PowerProfile::Balanced.label(), "Balanced");
        assert_eq!(PowerProfile::PowerSaver.label(), "Power Saver");
        assert_eq!(PowerProfile::Performance.as_sysfs_name(), "performance");
        assert_eq!(PowerProfile::Balanced.as_sysfs_name(), "balanced");
        assert_eq!(PowerProfile::PowerSaver.as_sysfs_name(), "low-power");
        assert_eq!(PowerProfile::Performance.next(), PowerProfile::Balanced);
        assert_eq!(PowerProfile::Balanced.next(), PowerProfile::PowerSaver);
        assert_eq!(PowerProfile::PowerSaver.next(), PowerProfile::Performance);

        // powerprofilesctl get / set / cycle via MockRunner.
        let ppd_list = "  performance:\n    CpuDriver: amd_pstate\n\n* balanced:\n    CpuDriver: amd_pstate\n\n  power-saver:\n    CpuDriver: amd_pstate\n";
        let mut mock = MockRunner::default();
        mock.push_output("balanced\n");
        mock.push_output(ppd_list);
        mock.push_output("");
        mock.push_output(ppd_list);
        mock.push_output("performance\n");
        mock.push_output(ppd_list);
        mock.push_output("");
        mock.push_output(ppd_list);

        let mut dispatcher = PowerDispatcher::new(PowerSessionConfig::default(), mock);
        let status = dispatcher
            .get_power_profile()
            .expect("ppd get_power_profile");
        assert_eq!(status.version, POWER_PROFILE_CONTRACT_VERSION);
        assert_eq!(status.profile, PowerProfile::Balanced);
        assert_eq!(status.backend, "power-profiles-daemon");
        assert_eq!(
            status.available,
            vec![
                PowerProfile::Performance,
                PowerProfile::Balanced,
                PowerProfile::PowerSaver,
            ]
        );

        let set_status = dispatcher
            .set_power_profile(PowerProfile::Performance)
            .expect("ppd set_power_profile");
        assert_eq!(set_status.profile, PowerProfile::Performance);
        assert_eq!(set_status.backend, "power-profiles-daemon");

        let cycled = dispatcher
            .cycle_power_profile()
            .expect("ppd cycle_power_profile");
        assert_eq!(cycled.profile, PowerProfile::Balanced);
        assert_eq!(cycled.backend, "power-profiles-daemon");

        // Auto fallback to temp sysfs platform_profile + platform_profile_choices.
        let (dir, _) = unique_socket_path("sysfs-profile");
        let profile_path = dir.join("platform_profile");
        let choices_path = dir.join("platform_profile_choices");
        fs::write(&profile_path, "low-power\n").expect("write platform_profile");
        fs::write(&choices_path, "low-power balanced performance\n")
            .expect("write platform_profile_choices");

        let mut fallback_mock = MockRunner::default();
        // 1) get_power_profile fails spawn -> falls back to sysfs (reads low-power -> PowerSaver)
        fallback_mock.push_error(PowerError::CommandSpawn {
            program: "powerprofilesctl".to_owned(),
            source: io::Error::new(ErrorKind::NotFound, "not found"),
        });
        // 2) set_power_profile fails command -> falls back to sysfs (writes performance\n)
        fallback_mock.push_error(PowerError::CommandFailed {
            command: "powerprofilesctl set performance".to_owned(),
            code: Some(1),
            stderr: "daemon unavailable".to_owned(),
        });
        // 3) handle_key(PowerProfileCycle): get fails spawn -> sysfs reads performance -> cycles to low-power (PowerSaver);
        //    set fails spawn -> sysfs writes low-power\n
        fallback_mock.push_error(PowerError::CommandSpawn {
            program: "powerprofilesctl".to_owned(),
            source: io::Error::new(ErrorKind::NotFound, "not found"),
        });
        fallback_mock.push_error(PowerError::CommandSpawn {
            program: "powerprofilesctl".to_owned(),
            source: io::Error::new(ErrorKind::NotFound, "not found"),
        });

        let sysfs_cfg = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::Auto,
            platform_profile_sysfs_path: profile_path.clone(),
            platform_profile_choices_sysfs_path: choices_path.clone(),
            ..PowerSessionConfig::default()
        };
        let mut fallback_dispatcher = PowerDispatcher::new(sysfs_cfg, fallback_mock);

        let sysfs_status = fallback_dispatcher
            .get_power_profile()
            .expect("auto fallback to sysfs get");
        assert_eq!(sysfs_status.profile, PowerProfile::PowerSaver);
        assert_eq!(sysfs_status.backend, "sysfs");
        assert_eq!(
            sysfs_status.available,
            vec![
                PowerProfile::PowerSaver,
                PowerProfile::Balanced,
                PowerProfile::Performance,
            ]
        );

        let sysfs_set = fallback_dispatcher
            .set_power_profile(PowerProfile::Performance)
            .expect("auto fallback to sysfs set");
        assert_eq!(sysfs_set.profile, PowerProfile::Performance);
        assert_eq!(sysfs_set.backend, "sysfs");
        assert_eq!(
            fs::read_to_string(&profile_path).expect("read updated sysfs profile"),
            "performance\n"
        );

        let osd_event = fallback_dispatcher
            .handle_key(HardwareKey::PowerProfileCycle, None)
            .expect("PowerProfileCycle key via sysfs fallback");
        assert_eq!(
            osd_event,
            Some(OsdEvent::PowerProfile {
                profile: PowerProfile::PowerSaver,
            })
        );
        assert_eq!(
            fs::read_to_string(&profile_path).expect("read cycled sysfs profile"),
            "low-power\n"
        );

        // Verify unsupported profile rejected when choices restricts it.
        fs::write(&choices_path, "low-power balanced\n").expect("restrict choices");
        let restricted_cfg = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::Sysfs,
            platform_profile_sysfs_path: profile_path,
            platform_profile_choices_sysfs_path: choices_path,
            ..PowerSessionConfig::default()
        };
        let mut restricted_dispatcher = PowerDispatcher::new(restricted_cfg, MockRunner::default());
        let err = restricted_dispatcher
            .set_power_profile(PowerProfile::Performance)
            .expect_err("unsupported sysfs profile must fail");
        assert!(matches!(err, PowerError::ParseOutput(_)));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn action_runner_routes_sysfs_reads_and_writes() {
        #[derive(Default)]
        struct RecordingSysfsRunner {
            reads: Vec<PathBuf>,
            writes: Vec<(PathBuf, String)>,
            profile_path: PathBuf,
            choices_path: PathBuf,
        }

        impl ActionRunner for RecordingSysfsRunner {
            fn run_output(&mut self, _program: &str, _args: &[&str]) -> Result<String, PowerError> {
                panic!("sysfs backend should not invoke external commands");
            }

            fn spawn_detached(&mut self, _program: &str, _args: &[&str]) -> Result<(), PowerError> {
                panic!("sysfs backend should not spawn external commands");
            }

            fn exit_compositor(&mut self, _socket_path: &Path) -> Result<(), PowerError> {
                panic!("sysfs backend should not invoke compositor IPC");
            }

            fn read_file(&mut self, path: &Path) -> Result<String, PowerError> {
                self.reads.push(path.to_path_buf());
                if path == self.choices_path {
                    Ok("low-power balanced performance\n".to_owned())
                } else if path == self.profile_path {
                    Ok("balanced\n".to_owned())
                } else {
                    Err(PowerError::Io(io::Error::new(
                        ErrorKind::NotFound,
                        "unexpected path",
                    )))
                }
            }

            fn write_file(&mut self, path: &Path, content: &str) -> Result<(), PowerError> {
                self.writes.push((path.to_path_buf(), content.to_owned()));
                Ok(())
            }
        }

        let profile_path = PathBuf::from("/nonexistent/tycho-test/platform_profile");
        let choices_path = PathBuf::from("/nonexistent/tycho-test/platform_profile_choices");
        assert!(!profile_path.exists());
        assert!(!choices_path.exists());

        let config = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::Sysfs,
            platform_profile_sysfs_path: profile_path.clone(),
            platform_profile_choices_sysfs_path: choices_path.clone(),
            ..PowerSessionConfig::default()
        };
        let runner = RecordingSysfsRunner {
            reads: Vec::new(),
            writes: Vec::new(),
            profile_path: profile_path.clone(),
            choices_path: choices_path.clone(),
        };
        let mut dispatcher = PowerDispatcher::new(config, runner);

        let status = dispatcher
            .cycle_power_profile()
            .expect("cycle_power_profile routes through ActionRunner");
        assert_eq!(status.profile, PowerProfile::Performance);
        assert_eq!(status.backend, "sysfs");
        assert_eq!(
            status.available,
            vec![
                PowerProfile::PowerSaver,
                PowerProfile::Balanced,
                PowerProfile::Performance,
            ]
        );

        let runner = dispatcher.into_runner();
        assert_eq!(
            runner.reads,
            vec![
                profile_path.clone(),
                choices_path.clone(),
                choices_path.clone()
            ]
        );
        assert_eq!(
            runner.writes,
            vec![(profile_path.clone(), "performance\n".to_owned())]
        );
        assert!(!profile_path.exists());
        assert!(!choices_path.exists());
    }

    #[test]
    fn power_profile_sysfs_permission_denied_falls_back_to_pkexec_helper() {
        assert!(!PowerAction::Lock.requires_confirmation());
        assert!(PowerAction::Suspend.requires_confirmation());
        assert!(!PowerAction::Logout.requires_confirmation());
        assert!(PowerAction::Reboot.requires_confirmation());
        assert!(PowerAction::Shutdown.requires_confirmation());
        assert!(!PowerAction::FullPowerMenu.requires_confirmation());

        struct SysfsPermissionRunner {
            write_error: Option<ErrorKind>,
            writes: Vec<(PathBuf, String)>,
            commands: Vec<(String, Vec<String>)>,
        }

        impl ActionRunner for SysfsPermissionRunner {
            fn run_output(&mut self, program: &str, args: &[&str]) -> Result<String, PowerError> {
                self.commands.push((
                    program.to_owned(),
                    args.iter().map(|s| (*s).to_owned()).collect(),
                ));
                Ok(String::new())
            }

            fn spawn_detached(&mut self, _program: &str, _args: &[&str]) -> Result<(), PowerError> {
                panic!("unexpected spawn_detached");
            }

            fn exit_compositor(&mut self, _socket_path: &Path) -> Result<(), PowerError> {
                panic!("unexpected exit_compositor");
            }

            fn read_file(&mut self, _path: &Path) -> Result<String, PowerError> {
                Ok("low-power balanced performance\n".to_owned())
            }

            fn write_file(&mut self, path: &Path, content: &str) -> Result<(), PowerError> {
                self.writes.push((path.to_path_buf(), content.to_owned()));
                if let Some(kind) = self.write_error {
                    return Err(PowerError::Io(io::Error::new(
                        kind,
                        "simulated write error",
                    )));
                }
                Ok(())
            }
        }

        // 1) Direct sysfs write succeeds without invoking pkexec.
        let direct_cfg = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::Sysfs,
            ..PowerSessionConfig::default()
        };
        let direct_runner = SysfsPermissionRunner {
            write_error: None,
            writes: Vec::new(),
            commands: Vec::new(),
        };
        let mut direct_dispatcher = PowerDispatcher::new(direct_cfg, direct_runner);
        let direct_status = direct_dispatcher
            .set_power_profile(PowerProfile::PowerSaver)
            .expect("direct sysfs write succeeds");
        assert_eq!(direct_status.profile, PowerProfile::PowerSaver);
        assert_eq!(direct_status.backend, "sysfs");
        let direct_runner = direct_dispatcher.into_runner();
        assert_eq!(direct_runner.writes.len(), 1);
        assert_eq!(direct_runner.writes[0].1, "low-power\n");
        assert!(direct_runner.commands.is_empty());

        // 2) PermissionDenied falls back to pkexec helper with profile ID.
        let fallback_cfg = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::Sysfs,
            ..PowerSessionConfig::default()
        };
        let fallback_runner = SysfsPermissionRunner {
            write_error: Some(ErrorKind::PermissionDenied),
            writes: Vec::new(),
            commands: Vec::new(),
        };
        let mut fallback_dispatcher = PowerDispatcher::new(fallback_cfg, fallback_runner);
        let fallback_status = fallback_dispatcher
            .set_power_profile(PowerProfile::PowerSaver)
            .expect("PermissionDenied falls back to pkexec helper");
        assert_eq!(fallback_status.profile, PowerProfile::PowerSaver);
        assert_eq!(fallback_status.backend, "sysfs");
        let fallback_runner = fallback_dispatcher.into_runner();
        assert_eq!(
            fallback_runner.commands,
            vec![(
                "pkexec".to_owned(),
                vec![
                    "/usr/libexec/tycho-power-profile-helper".to_owned(),
                    "power-saver".to_owned(),
                ],
            )]
        );

        // 3) Non-PermissionDenied I/O error propagates unchanged without pkexec.
        let err_cfg = PowerSessionConfig {
            power_profile_backend: PowerProfileBackendKind::Sysfs,
            ..PowerSessionConfig::default()
        };
        let err_runner = SysfsPermissionRunner {
            write_error: Some(ErrorKind::NotFound),
            writes: Vec::new(),
            commands: Vec::new(),
        };
        let mut err_dispatcher = PowerDispatcher::new(err_cfg, err_runner);
        let err = err_dispatcher
            .set_power_profile(PowerProfile::PowerSaver)
            .expect_err("NotFound must propagate without pkexec");
        assert!(matches!(
            err,
            PowerError::Io(ref io_err) if io_err.kind() == ErrorKind::NotFound
        ));
        assert!(err_dispatcher.into_runner().commands.is_empty());
    }
}
