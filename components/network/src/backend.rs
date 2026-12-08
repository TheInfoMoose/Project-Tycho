use crate::{
    BluetoothStatus, CommandRunner, NetworkError, NetworkLink, NetworkSnapshot, WifiNetwork,
    NETWORK_CONTRACT_VERSION,
};

/// Default Bluetooth TUI launcher command when no slot override is configured.
pub const DEFAULT_BLUETOOTH_TUI: &str = "bluetui";

/// Swappable networking and Bluetooth backend contract (`D7`).
pub trait NetworkBackend {
    fn backend_name(&self) -> &'static str;
    fn list_links(&self) -> Result<Vec<NetworkLink>, NetworkError>;
    fn scan_wifi(&self, iface: &str) -> Result<Vec<WifiNetwork>, NetworkError>;
    fn connect_wifi(
        &self,
        iface: &str,
        ssid: &str,
        passphrase: Option<&str>,
    ) -> Result<(), NetworkError>;
    fn disconnect_wifi(&self, iface: &str) -> Result<(), NetworkError>;
    fn bluetooth_status(&self) -> Result<BluetoothStatus, NetworkError>;
    fn set_bluetooth_power(&self, powered: bool) -> Result<(), NetworkError>;
    fn snapshot(&self) -> Result<NetworkSnapshot, NetworkError>;
}

/// Validates a Linux network interface name (`1..=15` ASCII chars, `^[A-Za-z0-9][A-Za-z0-9._-]{0,14}$`).
pub fn validate_interface_name(iface: &str) -> Result<(), NetworkError> {
    let bytes = iface.as_bytes();
    if bytes.is_empty() || bytes.len() > 15 {
        return Err(NetworkError::Validation(format!(
            "interface name `{iface}` must be 1..=15 ASCII characters"
        )));
    }
    if !bytes[0].is_ascii_alphanumeric() {
        return Err(NetworkError::Validation(format!(
            "interface name `{iface}` must start with an ASCII letter or digit"
        )));
    }
    if !bytes[1..]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(NetworkError::Validation(format!(
            "interface name `{iface}` contains invalid characters"
        )));
    }
    Ok(())
}

/// Validates a Wi-Fi SSID (non-empty UTF-8 `<= 32` bytes with no NUL, CR, or LF).
pub fn validate_ssid(ssid: &str) -> Result<(), NetworkError> {
    if ssid.is_empty() || ssid.len() > 32 {
        return Err(NetworkError::Validation(
            "SSID must be between 1 and 32 bytes".to_owned(),
        ));
    }
    if ssid.bytes().any(|b| matches!(b, b'\0' | b'\r' | b'\n')) {
        return Err(NetworkError::Validation(
            "SSID must not contain NUL or newline characters".to_owned(),
        ));
    }
    Ok(())
}

/// Validates a Wi-Fi passphrase (no NUL, CR, or LF characters).
pub fn validate_passphrase(passphrase: &str) -> Result<(), NetworkError> {
    if passphrase
        .bytes()
        .any(|b| matches!(b, b'\0' | b'\r' | b'\n'))
    {
        return Err(NetworkError::Validation(
            "passphrase must not contain NUL or newline characters".to_owned(),
        ));
    }
    Ok(())
}

/// Resolves the Bluetooth TUI slot command, defaulting to `"bluetui"` when unset.
pub fn resolve_bluetooth_tui_command(override_cmd: Option<&str>) -> Result<String, NetworkError> {
    match override_cmd {
        None => Ok(DEFAULT_BLUETOOTH_TUI.to_owned()),
        Some(raw) => {
            if raw.chars().any(char::is_control) {
                return Err(NetworkError::Validation(
                    "Bluetooth TUI command must not contain control or newline characters"
                        .to_owned(),
                ));
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(NetworkError::Validation(
                    "Bluetooth TUI command must not be empty".to_owned(),
                ));
            }
            Ok(trimmed.to_owned())
        }
    }
}

/// Strips ANSI CSI escape sequences (`ESC [ ... <final>`) from command output.
fn strip_ansi_csi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for seq_ch in chars.by_ref() {
                if ('@'..='~').contains(&seq_ch) {
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

/// Parses `networkctl list --no-legend --no-pager` rows (`IDX LINK TYPE OPERATIONAL SETUP`).
pub fn parse_networkctl_list(output: &str) -> Vec<NetworkLink> {
    let mut links = Vec::new();
    for raw_line in output.lines() {
        let cleaned = strip_ansi_csi(raw_line);
        let parts: Vec<&str> = cleaned.split_whitespace().collect();
        if parts.len() < 5 {
            continue;
        }
        let Ok(index) = parts[0].parse::<u32>() else {
            continue;
        };
        links.push(NetworkLink {
            index,
            name: parts[1].to_owned(),
            link_type: parts[2].to_owned(),
            operational_state: parts[3].to_owned(),
            setup_state: parts[4].to_owned(),
        });
    }
    links
}

/// Parses `iwctl station <iface> get-networks` output, stripping ANSI CSI codes,
/// detecting the connected `>` marker, preserving spaces in SSIDs, and extracting
/// security and `0..=4` signal bars.
pub fn parse_iwctl_get_networks(output: &str) -> Vec<WifiNetwork> {
    let mut networks = Vec::new();
    for raw_line in output.lines() {
        let cleaned = strip_ansi_csi(raw_line);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() || trimmed.chars().all(|c| c == '-') {
            continue;
        }

        let (connected, rest) = match trimmed.strip_prefix('>') {
            Some(after_marker) if after_marker.starts_with(char::is_whitespace) => {
                (true, after_marker.trim_start())
            }
            _ => (false, trimmed),
        };

        let Some((before_signal, signal_token)) = rsplit_once_whitespace(rest) else {
            continue;
        };
        if signal_token.is_empty() || !signal_token.chars().all(|c| c == '*' || c == '-') {
            continue;
        }

        let Some((ssid_raw, security_token)) = rsplit_once_whitespace(before_signal.trim_end())
        else {
            continue;
        };
        let ssid = ssid_raw.trim();
        if ssid.is_empty() || security_token.is_empty() {
            continue;
        }
        if ssid.eq_ignore_ascii_case("Network name")
            && security_token.eq_ignore_ascii_case("Security")
        {
            continue;
        }

        let signal_bars = signal_token.chars().filter(|&c| c == '*').count().min(4) as u8;
        networks.push(WifiNetwork {
            ssid: ssid.to_owned(),
            security: security_token.to_owned(),
            signal_bars,
            connected,
        });
    }
    networks
}

fn rsplit_once_whitespace(input: &str) -> Option<(&str, &str)> {
    let trimmed = input.trim_end();
    let idx = trimmed.rfind(char::is_whitespace)?;
    let right = trimmed[idx..].trim_start();
    let left = trimmed[..idx].trim_end();
    if left.is_empty() || right.is_empty() {
        return None;
    }
    Some((left, right))
}

/// Extracts `(powered, discoverable)` flags from `bluetoothctl show` output.
pub fn parse_bluetoothctl_show(output: &str) -> (bool, bool) {
    let mut powered = false;
    let mut discoverable = false;
    for raw_line in output.lines() {
        let cleaned = strip_ansi_csi(raw_line);
        let trimmed = cleaned.trim();
        if let Some(val) = trimmed.strip_prefix("Powered:") {
            powered = val.trim().eq_ignore_ascii_case("yes");
        } else if let Some(val) = trimmed.strip_prefix("Discoverable:") {
            discoverable = val.trim().eq_ignore_ascii_case("yes");
        }
    }
    (powered, discoverable)
}

/// Extracts device names from `bluetoothctl devices Connected` (`Device <MAC> <Name>`).
pub fn parse_bluetoothctl_devices(output: &str) -> Vec<String> {
    let mut devices = Vec::new();
    for raw_line in output.lines() {
        let cleaned = strip_ansi_csi(raw_line);
        let trimmed = cleaned.trim();
        let Some(rest) = trimmed.strip_prefix("Device ") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some((mac, name)) = rest.split_once(char::is_whitespace) else {
            continue;
        };
        let name = name.trim();
        if !mac.is_empty() && !name.is_empty() {
            devices.push(name.to_owned());
        }
    }
    devices
}

fn reports_no_default_controller(stdout: &str, stderr: &str) -> bool {
    stdout
        .to_ascii_lowercase()
        .contains("no default controller")
        || stderr
            .to_ascii_lowercase()
            .contains("no default controller")
}

/// Debian baseline backend delegating to `systemd-networkd` (`networkctl`),
/// `iwd` (`iwctl`), and `bluez` (`bluetoothctl`) + `bluetui`.
pub struct SystemdIwdBackend<'a> {
    runner: &'a dyn CommandRunner,
    bluetooth_tui_override: Option<String>,
}

impl<'a> SystemdIwdBackend<'a> {
    pub fn new(runner: &'a dyn CommandRunner) -> Self {
        Self {
            runner,
            bluetooth_tui_override: None,
        }
    }

    pub fn with_bluetooth_tui_override(
        runner: &'a dyn CommandRunner,
        bluetooth_tui_override: Option<String>,
    ) -> Self {
        Self {
            runner,
            bluetooth_tui_override,
        }
    }

    fn get_wifi_networks(&self, iface: &str) -> Result<Vec<WifiNetwork>, NetworkError> {
        let output = self
            .runner
            .run("iwctl", &["station", iface, "get-networks"], None)?;
        if output.status_code != 0 {
            return Err(NetworkError::CommandFailed {
                command: format!("iwctl station {iface} get-networks"),
                code: Some(output.status_code),
                stderr: output.stderr.trim().to_owned(),
            });
        }
        Ok(parse_iwctl_get_networks(&output.stdout))
    }
}

impl NetworkBackend for SystemdIwdBackend<'_> {
    fn backend_name(&self) -> &'static str {
        "systemd-networkd+iwd"
    }

    fn list_links(&self) -> Result<Vec<NetworkLink>, NetworkError> {
        let output = self
            .runner
            .run("networkctl", &["list", "--no-legend", "--no-pager"], None)?;
        if output.status_code != 0 {
            return Err(NetworkError::CommandFailed {
                command: "networkctl list --no-legend --no-pager".to_owned(),
                code: Some(output.status_code),
                stderr: output.stderr.trim().to_owned(),
            });
        }
        Ok(parse_networkctl_list(&output.stdout))
    }

    fn scan_wifi(&self, iface: &str) -> Result<Vec<WifiNetwork>, NetworkError> {
        validate_interface_name(iface)?;
        // Trigger a fresh scan best-effort; ignore transient scan-in-progress stderr
        // when `get-networks` succeeds immediately afterwards.
        let _ = self
            .runner
            .run("iwctl", &["station", iface, "scan"], None)?;
        self.get_wifi_networks(iface)
    }

    fn connect_wifi(
        &self,
        iface: &str,
        ssid: &str,
        passphrase: Option<&str>,
    ) -> Result<(), NetworkError> {
        validate_interface_name(iface)?;
        validate_ssid(ssid)?;
        let output = match passphrase {
            Some(pass) => {
                validate_passphrase(pass)?;
                self.runner.run(
                    "iwctl",
                    &["--passphrase", pass, "station", iface, "connect", ssid],
                    None,
                )?
            }
            None => self
                .runner
                .run("iwctl", &["station", iface, "connect", ssid], None)?,
        };
        if output.status_code != 0 {
            return Err(NetworkError::CommandFailed {
                command: format!("iwctl station {iface} connect {ssid}"),
                code: Some(output.status_code),
                stderr: output.stderr.trim().to_owned(),
            });
        }
        Ok(())
    }

    fn disconnect_wifi(&self, iface: &str) -> Result<(), NetworkError> {
        validate_interface_name(iface)?;
        let output = self
            .runner
            .run("iwctl", &["station", iface, "disconnect"], None)?;
        if output.status_code != 0 {
            return Err(NetworkError::CommandFailed {
                command: format!("iwctl station {iface} disconnect"),
                code: Some(output.status_code),
                stderr: output.stderr.trim().to_owned(),
            });
        }
        Ok(())
    }

    fn bluetooth_status(&self) -> Result<BluetoothStatus, NetworkError> {
        let tui_command = resolve_bluetooth_tui_command(self.bluetooth_tui_override.as_deref())?;
        let show_out = self.runner.run("bluetoothctl", &["show"], None)?;
        if reports_no_default_controller(&show_out.stdout, &show_out.stderr) {
            return Ok(BluetoothStatus {
                powered: false,
                discoverable: false,
                connected_devices: Vec::new(),
                tui_command,
            });
        }
        if show_out.status_code != 0 {
            return Err(NetworkError::CommandFailed {
                command: "bluetoothctl show".to_owned(),
                code: Some(show_out.status_code),
                stderr: show_out.stderr.trim().to_owned(),
            });
        }
        let (powered, discoverable) = parse_bluetoothctl_show(&show_out.stdout);

        let dev_out = self
            .runner
            .run("bluetoothctl", &["devices", "Connected"], None)?;
        let connected_devices = if reports_no_default_controller(&dev_out.stdout, &dev_out.stderr) {
            Vec::new()
        } else if dev_out.status_code != 0 {
            return Err(NetworkError::CommandFailed {
                command: "bluetoothctl devices Connected".to_owned(),
                code: Some(dev_out.status_code),
                stderr: dev_out.stderr.trim().to_owned(),
            });
        } else {
            parse_bluetoothctl_devices(&dev_out.stdout)
        };

        Ok(BluetoothStatus {
            powered,
            discoverable,
            connected_devices,
            tui_command,
        })
    }

    fn set_bluetooth_power(&self, powered: bool) -> Result<(), NetworkError> {
        let state = if powered { "on" } else { "off" };
        let output = self.runner.run("bluetoothctl", &["power", state], None)?;
        if output.status_code != 0 {
            return Err(NetworkError::CommandFailed {
                command: format!("bluetoothctl power {state}"),
                code: Some(output.status_code),
                stderr: output.stderr.trim().to_owned(),
            });
        }
        Ok(())
    }

    fn snapshot(&self) -> Result<NetworkSnapshot, NetworkError> {
        let links = self.list_links()?;
        let (preferred_wlans, other_wlans): (Vec<&NetworkLink>, Vec<&NetworkLink>) = links
            .iter()
            .filter(|link| link.link_type == "wlan")
            .partition(|link| matches!(link.operational_state.as_str(), "routable" | "carrier"));
        let wlan_candidates: Vec<&NetworkLink> =
            preferred_wlans.into_iter().chain(other_wlans).collect();

        let mut wifi_interface = None;
        let mut active_ssid = None;
        for link in &wlan_candidates {
            match self.get_wifi_networks(&link.name) {
                Ok(networks) => {
                    if let Some(net) = networks.into_iter().find(|net| net.connected) {
                        wifi_interface = Some(link.name.clone());
                        active_ssid = Some(net.ssid);
                        break;
                    }
                }
                Err(NetworkError::CommandSpawn { .. } | NetworkError::CommandFailed { .. }) => {
                    continue;
                }
                Err(err) => return Err(err),
            }
        }
        if wifi_interface.is_none() {
            wifi_interface = wlan_candidates.first().map(|link| link.name.clone());
        }

        let tui_command = resolve_bluetooth_tui_command(self.bluetooth_tui_override.as_deref())?;
        let bluetooth = match self.bluetooth_status() {
            Ok(status) => status,
            Err(NetworkError::CommandSpawn { .. } | NetworkError::CommandFailed { .. }) => {
                BluetoothStatus {
                    powered: false,
                    discoverable: false,
                    connected_devices: Vec::new(),
                    tui_command,
                }
            }
            Err(err) => return Err(err),
        };

        Ok(NetworkSnapshot {
            version: NETWORK_CONTRACT_VERSION,
            backend: self.backend_name().to_owned(),
            links,
            wifi_interface,
            active_ssid,
            bluetooth,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::*;
    use crate::CommandOutput;

    type MockResponse = (String, Vec<String>, Result<CommandOutput, NetworkError>);

    struct MockRunner {
        responses: RefCell<VecDeque<MockResponse>>,
    }

    impl MockRunner {
        fn new(responses: Vec<(&str, Vec<&str>, CommandOutput)>) -> Self {
            Self::with_results(
                responses
                    .into_iter()
                    .map(|(prog, args, out)| (prog, args, Ok(out)))
                    .collect(),
            )
        }

        fn with_results(
            responses: Vec<(&str, Vec<&str>, Result<CommandOutput, NetworkError>)>,
        ) -> Self {
            let queue = responses
                .into_iter()
                .map(|(prog, args, res)| {
                    (
                        prog.to_owned(),
                        args.into_iter().map(str::to_owned).collect(),
                        res,
                    )
                })
                .collect();
            Self {
                responses: RefCell::new(queue),
            }
        }
    }

    impl CommandRunner for MockRunner {
        fn run(
            &self,
            program: &str,
            args: &[&str],
            _stdin: Option<&[u8]>,
        ) -> Result<CommandOutput, NetworkError> {
            let (expected_prog, expected_args, res) = self
                .responses
                .borrow_mut()
                .pop_front()
                .expect("unexpected command invocation in mock runner");
            let actual_args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
            assert_eq!(program, expected_prog);
            assert_eq!(actual_args, expected_args);
            res
        }
    }

    #[test]
    fn parse_networkctl_and_iwctl_outputs_accurately() {
        let networkctl_sample = "\
  1 lo    loopback carrier     unmanaged
  2 eth0  ether    routable    configured
  3 wlan0 wlan     routable    configured
";
        let links = parse_networkctl_list(networkctl_sample);
        assert_eq!(
            links,
            vec![
                NetworkLink {
                    index: 1,
                    name: "lo".to_owned(),
                    link_type: "loopback".to_owned(),
                    operational_state: "carrier".to_owned(),
                    setup_state: "unmanaged".to_owned(),
                },
                NetworkLink {
                    index: 2,
                    name: "eth0".to_owned(),
                    link_type: "ether".to_owned(),
                    operational_state: "routable".to_owned(),
                    setup_state: "configured".to_owned(),
                },
                NetworkLink {
                    index: 3,
                    name: "wlan0".to_owned(),
                    link_type: "wlan".to_owned(),
                    operational_state: "routable".to_owned(),
                    setup_state: "configured".to_owned(),
                },
            ]
        );

        let iwctl_sample = "\
                               \x1b[1;30mAvailable networks\x1b[0m
--------------------------------------------------------------------------------
      Network name                      Security            Signal
--------------------------------------------------------------------------------
  \x1b[1;90m>\x1b[0m   Office Guest Net                  psk                 \x1b[1;32m****\x1b[0m
      example-wifi                      psk                 ***
      Open Cafe                         open                **
";
        let networks = parse_iwctl_get_networks(iwctl_sample);
        assert_eq!(
            networks,
            vec![
                WifiNetwork {
                    ssid: "Office Guest Net".to_owned(),
                    security: "psk".to_owned(),
                    signal_bars: 4,
                    connected: true,
                },
                WifiNetwork {
                    ssid: "example-wifi".to_owned(),
                    security: "psk".to_owned(),
                    signal_bars: 3,
                    connected: false,
                },
                WifiNetwork {
                    ssid: "Open Cafe".to_owned(),
                    security: "open".to_owned(),
                    signal_bars: 2,
                    connected: false,
                },
            ]
        );
    }

    #[test]
    fn systemd_iwd_backend_snapshot_and_wifi_validation() {
        let runner = MockRunner::new(vec![
            (
                "networkctl",
                vec!["list", "--no-legend", "--no-pager"],
                CommandOutput {
                    status_code: 0,
                    stdout: "\
  1 lo    loopback carrier  unmanaged
  2 eth0  ether    no-carrier configuring
  3 wlan0 wlan     routable configured
"
                    .to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "iwctl",
                vec!["station", "wlan0", "get-networks"],
                CommandOutput {
                    status_code: 0,
                    stdout: "\
--------------------------------------------------------------------------------
      Network name                      Security            Signal
--------------------------------------------------------------------------------
  \x1b[1;90m>\x1b[0m   Office Guest Net                  psk                 ****
      example-wifi                      psk                 ***
"
                    .to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "bluetoothctl",
                vec!["show"],
                CommandOutput {
                    status_code: 0,
                    stdout: "Controller 02:00:00:00:00:01\n\tPowered: yes\n\tDiscoverable: no\n"
                        .to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "bluetoothctl",
                vec!["devices", "Connected"],
                CommandOutput {
                    status_code: 0,
                    stdout: "Device 02:00:00:00:00:02 Example Headphones\n".to_owned(),
                    stderr: String::new(),
                },
            ),
        ]);

        let backend = SystemdIwdBackend::new(&runner);
        let snap = backend.snapshot().expect("snapshot should succeed");
        assert_eq!(snap.version, NETWORK_CONTRACT_VERSION);
        assert_eq!(snap.version, 1);
        assert_eq!(snap.backend, "systemd-networkd+iwd");
        assert_eq!(snap.wifi_interface.as_deref(), Some("wlan0"));
        assert_eq!(snap.active_ssid.as_deref(), Some("Office Guest Net"));
        assert_eq!(snap.links.len(), 3);
        assert!(snap.bluetooth.powered);
        assert!(!snap.bluetooth.discoverable);
        assert_eq!(
            snap.bluetooth.connected_devices,
            vec!["Example Headphones".to_owned()]
        );

        assert!(validate_interface_name("wlan0").is_ok());
        assert!(validate_interface_name("eth0.10").is_ok());
        assert!(validate_interface_name("../eth0").is_err());
        assert!(validate_interface_name("-bad").is_err());
        assert!(validate_interface_name("").is_err());
        assert!(validate_interface_name("wlan0\n").is_err());

        assert!(validate_ssid("example-wifi").is_ok());
        assert!(validate_ssid("Office Guest Net").is_ok());
        assert!(validate_ssid("").is_err());
        assert!(validate_ssid("bad\nssid").is_err());
        assert!(validate_ssid("bad\0ssid").is_err());
        assert!(validate_ssid("012345678901234567890123456789012").is_err());
    }

    #[test]
    fn bluetooth_status_and_bluetui_slot_override() {
        let make_runner = || {
            MockRunner::new(vec![
                (
                    "bluetoothctl",
                    vec!["show"],
                    CommandOutput {
                        status_code: 0,
                        stdout: "\
Controller 02:00:00:00:00:01 (public)
\tName: test-host
\tPowered: yes
\tDiscoverable: no
"
                        .to_owned(),
                        stderr: String::new(),
                    },
                ),
                (
                    "bluetoothctl",
                    vec!["devices", "Connected"],
                    CommandOutput {
                        status_code: 0,
                        stdout: "\
Device 02:00:00:00:00:02 Example Keyboard
Device 02:00:00:00:00:03 Example Mouse
"
                        .to_owned(),
                        stderr: String::new(),
                    },
                ),
            ])
        };

        let runner_default = make_runner();
        let backend_default = SystemdIwdBackend::new(&runner_default);
        let status_default = backend_default
            .bluetooth_status()
            .expect("default bluetooth status should succeed");
        assert_eq!(
            status_default,
            BluetoothStatus {
                powered: true,
                discoverable: false,
                connected_devices: vec!["Example Keyboard".to_owned(), "Example Mouse".to_owned(),],
                tui_command: "bluetui".to_owned(),
            }
        );

        let runner_override = make_runner();
        let backend_override = SystemdIwdBackend::with_bluetooth_tui_override(
            &runner_override,
            Some("custom-bt-tui".to_owned()),
        );
        let status_override = backend_override
            .bluetooth_status()
            .expect("override bluetooth status should succeed");
        assert_eq!(status_override.tui_command, "custom-bt-tui");

        assert_eq!(
            resolve_bluetooth_tui_command(None).expect("default resolves"),
            "bluetui"
        );
        assert_eq!(
            resolve_bluetooth_tui_command(Some("custom-bt-tui")).expect("override resolves"),
            "custom-bt-tui"
        );
        assert!(resolve_bluetooth_tui_command(Some("")).is_err());
        assert!(resolve_bluetooth_tui_command(Some("   ")).is_err());
        assert!(resolve_bluetooth_tui_command(Some("bluetui\n--bad")).is_err());
    }

    #[test]
    fn snapshot_degrades_on_unavailable_wifi_and_bluetooth_and_scans_multiple_wlans() {
        // 1a. Multi-wlan: wlan0 is no-carrier, wlan1 is routable and connected.
        // `routable` is preferred over `no-carrier`, so wlan1 is probed first and selected.
        let multi_wlan_runner = MockRunner::new(vec![
            (
                "networkctl",
                vec!["list", "--no-legend", "--no-pager"],
                CommandOutput {
                    status_code: 0,
                    stdout: "\
  1 lo    loopback carrier    unmanaged
  2 wlan0 wlan     no-carrier configuring
  3 wlan1 wlan     routable   configured
"
                    .to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "iwctl",
                vec!["station", "wlan1", "get-networks"],
                CommandOutput {
                    status_code: 0,
                    stdout: "\
--------------------------------------------------------------------------------
      Network name                      Security            Signal
--------------------------------------------------------------------------------
  \x1b[1;90m>\x1b[0m   Office Guest Net                  psk                 ****
"
                    .to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "bluetoothctl",
                vec!["show"],
                CommandOutput {
                    status_code: 0,
                    stdout: "Controller 02:00:00:00:00:01\n\tPowered: yes\n\tDiscoverable: no\n"
                        .to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "bluetoothctl",
                vec!["devices", "Connected"],
                CommandOutput {
                    status_code: 0,
                    stdout: String::new(),
                    stderr: String::new(),
                },
            ),
        ]);
        let snap = SystemdIwdBackend::new(&multi_wlan_runner)
            .snapshot()
            .expect("multi-wlan snapshot should succeed");
        assert_eq!(snap.wifi_interface.as_deref(), Some("wlan1"));
        assert_eq!(snap.active_ssid.as_deref(), Some("Office Guest Net"));

        // 1b. Multi-wlan fallback when first preferred wlan fails iwctl and second succeeds.
        let multi_wlan_fallback_runner = MockRunner::new(vec![
            (
                "networkctl",
                vec!["list", "--no-legend", "--no-pager"],
                CommandOutput {
                    status_code: 0,
                    stdout: "\
  1 lo    loopback carrier  unmanaged
  2 wlan0 wlan     carrier  unmanaged
  3 wlan1 wlan     routable configured
"
                    .to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "iwctl",
                vec!["station", "wlan0", "get-networks"],
                CommandOutput {
                    status_code: 1,
                    stdout: String::new(),
                    stderr: "Device wlan0 not found".to_owned(),
                },
            ),
            (
                "iwctl",
                vec!["station", "wlan1", "get-networks"],
                CommandOutput {
                    status_code: 0,
                    stdout: "\
--------------------------------------------------------------------------------
      Network name                      Security            Signal
--------------------------------------------------------------------------------
  \x1b[1;90m>\x1b[0m   Office Guest Net                  psk                 ****
"
                    .to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "bluetoothctl",
                vec!["show"],
                CommandOutput {
                    status_code: 0,
                    stdout: "No default controller available\n".to_owned(),
                    stderr: String::new(),
                },
            ),
        ]);
        let snap = SystemdIwdBackend::new(&multi_wlan_fallback_runner)
            .snapshot()
            .expect("multi-wlan fallback snapshot should succeed");
        assert_eq!(snap.wifi_interface.as_deref(), Some("wlan1"));
        assert_eq!(snap.active_ssid.as_deref(), Some("Office Guest Net"));

        // 2. Stopped iwd (CommandFailed) + missing bluetoothctl (CommandSpawn NotFound).
        let spawn_err_runner = MockRunner::with_results(vec![
            (
                "networkctl",
                vec!["list", "--no-legend", "--no-pager"],
                Ok(CommandOutput {
                    status_code: 0,
                    stdout: "\
  1 lo    loopback carrier    unmanaged
  2 wlan0 wlan     no-carrier configuring
"
                    .to_owned(),
                    stderr: String::new(),
                }),
            ),
            (
                "iwctl",
                vec!["station", "wlan0", "get-networks"],
                Err(NetworkError::CommandSpawn {
                    program: "iwctl".to_owned(),
                    source: std::io::Error::new(std::io::ErrorKind::NotFound, "iwctl not found"),
                }),
            ),
            (
                "bluetoothctl",
                vec!["show"],
                Err(NetworkError::CommandSpawn {
                    program: "bluetoothctl".to_owned(),
                    source: std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "bluetoothctl not found",
                    ),
                }),
            ),
        ]);
        let snap = SystemdIwdBackend::new(&spawn_err_runner)
            .snapshot()
            .expect("snapshot should degrade cleanly when iwctl/bluetoothctl cannot spawn");
        assert_eq!(snap.wifi_interface.as_deref(), Some("wlan0"));
        assert_eq!(snap.active_ssid, None);
        assert_eq!(
            snap.bluetooth,
            BluetoothStatus {
                powered: false,
                discoverable: false,
                connected_devices: Vec::new(),
                tui_command: "bluetui".to_owned(),
            }
        );

        // 3. Inactive bluetooth.service (CommandFailed without "no default controller") degrades
        // to offline BluetoothStatus, while invalid bluetooth_tui_override still returns Validation.
        let inactive_bt_runner = MockRunner::new(vec![
            (
                "networkctl",
                vec!["list", "--no-legend", "--no-pager"],
                CommandOutput {
                    status_code: 0,
                    stdout: "  1 lo    loopback carrier unmanaged\n".to_owned(),
                    stderr: String::new(),
                },
            ),
            (
                "bluetoothctl",
                vec!["show"],
                CommandOutput {
                    status_code: 1,
                    stdout: String::new(),
                    stderr: "Failed to connect to org.bluez".to_owned(),
                },
            ),
        ]);
        let snap = SystemdIwdBackend::new(&inactive_bt_runner)
            .snapshot()
            .expect("snapshot should degrade cleanly when bluetooth.service is inactive");
        assert_eq!(snap.wifi_interface, None);
        assert_eq!(snap.active_ssid, None);
        assert_eq!(
            snap.bluetooth,
            BluetoothStatus {
                powered: false,
                discoverable: false,
                connected_devices: Vec::new(),
                tui_command: "bluetui".to_owned(),
            }
        );

        let invalid_override_runner = MockRunner::new(vec![(
            "networkctl",
            vec!["list", "--no-legend", "--no-pager"],
            CommandOutput {
                status_code: 0,
                stdout: "  1 lo    loopback carrier unmanaged\n".to_owned(),
                stderr: String::new(),
            },
        )]);
        let err = SystemdIwdBackend::with_bluetooth_tui_override(
            &invalid_override_runner,
            Some("bluetui\n--bad".to_owned()),
        )
        .snapshot()
        .expect_err("invalid bluetooth_tui_override must still fail validation");
        assert!(matches!(err, NetworkError::Validation(_)));
    }
}
