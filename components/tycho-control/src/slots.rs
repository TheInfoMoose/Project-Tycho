use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{ControlError, CONTROL_CONTRACT_VERSION};

fn default_contract_version() -> u32 {
    CONTROL_CONTRACT_VERSION
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotCategory {
    Shell,
    Session,
    App,
    TuiSuite,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotSpec {
    pub id: String,
    pub category: SlotCategory,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotRegistry {
    #[serde(default = "default_contract_version")]
    pub version: u32,
    #[serde(default)]
    pub slots: BTreeMap<String, SlotSpec>,
}

impl Default for SlotRegistry {
    fn default() -> Self {
        let mut slots = BTreeMap::new();
        let defaults = [
            // Shell
            (
                "bar",
                SlotCategory::Shell,
                "tycho-bar",
                &[][..],
                "Status bar and SNI system tray",
            ),
            (
                "launcher",
                SlotCategory::Shell,
                "tycho-launcher",
                &[][..],
                "Categorized application menu and spotlight launcher",
            ),
            (
                "notifications",
                SlotCategory::Shell,
                "tycho-notifications",
                &[][..],
                "Desktop notification daemon",
            ),
            (
                "osd",
                SlotCategory::Shell,
                "tycho-osd",
                &[][..],
                "Transient on-screen display pop-ups",
            ),
            (
                "display_wallpaper",
                SlotCategory::Shell,
                "tycho-wallpaper-daemon",
                &[][..],
                "Multi-output background wallpaper layer client",
            ),
            // Session
            (
                "greeter",
                SlotCategory::Session,
                "regreet",
                &[][..],
                "Pre-login greetd graphical greeter",
            ),
            (
                "power_menu",
                SlotCategory::Session,
                "tycho-power-session",
                &["--menu"][..],
                "Power and session lifecycle menu",
            ),
            (
                "lock",
                SlotCategory::Session,
                "tycho-lock",
                &[][..],
                "Wayland session screen locker",
            ),
            // App
            (
                "terminal",
                SlotCategory::App,
                "rio",
                &[][..],
                "Default GPU-accelerated terminal emulator",
            ),
            (
                "browser",
                SlotCategory::App,
                "chromium",
                &[][..],
                "Default Wayland web browser",
            ),
            (
                "file_manager",
                SlotCategory::App,
                "tycho-files",
                &[][..],
                "Custom pure-Rust TUI file manager with Kitty Graphics previews (D10)",
            ),
            // TuiSuite
            (
                "system_monitor",
                SlotCategory::TuiSuite,
                "btop",
                &[][..],
                "System resource monitor TUI",
            ),
            (
                "bluetooth",
                SlotCategory::TuiSuite,
                "bluetui",
                &[][..],
                "Bluetooth management TUI",
            ),
            (
                "mixer",
                SlotCategory::TuiSuite,
                "wiremix",
                &[][..],
                "PipeWire/WirePlumber audio mixer TUI",
            ),
            (
                "network_tui",
                SlotCategory::TuiSuite,
                "tycho-network-ctl",
                &[][..],
                "Network and VPN management CLI/TUI",
            ),
            (
                "git_tui",
                SlotCategory::TuiSuite,
                "lazygit",
                &[][..],
                "Git repository management TUI",
            ),
            (
                "editor",
                SlotCategory::TuiSuite,
                "nvim",
                &[][..],
                "Terminal text editor",
            ),
        ];

        for (id, category, command, args, description) in defaults {
            slots.insert(
                id.to_string(),
                SlotSpec {
                    id: id.to_string(),
                    category,
                    command: command.to_string(),
                    args: args.iter().map(|s| (*s).to_string()).collect(),
                    env: BTreeMap::new(),
                    description: description.to_string(),
                },
            );
        }

        Self {
            version: CONTROL_CONTRACT_VERSION,
            slots,
        }
    }
}

pub fn validate_slot_id(id: &str) -> Result<(), ControlError> {
    if id.is_empty() || id.len() > 64 {
        return Err(ControlError::Validation(format!(
            "slot id '{id}' must be 1..=64 bytes"
        )));
    }
    if id.starts_with('-') {
        return Err(ControlError::Validation(format!(
            "slot id '{id}' cannot start with '-'"
        )));
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        return Err(ControlError::Validation(format!(
            "slot id '{id}' must contain only ASCII lowercase alphanumeric, '_', or '-'"
        )));
    }
    Ok(())
}

fn contains_control_chars(value: &str) -> bool {
    value.chars().any(|c| c == '\0' || c.is_ascii_control())
}

fn is_valid_env_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn validate_slot_spec(spec: &SlotSpec) -> Result<(), ControlError> {
    validate_slot_id(&spec.id)?;
    if spec.command.trim().is_empty() {
        return Err(ControlError::Validation(format!(
            "slot '{}' command cannot be empty",
            spec.id
        )));
    }
    if contains_control_chars(&spec.command) {
        return Err(ControlError::Validation(format!(
            "slot '{}' command contains disallowed control characters",
            spec.id
        )));
    }
    for (idx, arg) in spec.args.iter().enumerate() {
        if contains_control_chars(arg) {
            return Err(ControlError::Validation(format!(
                "slot '{}' arg[{idx}] contains disallowed control characters",
                spec.id
            )));
        }
    }
    for (key, value) in &spec.env {
        if contains_control_chars(key) || !is_valid_env_key(key) {
            return Err(ControlError::Validation(format!(
                "slot '{}' has invalid environment variable name '{key}'",
                spec.id
            )));
        }
        if contains_control_chars(value) {
            return Err(ControlError::Validation(format!(
                "slot '{}' env '{key}' value contains disallowed control characters",
                spec.id
            )));
        }
    }
    Ok(())
}

impl SlotRegistry {
    pub fn validate(&self) -> Result<(), ControlError> {
        if self.version == 0 {
            return Err(ControlError::Validation(
                "slot registry version must be >= 1".to_string(),
            ));
        }
        for (key, spec) in &self.slots {
            validate_slot_spec(spec)?;
            if key != &spec.id {
                return Err(ControlError::Validation(format!(
                    "slot map key '{key}' does not match spec.id '{}'",
                    spec.id
                )));
            }
        }
        Ok(())
    }

    pub fn load_from_str(input: &str) -> Result<Self, ControlError> {
        let registry: Self = toml::from_str(input)?;
        registry.validate()?;
        Ok(registry)
    }

    pub fn to_toml_string(&self) -> Result<String, ControlError> {
        self.validate()?;
        Ok(toml::to_string_pretty(self)?)
    }

    pub fn get(&self, id: &str) -> Option<&SlotSpec> {
        self.slots.get(id)
    }

    pub fn set(&mut self, spec: SlotSpec) -> Result<(), ControlError> {
        validate_slot_spec(&spec)?;
        self.slots.insert(spec.id.clone(), spec);
        Ok(())
    }

    pub fn merge_overlay(&mut self, overlay: &SlotRegistry) -> Result<(), ControlError> {
        overlay.validate()?;
        for (key, spec) in &overlay.slots {
            self.slots.insert(key.clone(), spec.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_registry_defaults_and_validation() {
        let mut defaults = SlotRegistry::default();
        assert_eq!(defaults.version, CONTROL_CONTRACT_VERSION);
        assert!(defaults.validate().is_ok());

        // Canonical defaults check
        assert_eq!(
            defaults.get("bar").map(|s| s.command.as_str()),
            Some("tycho-bar")
        );
        assert_eq!(
            defaults.get("launcher").map(|s| s.command.as_str()),
            Some("tycho-launcher")
        );
        assert_eq!(
            defaults.get("notifications").map(|s| s.command.as_str()),
            Some("tycho-notifications")
        );
        assert_eq!(
            defaults.get("osd").map(|s| s.command.as_str()),
            Some("tycho-osd")
        );
        assert_eq!(
            defaults
                .get("display_wallpaper")
                .map(|s| s.command.as_str()),
            Some("tycho-wallpaper-daemon")
        );
        assert_eq!(
            defaults.get("greeter").map(|s| s.command.as_str()),
            Some("regreet")
        );
        let power_menu = defaults.get("power_menu").expect("power_menu slot");
        assert_eq!(power_menu.command, "tycho-power-session");
        assert_eq!(power_menu.args, vec!["--menu"]);
        assert_eq!(
            defaults.get("lock").map(|s| s.command.as_str()),
            Some("tycho-lock")
        );
        assert_eq!(
            defaults.get("terminal").map(|s| s.command.as_str()),
            Some("rio")
        );
        assert_eq!(
            defaults.get("browser").map(|s| s.command.as_str()),
            Some("chromium")
        );
        assert_eq!(
            defaults.get("file_manager").map(|s| s.command.as_str()),
            Some("tycho-files")
        );
        assert_eq!(
            defaults.get("system_monitor").map(|s| s.command.as_str()),
            Some("btop")
        );
        assert_eq!(
            defaults.get("bluetooth").map(|s| s.command.as_str()),
            Some("bluetui")
        );
        assert_eq!(
            defaults.get("mixer").map(|s| s.command.as_str()),
            Some("wiremix")
        );
        assert_eq!(
            defaults.get("network_tui").map(|s| s.command.as_str()),
            Some("tycho-network-ctl")
        );
        assert_eq!(
            defaults.get("git_tui").map(|s| s.command.as_str()),
            Some("lazygit")
        );
        assert_eq!(
            defaults.get("editor").map(|s| s.command.as_str()),
            Some("nvim")
        );

        // TOML round-trip
        let rendered = defaults.to_toml_string().expect("serialize defaults");
        let parsed = SlotRegistry::load_from_str(&rendered).expect("parse round-trip");
        assert_eq!(parsed, defaults);

        // merge_overlay replaces only targeted slots while preserving untouched defaults
        let overlay = SlotRegistry::load_from_str(
            r#"
[slots.terminal]
id = "terminal"
category = "app"
command = "alacritty"
args = ["--working-directory", "/home/testuser"]
"#,
        )
        .expect("parse overlay");
        defaults
            .merge_overlay(&overlay)
            .expect("merge valid overlay");
        assert_eq!(
            defaults.get("terminal").map(|s| s.command.as_str()),
            Some("alacritty")
        );
        assert_eq!(
            defaults.get("browser").map(|s| s.command.as_str()),
            Some("chromium")
        );
        assert_eq!(
            defaults.get("bar").map(|s| s.command.as_str()),
            Some("tycho-bar")
        );

        // Invalid slot IDs
        assert!(validate_slot_id("").is_err());
        assert!(validate_slot_id("-bad").is_err());
        assert!(validate_slot_id("../escape").is_err());
        assert!(validate_slot_id("UpperCase").is_err());
        assert!(validate_slot_id(&"a".repeat(65)).is_err());

        // Invalid SlotSpecs: empty command, newline injection, invalid env var name
        let empty_cmd = SlotSpec {
            id: "terminal".to_string(),
            category: SlotCategory::App,
            command: "   ".to_string(),
            args: Vec::new(),
            env: BTreeMap::new(),
            description: String::new(),
        };
        assert!(validate_slot_spec(&empty_cmd).is_err());

        let newline_cmd = SlotSpec {
            id: "terminal".to_string(),
            category: SlotCategory::App,
            command: "rio\nrm -rf /".to_string(),
            args: Vec::new(),
            env: BTreeMap::new(),
            description: String::new(),
        };
        assert!(validate_slot_spec(&newline_cmd).is_err());

        let newline_arg = SlotSpec {
            id: "terminal".to_string(),
            category: SlotCategory::App,
            command: "rio".to_string(),
            args: vec!["--flag\r\ninjected".to_string()],
            env: BTreeMap::new(),
            description: String::new(),
        };
        assert!(validate_slot_spec(&newline_arg).is_err());

        let mut bad_env = BTreeMap::new();
        bad_env.insert("1INVALID".to_string(), "value".to_string());
        let bad_env_spec = SlotSpec {
            id: "terminal".to_string(),
            category: SlotCategory::App,
            command: "rio".to_string(),
            args: Vec::new(),
            env: bad_env,
            description: String::new(),
        };
        assert!(validate_slot_spec(&bad_env_spec).is_err());

        // Mismatched map key vs spec.id
        let mismatched = SlotRegistry::load_from_str(
            r#"
[slots.terminal]
id = "browser"
category = "app"
command = "chromium"
"#,
        );
        assert!(mismatched.is_err());
    }
}
