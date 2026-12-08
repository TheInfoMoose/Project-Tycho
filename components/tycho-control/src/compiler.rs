use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::slots::SlotRegistry;
use crate::{ControlError, CONTROL_CONTRACT_VERSION};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn default_contract_version() -> u32 {
    CONTROL_CONTRACT_VERSION
}

fn default_vrr_off() -> String {
    "off".to_string()
}

fn default_power_profile() -> String {
    "balanced".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputEntry {
    pub connector: String,
    pub physical_px: [u32; 2],
    pub refresh_mhz: u32,
    pub scale: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[i32; 2]>,
    #[serde(default = "default_vrr_off")]
    pub vrr: String,
    #[serde(default)]
    pub allow_tearing: bool,
}

impl OutputEntry {
    pub fn validate(&self) -> Result<(), ControlError> {
        if self.connector.is_empty()
            || self
                .connector
                .chars()
                .any(|c| c.is_whitespace() || c.is_ascii_control())
        {
            return Err(ControlError::Validation(format!(
                "invalid output connector '{}'",
                self.connector
            )));
        }
        if self.physical_px[0] == 0 || self.physical_px[1] == 0 {
            return Err(ControlError::Validation(format!(
                "output '{}' physical_px dimensions must be > 0",
                self.connector
            )));
        }
        if self.refresh_mhz == 0 {
            return Err(ControlError::Validation(format!(
                "output '{}' refresh_mhz must be > 0",
                self.connector
            )));
        }
        if !self.scale.is_finite() || self.scale <= 0.0 {
            return Err(ControlError::Validation(format!(
                "output '{}' scale must be finite and > 0.0",
                self.connector
            )));
        }
        if !matches!(self.vrr.as_str(), "off" | "on" | "fullscreen-only") {
            return Err(ControlError::Validation(format!(
                "output '{}' vrr must be one of off, on, fullscreen-only (got '{}')",
                self.connector, self.vrr
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputSettings {
    pub xkb_rules: String,
    pub xkb_model: String,
    pub xkb_layout: String,
    pub xkb_variant: String,
    pub xkb_options: String,
    pub kb_repeat_delay_ms: u32,
    pub kb_repeat_rate: u32,
    pub pointer_accel_profile: String,
    pub pointer_accel_speed: f64,
    pub pointer_natural_scroll: bool,
    pub touchpad_tap_to_click: bool,
    pub ime_enable: bool,
    pub ime_backend: String,
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            xkb_rules: "evdev".to_string(),
            xkb_model: "pc105".to_string(),
            xkb_layout: "us".to_string(),
            xkb_variant: String::new(),
            xkb_options: String::new(),
            kb_repeat_delay_ms: 300,
            kb_repeat_rate: 30,
            pointer_accel_profile: "flat".to_string(),
            pointer_accel_speed: 0.0,
            pointer_natural_scroll: false,
            touchpad_tap_to_click: true,
            ime_enable: false,
            ime_backend: "fcitx5".to_string(),
        }
    }
}

fn validate_conf_string(field: &str, value: &str) -> Result<(), ControlError> {
    if value
        .chars()
        .any(|c| matches!(c, '"' | '`' | '$' | '\\' | '\n' | '\r' | '\0') || c.is_ascii_control())
    {
        return Err(ControlError::Validation(format!(
            "input field '{field}' contains disallowed shell/control character"
        )));
    }
    Ok(())
}

impl InputSettings {
    pub fn validate(&self) -> Result<(), ControlError> {
        validate_conf_string("xkb_rules", &self.xkb_rules)?;
        validate_conf_string("xkb_model", &self.xkb_model)?;
        validate_conf_string("xkb_layout", &self.xkb_layout)?;
        validate_conf_string("xkb_variant", &self.xkb_variant)?;
        validate_conf_string("xkb_options", &self.xkb_options)?;
        validate_conf_string("pointer_accel_profile", &self.pointer_accel_profile)?;
        validate_conf_string("ime_backend", &self.ime_backend)?;

        if self.kb_repeat_delay_ms == 0 {
            return Err(ControlError::Validation(
                "kb_repeat_delay_ms must be > 0".to_string(),
            ));
        }
        if self.kb_repeat_rate == 0 {
            return Err(ControlError::Validation(
                "kb_repeat_rate must be > 0".to_string(),
            ));
        }
        if !matches!(self.pointer_accel_profile.as_str(), "flat" | "adaptive") {
            return Err(ControlError::Validation(format!(
                "pointer_accel_profile must be 'flat' or 'adaptive' (got '{}')",
                self.pointer_accel_profile
            )));
        }
        if !self.pointer_accel_speed.is_finite()
            || !(-1.0..=1.0).contains(&self.pointer_accel_speed)
        {
            return Err(ControlError::Validation(format!(
                "pointer_accel_speed must be finite and in -1.0..=1.0 (got {})",
                self.pointer_accel_speed
            )));
        }
        if !matches!(self.ime_backend.as_str(), "fcitx5" | "none") {
            return Err(ControlError::Validation(format!(
                "ime_backend must be 'fcitx5' or 'none' (got '{}')",
                self.ime_backend
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlConfig {
    #[serde(default = "default_contract_version")]
    pub version: u32,
    #[serde(default)]
    pub slots: SlotRegistry,
    #[serde(default)]
    pub outputs: Vec<OutputEntry>,
    #[serde(default)]
    pub input: InputSettings,
    #[serde(default = "default_power_profile")]
    pub power_profile_default: String,
}

impl Default for ControlConfig {
    fn default() -> Self {
        Self {
            version: CONTROL_CONTRACT_VERSION,
            slots: SlotRegistry::default(),
            outputs: Vec::new(),
            input: InputSettings::default(),
            power_profile_default: default_power_profile(),
        }
    }
}

#[derive(Serialize)]
struct OutputsFile<'a> {
    outputs: &'a [OutputEntry],
}

fn format_accel_speed(speed: f64) -> String {
    if speed == 0.0 {
        "0.0".to_string()
    } else if speed.fract() == 0.0 {
        format!("{speed:.1}")
    } else {
        format!("{speed}")
    }
}

fn bool_flag(value: bool) -> &'static str {
    if value {
        "1"
    } else {
        "0"
    }
}

impl ControlConfig {
    pub fn load_from_str(input: &str) -> Result<Self, ControlError> {
        let config: Self = toml::from_str(input)?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), ControlError> {
        if self.version == 0 {
            return Err(ControlError::Validation(
                "control config version must be >= 1".to_string(),
            ));
        }
        self.slots.validate()?;
        for output in &self.outputs {
            output.validate()?;
        }
        self.input.validate()?;
        if !matches!(
            self.power_profile_default.as_str(),
            "performance" | "balanced" | "power-saver"
        ) {
            return Err(ControlError::Validation(format!(
                "power_profile_default must be one of performance, balanced, power-saver (got '{}')",
                self.power_profile_default
            )));
        }
        Ok(())
    }

    pub fn render_outputs_toml(&self) -> Result<String, ControlError> {
        for output in &self.outputs {
            output.validate()?;
        }
        let body = toml::to_string_pretty(&OutputsFile {
            outputs: &self.outputs,
        })?;
        Ok(format!(
            "# Generated by tycho-control. User drop-ins belong in user.d/.\n{body}"
        ))
    }

    pub fn render_input_conf(&self) -> Result<String, ControlError> {
        self.input.validate()?;
        let i = &self.input;
        let speed = format_accel_speed(i.pointer_accel_speed);
        Ok(format!(
            "# Generated by tycho-control. User drop-ins belong in user.d/.\n\
TYCHO_XKB_RULES=\"{}\"\n\
TYCHO_XKB_MODEL=\"{}\"\n\
TYCHO_XKB_LAYOUT=\"{}\"\n\
TYCHO_XKB_VARIANT=\"{}\"\n\
TYCHO_XKB_OPTIONS=\"{}\"\n\
TYCHO_KB_REPEAT_DELAY_MS=\"{}\"\n\
TYCHO_KB_REPEAT_RATE=\"{}\"\n\
TYCHO_POINTER_ACCEL_PROFILE=\"{}\"\n\
TYCHO_POINTER_ACCEL_SPEED=\"{}\"\n\
TYCHO_POINTER_NATURAL_SCROLL=\"{}\"\n\
TYCHO_TOUCHPAD_TAP_TO_CLICK=\"{}\"\n\
TYCHO_IME_ENABLE=\"{}\"\n\
TYCHO_IME_BACKEND=\"{}\"\n",
            i.xkb_rules,
            i.xkb_model,
            i.xkb_layout,
            i.xkb_variant,
            i.xkb_options,
            i.kb_repeat_delay_ms,
            i.kb_repeat_rate,
            i.pointer_accel_profile,
            speed,
            bool_flag(i.pointer_natural_scroll),
            bool_flag(i.touchpad_tap_to_click),
            bool_flag(i.ime_enable),
            i.ime_backend,
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompileReport {
    pub version: u32,
    pub written_files: Vec<PathBuf>,
    pub preserved_user_d_files: Vec<PathBuf>,
}

fn ensure_not_symlink_target(path: &Path) -> Result<(), ControlError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(ControlError::Validation(format!(
                    "refusing to write through symlink target '{}'",
                    path.display()
                )));
            }
            if !meta.file_type().is_file() {
                return Err(ControlError::Validation(format!(
                    "target path '{}' exists and is not a regular file",
                    path.display()
                )));
            }
            Ok(())
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(ControlError::Io(err)),
    }
}

fn write_file_atomic(
    output_dir: &Path,
    filename: &str,
    contents: &str,
) -> Result<PathBuf, ControlError> {
    let target = output_dir.join(filename);
    ensure_not_symlink_target(&target)?;

    let pid = std::process::id();
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".{filename}.tmp.{pid}.{seq}");
    let tmp_path = output_dir.join(tmp_name);

    let write_res = (|| -> Result<(), ControlError> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, &target)?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res?;

    Ok(target)
}

fn collect_preserved_user_d_files(user_d_dir: &Path) -> Result<Vec<PathBuf>, ControlError> {
    let meta = match fs::symlink_metadata(user_d_dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(ControlError::Io(err)),
    };

    if !meta.file_type().is_dir() {
        return Ok(Vec::new());
    }

    let mut files = Vec::new();
    for entry in fs::read_dir(user_d_dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}

pub fn compile_configs(
    config: &ControlConfig,
    output_dir: &Path,
) -> Result<CompileReport, ControlError> {
    config.validate()?;

    let slots_toml = config.slots.to_toml_string()?;
    let outputs_toml = config.render_outputs_toml()?;
    let input_conf = config.render_input_conf()?;

    match fs::symlink_metadata(output_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err(ControlError::Validation(format!(
                    "output directory '{}' must be a real directory",
                    output_dir.display()
                )));
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(ControlError::Io(err)),
    }

    // Validate all target paths before modifying any file on disk.
    ensure_not_symlink_target(&output_dir.join("slots.toml"))?;
    ensure_not_symlink_target(&output_dir.join("outputs.toml"))?;
    ensure_not_symlink_target(&output_dir.join("input.conf"))?;

    fs::create_dir_all(output_dir)?;

    let slots_path = write_file_atomic(output_dir, "slots.toml", &slots_toml)?;
    let outputs_path = write_file_atomic(output_dir, "outputs.toml", &outputs_toml)?;
    let input_path = write_file_atomic(output_dir, "input.conf", &input_conf)?;

    let preserved_user_d_files = collect_preserved_user_d_files(&output_dir.join("user.d"))?;

    Ok(CompileReport {
        version: CONTROL_CONTRACT_VERSION,
        written_files: vec![slots_path, outputs_path, input_path],
        preserved_user_d_files,
    })
}

pub fn load_effective_slots(base_dir: &Path) -> Result<SlotRegistry, ControlError> {
    let mut effective = SlotRegistry::default();

    let base_slots = base_dir.join("slots.toml");
    match fs::symlink_metadata(&base_slots) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(ControlError::Validation(format!(
                    "refusing to read symlink '{}'",
                    base_slots.display()
                )));
            }
            if meta.file_type().is_file() {
                let raw = fs::read_to_string(&base_slots)?;
                let overlay = SlotRegistry::load_from_str(&raw)?;
                effective.merge_overlay(&overlay)?;
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(ControlError::Io(err)),
    }

    let user_d_dir = base_dir.join("user.d");
    match fs::symlink_metadata(&user_d_dir) {
        Ok(meta) if meta.file_type().is_dir() => {
            let mut dropins: Vec<(OsString, PathBuf)> = Vec::new();
            for entry in fs::read_dir(&user_d_dir)? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_file()
                    && path.extension().and_then(|ext| ext.to_str()) == Some("toml")
                {
                    dropins.push((entry.file_name(), path));
                }
            }
            dropins.sort_by(|a, b| a.0.cmp(&b.0));

            for (_, path) in dropins {
                let raw = fs::read_to_string(&path)?;
                let overlay = SlotRegistry::load_from_str(&raw)?;
                effective.merge_overlay(&overlay)?;
            }
        }
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(ControlError::Io(err)),
    }

    Ok(effective)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn make_temp_dir(label: &str) -> PathBuf {
        let pid = std::process::id();
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tycho-control-test-{label}-{pid}-{seq}"));
        fs::create_dir_all(&dir).expect("create test temp dir");
        dir
    }

    #[test]
    fn compiler_writes_atomically_and_preserves_user_d_dropins() {
        let dir = make_temp_dir("compiler");
        let user_d = dir.join("user.d");
        fs::create_dir_all(&user_d).expect("create user.d");

        let custom_toml_path = user_d.join("99-custom.toml");
        let custom_toml_bytes = br#"[slots.terminal]
id = "terminal"
category = "app"
command = "alacritty"
description = "User override terminal"
"#;
        fs::write(&custom_toml_path, custom_toml_bytes).expect("write 99-custom.toml");

        let readme_path = user_d.join("README.txt");
        let readme_bytes = b"User drop-in notes\n";
        fs::write(&readme_path, readme_bytes).expect("write README.txt");

        let config = ControlConfig {
            version: CONTROL_CONTRACT_VERSION,
            slots: SlotRegistry::default(),
            outputs: vec![OutputEntry {
                connector: "DP-1".to_string(),
                physical_px: [5120, 1440],
                refresh_mhz: 120000,
                scale: 1.0,
                position: Some([0, 0]),
                vrr: "fullscreen-only".to_string(),
                allow_tearing: true,
            }],
            input: InputSettings {
                xkb_layout: "us,de".to_string(),
                kb_repeat_delay_ms: 250,
                kb_repeat_rate: 40,
                pointer_accel_profile: "adaptive".to_string(),
                pointer_accel_speed: 0.25,
                pointer_natural_scroll: true,
                touchpad_tap_to_click: false,
                ime_enable: true,
                ime_backend: "fcitx5".to_string(),
                ..InputSettings::default()
            },
            power_profile_default: "performance".to_string(),
        };

        let report = compile_configs(&config, &dir).expect("compile_configs");
        assert_eq!(report.version, CONTROL_CONTRACT_VERSION);
        assert_eq!(report.written_files.len(), 3);
        assert_eq!(
            report.preserved_user_d_files,
            vec![custom_toml_path.clone(), readme_path.clone()]
        );

        // Verify slots.toml
        let slots_raw = fs::read_to_string(dir.join("slots.toml")).expect("read slots.toml");
        let parsed_slots = SlotRegistry::load_from_str(&slots_raw).expect("parse slots.toml");
        assert_eq!(parsed_slots, config.slots);

        // Verify outputs.toml
        let outputs_raw = fs::read_to_string(dir.join("outputs.toml")).expect("read outputs.toml");
        assert!(outputs_raw.contains("[[outputs]]"));
        assert!(outputs_raw.contains("connector = \"DP-1\""));
        assert!(outputs_raw.contains("vrr = \"fullscreen-only\""));
        assert!(outputs_raw.contains("allow_tearing = true"));

        // Verify input.conf
        let input_raw = fs::read_to_string(dir.join("input.conf")).expect("read input.conf");
        assert!(input_raw.contains("TYCHO_XKB_LAYOUT=\"us,de\""));
        assert!(input_raw.contains("TYCHO_KB_REPEAT_DELAY_MS=\"250\""));
        assert!(input_raw.contains("TYCHO_KB_REPEAT_RATE=\"40\""));
        assert!(input_raw.contains("TYCHO_POINTER_ACCEL_PROFILE=\"adaptive\""));
        assert!(input_raw.contains("TYCHO_POINTER_ACCEL_SPEED=\"0.25\""));
        assert!(input_raw.contains("TYCHO_POINTER_NATURAL_SCROLL=\"1\""));
        assert!(input_raw.contains("TYCHO_TOUCHPAD_TAP_TO_CLICK=\"0\""));
        assert!(input_raw.contains("TYCHO_IME_ENABLE=\"1\""));
        assert!(input_raw.contains("TYCHO_IME_BACKEND=\"fcitx5\""));

        // Verify user.d/ files remained byte-for-byte untouched
        assert_eq!(
            fs::read(&custom_toml_path).expect("read custom toml"),
            custom_toml_bytes
        );
        assert_eq!(fs::read(&readme_path).expect("read readme"), readme_bytes);

        // Verify load_effective_slots resolves user.d/ override while keeping defaults
        let effective = load_effective_slots(&dir).expect("load_effective_slots");
        assert_eq!(
            effective.get("terminal").map(|s| s.command.as_str()),
            Some("alacritty")
        );
        assert_eq!(
            effective.get("browser").map(|s| s.command.as_str()),
            Some("chromium")
        );

        // Verify invalid InputSettings fails without clobbering existing files
        let mut invalid_config = config.clone();
        invalid_config.input.xkb_layout = "us$(whoami)".to_string();
        assert!(compile_configs(&invalid_config, &dir).is_err());
        assert_eq!(
            fs::read_to_string(dir.join("input.conf")).expect("read preserved input.conf"),
            input_raw
        );

        // Verify symlink at input.conf is rejected without clobbering existing files
        let symlink_target = dir.join("decoy.conf");
        fs::write(&symlink_target, "DO_NOT_TOUCH\n").expect("write decoy");
        fs::remove_file(dir.join("input.conf")).expect("remove input.conf");
        symlink(&symlink_target, dir.join("input.conf")).expect("create symlink");

        let mut modified_config = config.clone();
        modified_config.outputs[0].vrr = "on".to_string();
        assert!(compile_configs(&modified_config, &dir).is_err());
        assert_eq!(
            fs::read_to_string(&symlink_target).expect("read decoy"),
            "DO_NOT_TOUCH\n"
        );
        // outputs.toml must also remain untouched because symlink check runs before any write
        assert_eq!(
            fs::read_to_string(dir.join("outputs.toml")).expect("read untouched outputs.toml"),
            outputs_raw
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
