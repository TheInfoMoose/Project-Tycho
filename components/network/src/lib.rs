use std::io::Write;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod backend;
pub mod vpn;

pub use backend::{
    parse_bluetoothctl_devices, parse_bluetoothctl_show, parse_iwctl_get_networks,
    parse_networkctl_list, resolve_bluetooth_tui_command, validate_interface_name,
    validate_passphrase, validate_ssid, NetworkBackend, SystemdIwdBackend,
};
pub use vpn::{
    control_vpn_service, install_vpn_profile_in_dir, list_vpn_profiles_from_dirs,
    list_vpn_profiles_in_dir, read_vpn_file_capped, read_vpn_reader_capped,
    remove_vpn_profile_in_dir, render_openvpn_manual_config, render_wireguard_manual_config,
    validate_openvpn_conf, validate_vpn_profile_name, validate_wireguard_conf,
    validate_wireguard_endpoint, OpenVpnManualConfig, VpnKind, VpnProfileList, VpnServiceAction,
    WireGuardManualConfig, MAX_VPN_CONFIG_BYTES,
};

/// Version of the JSON network status contract emitted by `tycho-network-ctl`.
pub const NETWORK_CONTRACT_VERSION: u32 = 1;

/// Errors returned by `tycho-network` operations.
#[derive(Debug, Error)]
pub enum NetworkError {
    #[error("validation error: {0}")]
    Validation(String),
    #[error("parse error: {0}")]
    ParseError(String),
    #[error("failed to spawn `{program}`: {source}")]
    CommandSpawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("`{command}` exited with status {code:?}: {stderr}")]
    CommandFailed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("not found: {0}")]
    NotFound(String),
    #[error("unsupported operation: {0}")]
    Unsupported(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Captured output from an external command execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status_code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Abstraction over OS process invocation to enable deterministic unit testing.
pub trait CommandRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&[u8]>,
    ) -> Result<CommandOutput, NetworkError>;
}

/// Real OS command runner backed by `std::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&[u8]>,
    ) -> Result<CommandOutput, NetworkError> {
        let mut cmd = Command::new(program);
        cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());

        let output = match stdin {
            Some(bytes) => {
                cmd.stdin(Stdio::piped());
                let mut child = cmd.spawn().map_err(|source| NetworkError::CommandSpawn {
                    program: program.to_owned(),
                    source,
                })?;
                if let Some(mut handle) = child.stdin.take() {
                    handle.write_all(bytes)?;
                }
                child.wait_with_output()?
            }
            None => {
                cmd.stdin(Stdio::null());
                cmd.output().map_err(|source| NetworkError::CommandSpawn {
                    program: program.to_owned(),
                    source,
                })?
            }
        };

        Ok(CommandOutput {
            status_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Summary of a network link reported by `networkctl list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkLink {
    pub index: u32,
    pub name: String,
    pub link_type: String,
    pub operational_state: String,
    pub setup_state: String,
}

/// Summary of a visible Wi-Fi network reported by `iwctl station <iface> get-networks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiNetwork {
    pub ssid: String,
    pub security: String,
    pub signal_bars: u8,
    pub connected: bool,
}

/// Bluetooth adapter state and configured TUI launcher slot command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BluetoothStatus {
    pub powered: bool,
    pub discoverable: bool,
    pub connected_devices: Vec<String>,
    pub tui_command: String,
}

/// Versioned JSON snapshot consumed by `tycho-control` and `bar`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkSnapshot {
    pub version: u32,
    pub backend: String,
    pub links: Vec<NetworkLink>,
    pub wifi_interface: Option<String>,
    pub active_ssid: Option<String>,
    pub bluetooth: BluetoothStatus,
}
