use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use smithay::input::keyboard::{keysyms, Keysym};
use thiserror::Error;
use tycho_tiler::{Direction, Edge, KeyModEdge, SnapMode, ZonePreset};

use crate::ipc::IpcEvent;

/// Linux input event code for the primary (left) pointer button.
pub const BTN_LEFT: u32 = 0x110;

/// System-wide default keybind overlay path.
pub const SYSTEM_KEYBINDS_PATH: &str = "/etc/tycho/keybinds.toml";

/// Optional environment variable overriding the user `keybinds.toml` path.
pub const KEYBINDS_CONFIG_ENV: &str = "TYCHO_KEYBINDS_CONFIG";

/// System-wide default `input.conf` path.
pub const SYSTEM_INPUT_CONFIG_PATH: &str = "/etc/tycho/input.conf";

/// Optional environment variable overriding the `input.conf` path.
pub const INPUT_CONFIG_ENV: &str = "TYCHO_INPUT_CONFIG";

/// High-level compositor actions produced by [`InputRouter`] from unified keyboard input.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CompositorAction {
    ResizeEdge(Edge, Direction),
    MoveTile(Direction),
    EdgeJump(Direction),
    SwitchWorkspace(u32),
    ToggleFloating,
    ToggleFullscreen,
    ApplyZonePreset(ZonePreset),
    ExitSession,
    FocusNext { reverse: bool },
    FocusDirection(Direction),
    CloseFocused,
    MoveToWorkspace(u32),
    SpawnCommand { program: String, args: Vec<String> },
}

/// Backend-agnostic keyboard modifier snapshot fed into [`InputRouter`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ModifierState {
    pub logo: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
}

/// Output of a single key event processed by [`InputRouter`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputOutcome {
    pub action: Option<CompositorAction>,
    pub ipc_event: Option<IpcEvent>,
    pub consumed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct KeyCombo {
    logo: bool,
    shift: bool,
    ctrl: bool,
    alt: bool,
    keysym: u32,
}

impl KeyCombo {
    const fn new(logo: bool, shift: bool, ctrl: bool, alt: bool, keysym: u32) -> Self {
        Self {
            logo,
            shift,
            ctrl,
            alt,
            keysym: canonicalize_keysym(keysym),
        }
    }

    const fn meta(keysym: u32) -> Self {
        Self::new(true, false, false, false, keysym)
    }

    const fn meta_shift(keysym: u32) -> Self {
        Self::new(true, true, false, false, keysym)
    }

    const fn bare(keysym: u32) -> Self {
        Self::new(false, false, false, false, keysym)
    }
}

/// Errors produced when parsing or validating `keybinds.toml`.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum KeybindConfigError {
    #[error("failed to read keybind config `{path}`: {message}")]
    Io { path: PathBuf, message: String },
    #[error("failed to parse keybind TOML: {0}")]
    TomlParse(String),
    #[error("invalid key combination `{0}`")]
    InvalidKeyCombo(String),
    #[error("invalid action `{action}` for binding `{binding}`")]
    InvalidAction { binding: String, action: String },
    #[error(
        "binding `{binding}` conflicts with reserved Meta+W/A/S/D resize chord prefix (set `wasd_resize_chords = false` to override)"
    )]
    ReservedWasdChord { binding: String },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKeybindFile {
    #[serde(default)]
    wasd_resize_chords: Option<bool>,
    #[serde(default)]
    bindings: BTreeMap<String, RawBindingValue>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawBindingValue {
    Simple(String),
    Exec { exec: Vec<String> },
}

/// Declarative compositor keybind configuration layered from built-in defaults,
/// `/etc/tycho/keybinds.toml`, and `${XDG_CONFIG_HOME:-~/.config}/tycho/keybinds.toml`
/// (or `$TYCHO_KEYBINDS_CONFIG`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeybindConfig {
    pub wasd_resize_chords: bool,
    bindings: HashMap<KeyCombo, CompositorAction>,
}

impl Default for KeybindConfig {
    fn default() -> Self {
        let mut bindings = HashMap::new();

        // Tile movement & edge-jump on Meta + Arrow / Meta + Shift + Arrow.
        for (sym, dir) in [
            (keysyms::KEY_Up, Direction::Up),
            (keysyms::KEY_Down, Direction::Down),
            (keysyms::KEY_Left, Direction::Left),
            (keysyms::KEY_Right, Direction::Right),
        ] {
            bindings.insert(KeyCombo::meta(sym), CompositorAction::MoveTile(dir));
            bindings.insert(KeyCombo::meta_shift(sym), CompositorAction::EdgeJump(dir));
        }

        // Focus cycle & Vim-style directional focus / tile move.
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_Tab),
            CompositorAction::FocusNext { reverse: false },
        );
        bindings.insert(
            KeyCombo::meta_shift(keysyms::KEY_Tab),
            CompositorAction::FocusNext { reverse: true },
        );
        for (sym, dir) in [
            (keysyms::KEY_h, Direction::Left),
            (keysyms::KEY_j, Direction::Down),
            (keysyms::KEY_k, Direction::Up),
            (keysyms::KEY_l, Direction::Right),
        ] {
            bindings.insert(KeyCombo::meta(sym), CompositorAction::FocusDirection(dir));
            bindings.insert(KeyCombo::meta_shift(sym), CompositorAction::MoveTile(dir));
        }

        // Window mode & lifecycle actions.
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_f),
            CompositorAction::ToggleFullscreen,
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_space),
            CompositorAction::ToggleFloating,
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_q),
            CompositorAction::CloseFocused,
        );
        bindings.insert(
            KeyCombo::meta_shift(keysyms::KEY_c),
            CompositorAction::CloseFocused,
        );
        bindings.insert(
            KeyCombo::meta_shift(keysyms::KEY_q),
            CompositorAction::ExitSession,
        );

        // Workspaces 1..=9 (switch and move active window).
        for (sym, idx) in [
            (keysyms::KEY_1, 1),
            (keysyms::KEY_2, 2),
            (keysyms::KEY_3, 3),
            (keysyms::KEY_4, 4),
            (keysyms::KEY_5, 5),
            (keysyms::KEY_6, 6),
            (keysyms::KEY_7, 7),
            (keysyms::KEY_8, 8),
            (keysyms::KEY_9, 9),
        ] {
            bindings.insert(KeyCombo::meta(sym), CompositorAction::SwitchWorkspace(idx));
            bindings.insert(
                KeyCombo::meta_shift(sym),
                CompositorAction::MoveToWorkspace(idx),
            );
        }

        // Zone presets.
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_F1),
            CompositorAction::ApplyZonePreset(ZonePreset::Cockpit),
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_F2),
            CompositorAction::ApplyZonePreset(ZonePreset::TripleEqual),
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_F3),
            CompositorAction::ApplyZonePreset(ZonePreset::Dual16x9),
        );

        // Desktop slot, launcher, capture, lock, and power bindings.
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_Return),
            spawn_cmd("tycho-slot-launch", &["terminal"]),
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_r),
            spawn_cmd("tycho-launcher", &["--spotlight"]),
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_slash),
            spawn_cmd("tycho-launcher", &[]),
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_b),
            spawn_cmd("tycho-slot-launch", &["browser"]),
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_e),
            spawn_cmd("tycho-slot-launch", &["--in-terminal", "file_manager"]),
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_Escape),
            spawn_cmd("tycho-lock", &[]),
        );
        bindings.insert(
            KeyCombo::meta(keysyms::KEY_BackSpace),
            spawn_cmd("tycho-power-session", &["--menu"]),
        );
        bindings.insert(
            KeyCombo::bare(keysyms::KEY_Print),
            spawn_cmd("tycho-capture", &["full"]),
        );
        bindings.insert(
            KeyCombo::new(false, true, false, false, keysyms::KEY_Print),
            spawn_cmd("tycho-capture", &["region"]),
        );

        // Hardware XF86 media/brightness/power keys (no Meta required).
        for (sym, key_name) in [
            (keysyms::KEY_XF86AudioRaiseVolume, "volume-up"),
            (keysyms::KEY_XF86AudioLowerVolume, "volume-down"),
            (keysyms::KEY_XF86AudioMute, "volume-mute"),
            (keysyms::KEY_XF86AudioMicMute, "mic-mute"),
            (keysyms::KEY_XF86MonBrightnessUp, "brightness-up"),
            (keysyms::KEY_XF86MonBrightnessDown, "brightness-down"),
            (keysyms::KEY_XF86AudioPlay, "media-play-pause"),
            (keysyms::KEY_XF86AudioNext, "media-next"),
            (keysyms::KEY_XF86AudioPrev, "media-prev"),
        ] {
            bindings.insert(
                KeyCombo::bare(sym),
                spawn_cmd("tycho-power-session", &["--key", key_name]),
            );
        }
        bindings.insert(
            KeyCombo::bare(keysyms::KEY_XF86PowerOff),
            spawn_cmd("tycho-power-session", &["--menu"]),
        );

        Self {
            wasd_resize_chords: true,
            bindings,
        }
    }
}

impl KeybindConfig {
    /// Applies a parsed TOML overlay onto this configuration, updating
    /// `wasd_resize_chords`, inserting/overriding bindings, and unbinding `"none"`.
    pub fn apply_overlay_from_str(&mut self, contents: &str) -> Result<(), KeybindConfigError> {
        let raw: RawKeybindFile = toml::from_str(contents)
            .map_err(|err| KeybindConfigError::TomlParse(err.to_string()))?;

        let next_wasd = raw.wasd_resize_chords.unwrap_or(self.wasd_resize_chords);
        let mut parsed_entries = Vec::with_capacity(raw.bindings.len());

        for (binding_str, action_val) in &raw.bindings {
            let combo = parse_key_combo(binding_str)?;
            if next_wasd
                && combo.logo
                && !combo.ctrl
                && !combo.alt
                && keysym_to_edge_mod(combo.keysym).is_some()
            {
                return Err(KeybindConfigError::ReservedWasdChord {
                    binding: binding_str.clone(),
                });
            }
            let action = parse_action(binding_str, action_val)?;
            parsed_entries.push((combo, action));
        }

        self.wasd_resize_chords = next_wasd;
        for (combo, action) in parsed_entries {
            match action {
                Some(act) => {
                    self.bindings.insert(combo, act);
                }
                None => {
                    self.bindings.remove(&combo);
                }
            }
        }

        Ok(())
    }

    fn lookup(
        &self,
        keysym: Keysym,
        raw_keysym: Option<Keysym>,
        modifiers: ModifierState,
    ) -> Option<&CompositorAction> {
        let primary = KeyCombo::new(
            modifiers.logo,
            modifiers.shift,
            modifiers.ctrl,
            modifiers.alt,
            keysym.raw(),
        );
        if let Some(action) = self.bindings.get(&primary) {
            return Some(action);
        }

        if let Some(raw_ks) = raw_keysym {
            let fallback = KeyCombo::new(
                modifiers.logo,
                modifiers.shift,
                modifiers.ctrl,
                modifiers.alt,
                raw_ks.raw(),
            );
            if let Some(action) = self.bindings.get(&fallback) {
                return Some(action);
            }
        }

        if modifiers.shift {
            if let Some(unshifted) = shifted_digit_to_base(keysym.raw()) {
                let fallback = KeyCombo::new(
                    modifiers.logo,
                    modifiers.shift,
                    modifiers.ctrl,
                    modifiers.alt,
                    unshifted,
                );
                if let Some(action) = self.bindings.get(&fallback) {
                    return Some(action);
                }
            }
        }

        None
    }
}

/// Parses a `keybinds.toml` string layered on top of built-in defaults.
pub fn load_keybinds_from_str(contents: &str) -> Result<KeybindConfig, KeybindConfigError> {
    let mut config = KeybindConfig::default();
    config.apply_overlay_from_str(contents)?;
    Ok(config)
}

/// Reads and parses a `keybinds.toml` file layered on top of built-in defaults.
pub fn load_keybinds_file(path: &Path) -> Result<KeybindConfig, KeybindConfigError> {
    let contents = fs::read_to_string(path).map_err(|err| KeybindConfigError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    })?;
    load_keybinds_from_str(&contents)
}

/// Loads the effective [`KeybindConfig`] by layering:
/// 1. Built-in defaults
/// 2. `/etc/tycho/keybinds.toml` (when present)
/// 3. `$TYCHO_KEYBINDS_CONFIG` (if set and non-empty) or
///    `${XDG_CONFIG_HOME:-~/.config}/tycho/keybinds.toml` (when present)
pub fn load_effective_keybinds() -> Result<KeybindConfig, KeybindConfigError> {
    let mut config = KeybindConfig::default();

    let system_path = Path::new(SYSTEM_KEYBINDS_PATH);
    if system_path.exists() {
        let contents = fs::read_to_string(system_path).map_err(|err| KeybindConfigError::Io {
            path: system_path.to_path_buf(),
            message: err.to_string(),
        })?;
        config.apply_overlay_from_str(&contents)?;
    }

    if let Some(explicit) = env::var_os(KEYBINDS_CONFIG_ENV).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(explicit);
        let contents = fs::read_to_string(&path).map_err(|err| KeybindConfigError::Io {
            path,
            message: err.to_string(),
        })?;
        config.apply_overlay_from_str(&contents)?;
        return Ok(config);
    }

    if let Some(user_path) = default_user_keybinds_path() {
        if user_path.exists() {
            let contents =
                fs::read_to_string(&user_path).map_err(|err| KeybindConfigError::Io {
                    path: user_path,
                    message: err.to_string(),
                })?;
            config.apply_overlay_from_str(&contents)?;
        }
    }

    Ok(config)
}

fn default_user_keybinds_path() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("tycho").join("keybinds.toml"));
    }
    env::var_os("HOME").filter(|v| !v.is_empty()).map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("tycho")
            .join("keybinds.toml")
    })
}

/// Pointer acceleration profile matching `libinput` and `components/input-config/config/input.conf`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerAccelProfile {
    Flat,
    Adaptive,
}

/// Errors produced when loading or validating `input.conf` / `TYCHO_*` input settings.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum InputConfigError {
    #[error("failed to read input config `{path}`: {message}")]
    Io { path: PathBuf, message: String },
    #[error("invalid line {line} in input config: `{content}`")]
    InvalidLine { line: usize, content: String },
    #[error("invalid value `{value}` for `{key}`: {reason}")]
    InvalidValue {
        key: String,
        value: String,
        reason: String,
    },
}

/// Effective keyboard XKB, repeat timing, and `libinput` pointer/touchpad configuration
/// parsed from `input.conf` and `TYCHO_*` / `XKB_DEFAULT_*` environment variables.
#[derive(Debug, Clone, PartialEq)]
pub struct CompositorInputConfig {
    pub xkb_rules: String,
    pub xkb_model: String,
    pub xkb_layout: String,
    pub xkb_variant: String,
    pub xkb_options: Option<String>,
    pub kb_repeat_delay_ms: i32,
    pub kb_repeat_rate: i32,
    pub pointer_accel_profile: PointerAccelProfile,
    pub pointer_accel_speed: f64,
    pub pointer_natural_scroll: bool,
    pub touchpad_tap_to_click: bool,
}

impl Default for CompositorInputConfig {
    fn default() -> Self {
        Self {
            xkb_rules: "evdev".to_string(),
            xkb_model: "pc105".to_string(),
            xkb_layout: "us".to_string(),
            xkb_variant: String::new(),
            xkb_options: None,
            kb_repeat_delay_ms: 300,
            kb_repeat_rate: 30,
            pointer_accel_profile: PointerAccelProfile::Flat,
            pointer_accel_speed: 0.0,
            pointer_natural_scroll: false,
            touchpad_tap_to_click: true,
        }
    }
}

impl CompositorInputConfig {
    /// Parses a `KEY=VALUE` `input.conf` document and applies its settings atomically
    /// onto `self`. If any line or value is invalid, `self` is left unmodified.
    pub fn parse_input_conf_str(&mut self, contents: &str) -> Result<(), InputConfigError> {
        let mut candidate = self.clone();
        for (idx, raw_line) in contents.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once('=') else {
                return Err(InputConfigError::InvalidLine {
                    line: line_no,
                    content: trimmed.to_string(),
                });
            };
            let key = raw_key.trim();
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(InputConfigError::InvalidLine {
                    line: line_no,
                    content: trimmed.to_string(),
                });
            }
            let val_trimmed = raw_val.trim_end_matches([' ', '\t']);
            let value = unquote_input_conf_value(key, val_trimmed)?;
            candidate.apply_key_value(key, value)?;
        }
        *self = candidate;
        Ok(())
    }

    fn apply_key_value(&mut self, key: &str, value: &str) -> Result<(), InputConfigError> {
        match key {
            "TYCHO_XKB_RULES" | "XKB_DEFAULT_RULES" => {
                self.xkb_rules = value.to_string();
            }
            "TYCHO_XKB_MODEL" | "XKB_DEFAULT_MODEL" => {
                self.xkb_model = value.to_string();
            }
            "TYCHO_XKB_LAYOUT" | "XKB_DEFAULT_LAYOUT" => {
                if value.trim().is_empty() {
                    return Err(InputConfigError::InvalidValue {
                        key: key.to_string(),
                        value: value.to_string(),
                        reason: "must be non-empty".to_string(),
                    });
                }
                self.xkb_layout = value.to_string();
            }
            "TYCHO_XKB_VARIANT" | "XKB_DEFAULT_VARIANT" => {
                self.xkb_variant = value.to_string();
            }
            "TYCHO_XKB_OPTIONS" | "XKB_DEFAULT_OPTIONS" => {
                self.xkb_options = if value.is_empty() {
                    None
                } else {
                    Some(value.to_string())
                };
            }
            "TYCHO_KB_REPEAT_DELAY_MS" => {
                self.kb_repeat_delay_ms = parse_positive_i32(key, value)?;
            }
            "TYCHO_KB_REPEAT_RATE" => {
                self.kb_repeat_rate = parse_positive_i32(key, value)?;
            }
            "TYCHO_POINTER_ACCEL_PROFILE" => {
                self.pointer_accel_profile = match value {
                    "flat" => PointerAccelProfile::Flat,
                    "adaptive" => PointerAccelProfile::Adaptive,
                    _ => {
                        return Err(InputConfigError::InvalidValue {
                            key: key.to_string(),
                            value: value.to_string(),
                            reason: "expected `flat` or `adaptive`".to_string(),
                        });
                    }
                };
            }
            "TYCHO_POINTER_ACCEL_SPEED" => {
                let speed: f64 = value.parse().map_err(|_| InputConfigError::InvalidValue {
                    key: key.to_string(),
                    value: value.to_string(),
                    reason: "expected finite decimal in [-1.0, 1.0]".to_string(),
                })?;
                if !speed.is_finite() || !(-1.0..=1.0).contains(&speed) {
                    return Err(InputConfigError::InvalidValue {
                        key: key.to_string(),
                        value: value.to_string(),
                        reason: "expected finite decimal in [-1.0, 1.0]".to_string(),
                    });
                }
                self.pointer_accel_speed = speed;
            }
            "TYCHO_POINTER_NATURAL_SCROLL" => {
                self.pointer_natural_scroll = parse_zero_one_bool(key, value)?;
            }
            "TYCHO_TOUCHPAD_TAP_TO_CLICK" => {
                self.touchpad_tap_to_click = parse_zero_one_bool(key, value)?;
            }
            _ => {
                // Ignore unrelated allowlisted/session keys (e.g. TYCHO_IME_*) safely.
            }
        }
        Ok(())
    }
}

fn unquote_input_conf_value<'a>(key: &str, raw: &'a str) -> Result<&'a str, InputConfigError> {
    if let Some(rest) = raw.strip_prefix('"') {
        if let Some(inner) = rest.strip_suffix('"') {
            return Ok(inner);
        }
        return Err(InputConfigError::InvalidValue {
            key: key.to_string(),
            value: raw.to_string(),
            reason: "unterminated double quote".to_string(),
        });
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        if let Some(inner) = rest.strip_suffix('\'') {
            return Ok(inner);
        }
        return Err(InputConfigError::InvalidValue {
            key: key.to_string(),
            value: raw.to_string(),
            reason: "unterminated single quote".to_string(),
        });
    }
    Ok(raw)
}

fn parse_positive_i32(key: &str, value: &str) -> Result<i32, InputConfigError> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(InputConfigError::InvalidValue {
            key: key.to_string(),
            value: value.to_string(),
            reason: "expected positive integer".to_string(),
        });
    }
    let parsed: i32 = value.parse().map_err(|_| InputConfigError::InvalidValue {
        key: key.to_string(),
        value: value.to_string(),
        reason: "expected positive integer".to_string(),
    })?;
    if parsed <= 0 {
        return Err(InputConfigError::InvalidValue {
            key: key.to_string(),
            value: value.to_string(),
            reason: "expected positive integer (> 0)".to_string(),
        });
    }
    Ok(parsed)
}

fn parse_zero_one_bool(key: &str, value: &str) -> Result<bool, InputConfigError> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(InputConfigError::InvalidValue {
            key: key.to_string(),
            value: value.to_string(),
            reason: "expected `0` or `1`".to_string(),
        }),
    }
}

fn default_user_input_conf_path_with<F>(get_env: &F) -> Option<PathBuf>
where
    F: Fn(&str) -> Option<std::ffi::OsString>,
{
    if let Some(xdg) = get_env("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("tycho").join("input.conf"));
    }
    get_env("HOME").filter(|v| !v.is_empty()).map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("tycho")
            .join("input.conf")
    })
}

/// Resolves the effective [`CompositorInputConfig`] matching `tycho-input-apply` precedence:
/// 1. Built-in defaults matching `components/input-config/config/input.conf`.
/// 2. If `explicit_path` is `Some(p)`, loads `p` (returning an error if unreadable or invalid).
/// 3. Else if `$TYCHO_INPUT_CONFIG` is set and non-empty, loads that file; otherwise layers
///    `/etc/tycho/input.conf` (if present) then `${XDG_CONFIG_HOME:-~/.config}/tycho/input.conf`
///    (if present), and finally applies `TYCHO_XKB_*` / `XKB_DEFAULT_*`, `TYCHO_KB_REPEAT_*`,
///    `TYCHO_POINTER_*`, and `TYCHO_TOUCHPAD_*` environment overrides.
pub fn resolve_effective_input_config(
    explicit_path: Option<&Path>,
) -> Result<CompositorInputConfig, InputConfigError> {
    resolve_effective_input_config_with(explicit_path, Path::new(SYSTEM_INPUT_CONFIG_PATH), |k| {
        env::var_os(k)
    })
}

fn resolve_effective_input_config_with<F>(
    explicit_path: Option<&Path>,
    system_path: &Path,
    get_env: F,
) -> Result<CompositorInputConfig, InputConfigError>
where
    F: Fn(&str) -> Option<std::ffi::OsString>,
{
    let mut cfg = CompositorInputConfig::default();

    if let Some(path) = explicit_path {
        let contents = fs::read_to_string(path).map_err(|err| InputConfigError::Io {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
        cfg.parse_input_conf_str(&contents)?;
        return Ok(cfg);
    }

    if let Some(env_path) = get_env(INPUT_CONFIG_ENV).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(env_path);
        let contents = fs::read_to_string(&path).map_err(|err| InputConfigError::Io {
            path,
            message: err.to_string(),
        })?;
        cfg.parse_input_conf_str(&contents)?;
    } else {
        if system_path.exists() {
            let contents = fs::read_to_string(system_path).map_err(|err| InputConfigError::Io {
                path: system_path.to_path_buf(),
                message: err.to_string(),
            })?;
            cfg.parse_input_conf_str(&contents)?;
        }
        if let Some(user_path) = default_user_input_conf_path_with(&get_env) {
            if user_path.exists() {
                let contents =
                    fs::read_to_string(&user_path).map_err(|err| InputConfigError::Io {
                        path: user_path,
                        message: err.to_string(),
                    })?;
                cfg.parse_input_conf_str(&contents)?;
            }
        }
    }

    let get_str =
        |key: &str| -> Option<String> { get_env(key).and_then(|val| val.into_string().ok()) };

    for (primary, fallback) in [
        ("TYCHO_XKB_RULES", "XKB_DEFAULT_RULES"),
        ("TYCHO_XKB_MODEL", "XKB_DEFAULT_MODEL"),
        ("TYCHO_XKB_LAYOUT", "XKB_DEFAULT_LAYOUT"),
        ("TYCHO_XKB_VARIANT", "XKB_DEFAULT_VARIANT"),
        ("TYCHO_XKB_OPTIONS", "XKB_DEFAULT_OPTIONS"),
    ] {
        if let Some(val) = get_str(primary) {
            cfg.apply_key_value(primary, &val)?;
        } else if let Some(val) = get_str(fallback) {
            cfg.apply_key_value(fallback, &val)?;
        }
    }

    for key in [
        "TYCHO_KB_REPEAT_DELAY_MS",
        "TYCHO_KB_REPEAT_RATE",
        "TYCHO_POINTER_ACCEL_PROFILE",
        "TYCHO_POINTER_ACCEL_SPEED",
        "TYCHO_POINTER_NATURAL_SCROLL",
        "TYCHO_TOUCHPAD_TAP_TO_CLICK",
    ] {
        if let Some(val) = get_str(key) {
            cfg.apply_key_value(key, &val)?;
        }
    }

    Ok(cfg)
}

fn spawn_cmd(program: &str, args: &[&str]) -> CompositorAction {
    CompositorAction::SpawnCommand {
        program: program.to_string(),
        args: args.iter().map(|s| (*s).to_string()).collect(),
    }
}

/// Unified, backend-agnostic input state machine shared across headless, `winit`,
/// `DRM/libinput`, and virtual input/seat paths.
///
/// Translates `Meta + W/A/S/D + Arrow` edge-resize chords, `Meta + Arrow` / `Meta + Shift + Arrow`
/// tile movement and edge-jump commands, workspace switching, focus navigation, window close,
/// zone presets, external command/slot hotkeys, Sticky floating snap modifiers, and
/// `Caps Lock` / `Num Lock` state transitions for OSD/IPC subscribers.
#[derive(Debug, Default)]
pub struct InputRouter {
    keybinds: KeybindConfig,
    modifiers: ModifierState,
    held_edges: Vec<KeyModEdge>,
    consumed_edge_keys: HashSet<KeyModEdge>,
    sticky_mod_active: bool,
    pointer_position: (f64, f64),
    pressed_buttons: HashSet<u32>,
}

impl InputRouter {
    /// Creates a new [`InputRouter`] with built-in default keybinds and all
    /// modifiers and held chord keys cleared.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new [`InputRouter`] configured with `keybinds`.
    pub fn with_keybinds(keybinds: KeybindConfig) -> Self {
        Self {
            keybinds,
            ..Self::default()
        }
    }

    /// Replaces the active [`KeybindConfig`], clearing any held chord state.
    pub fn set_keybinds(&mut self, keybinds: KeybindConfig) {
        self.keybinds = keybinds;
        self.clear_chords();
    }

    /// Returns the active [`KeybindConfig`].
    pub const fn keybinds(&self) -> &KeybindConfig {
        &self.keybinds
    }

    /// Returns the last observed modifier state.
    pub const fn modifiers(&self) -> ModifierState {
        self.modifiers
    }

    /// Returns the currently active edge selector (`W`/`A`/`S`/`D`) if held with `Meta`.
    pub fn active_edge(&self) -> Option<Edge> {
        self.held_edges.last().map(|edge_key| edge_key.to_edge())
    }

    /// Returns the last observed logical pointer position.
    pub const fn pointer_position(&self) -> (f64, f64) {
        self.pointer_position
    }

    /// Returns `true` if any pointer button is currently pressed.
    pub fn is_pointer_dragging(&self) -> bool {
        !self.pressed_buttons.is_empty()
    }

    /// Explicitly activates or deactivates the Sticky floating snap modifier override.
    pub fn set_sticky_modifier(&mut self, active: bool) {
        self.sticky_mod_active = active;
    }

    /// Clears held `WASD` edge-resize chord keys and consumed edge-key release
    /// tracking without altering modifier state, sticky override, pointer
    /// position, or pressed buttons.
    pub fn clear_chords(&mut self) {
        self.held_edges.clear();
        self.consumed_edge_keys.clear();
    }

    /// Returns [`SnapMode::MagneticAll`] when the Sticky modifier (`Meta + Shift` or explicit
    /// `sticky_mod_active`) is held, and [`SnapMode::Free`] otherwise.
    pub const fn snap_mode(&self) -> SnapMode {
        if self.sticky_mod_active || (self.modifiers.logo && self.modifiers.shift) {
            SnapMode::MagneticAll
        } else {
            SnapMode::Free
        }
    }

    /// Updates keyboard modifier state, clearing held `WASD` edge keys if `Meta` (`logo`)
    /// is released, and emits [`IpcEvent::ModifiersChanged`] whenever `caps_lock` or
    /// `num_lock` changes.
    pub fn update_modifiers(&mut self, modifiers: ModifierState) -> Option<IpcEvent> {
        let lock_changed = modifiers.caps_lock != self.modifiers.caps_lock
            || modifiers.num_lock != self.modifiers.num_lock;
        self.modifiers = modifiers;
        if !self.modifiers.logo {
            self.held_edges.clear();
        }
        if lock_changed {
            Some(IpcEvent::ModifiersChanged {
                caps_lock: self.modifiers.caps_lock,
                num_lock: self.modifiers.num_lock,
            })
        } else {
            None
        }
    }

    /// Processes a keyboard press or release event with its associated [`ModifierState`].
    pub fn handle_key(
        &mut self,
        keysym: Keysym,
        pressed: bool,
        modifiers: ModifierState,
    ) -> InputOutcome {
        self.handle_key_with_raw(keysym, None, pressed, modifiers)
    }

    /// Processes a keyboard press or release event with both its XKB-modified [`Keysym`]
    /// and optional unmodified/raw [`Keysym`] fallback (used for layout-independent
    /// shifted bindings such as `Meta + Shift + 1..9`).
    pub fn handle_key_with_raw(
        &mut self,
        keysym: Keysym,
        raw_keysym: Option<Keysym>,
        pressed: bool,
        modifiers: ModifierState,
    ) -> InputOutcome {
        let ipc_event = self.update_modifiers(modifiers);
        let raw = keysym.raw();

        if self.keybinds.wasd_resize_chords {
            if let Some(edge_key) = keysym_to_edge_mod(raw)
                .or_else(|| raw_keysym.and_then(|rk| keysym_to_edge_mod(rk.raw())))
            {
                if pressed {
                    if self.modifiers.logo && !self.modifiers.ctrl && !self.modifiers.alt {
                        self.held_edges.retain(|&existing| existing != edge_key);
                        self.held_edges.push(edge_key);
                        self.consumed_edge_keys.insert(edge_key);
                        return InputOutcome {
                            action: None,
                            ipc_event,
                            consumed: true,
                        };
                    }
                } else {
                    let prev_len = self.held_edges.len();
                    self.held_edges.retain(|&existing| existing != edge_key);
                    let was_consumed = self.consumed_edge_keys.remove(&edge_key);
                    if was_consumed || self.held_edges.len() < prev_len {
                        return InputOutcome {
                            action: None,
                            ipc_event,
                            consumed: true,
                        };
                    }
                }
            }
        }

        if !pressed {
            return InputOutcome {
                action: None,
                ipc_event,
                consumed: false,
            };
        }

        if let Some(edge) = self.active_edge() {
            let action =
                keysym_to_direction(raw).map(|dir| CompositorAction::ResizeEdge(edge, dir));
            return InputOutcome {
                action,
                ipc_event,
                consumed: true,
            };
        }

        let action = self
            .keybinds
            .lookup(keysym, raw_keysym, self.modifiers)
            .cloned();
        let consumed = action.is_some();
        InputOutcome {
            action,
            ipc_event,
            consumed,
        }
    }

    /// Updates the tracked logical pointer coordinates.
    pub fn handle_pointer_motion(&mut self, x: f64, y: f64) {
        self.pointer_position = (x, y);
    }

    /// Updates pressed pointer button state for floating drag tracking.
    pub fn handle_pointer_button(&mut self, button: u32, pressed: bool) {
        if pressed {
            self.pressed_buttons.insert(button);
        } else {
            self.pressed_buttons.remove(&button);
        }
    }
}

const fn canonicalize_keysym(raw: u32) -> u32 {
    match raw {
        keysyms::KEY_A..=keysyms::KEY_Z => raw - keysyms::KEY_A + keysyms::KEY_a,
        keysyms::KEY_ISO_Left_Tab => keysyms::KEY_Tab,
        other => other,
    }
}

const fn shifted_digit_to_base(raw: u32) -> Option<u32> {
    match raw {
        keysyms::KEY_exclam => Some(keysyms::KEY_1),
        keysyms::KEY_at => Some(keysyms::KEY_2),
        keysyms::KEY_numbersign => Some(keysyms::KEY_3),
        keysyms::KEY_dollar => Some(keysyms::KEY_4),
        keysyms::KEY_percent => Some(keysyms::KEY_5),
        keysyms::KEY_asciicircum => Some(keysyms::KEY_6),
        keysyms::KEY_ampersand => Some(keysyms::KEY_7),
        keysyms::KEY_asterisk => Some(keysyms::KEY_8),
        keysyms::KEY_parenleft => Some(keysyms::KEY_9),
        _ => None,
    }
}

const fn keysym_to_edge_mod(raw: u32) -> Option<KeyModEdge> {
    match raw {
        keysyms::KEY_w | keysyms::KEY_W => Some(KeyModEdge::W),
        keysyms::KEY_a | keysyms::KEY_A => Some(KeyModEdge::A),
        keysyms::KEY_s | keysyms::KEY_S => Some(KeyModEdge::S),
        keysyms::KEY_d | keysyms::KEY_D => Some(KeyModEdge::D),
        _ => None,
    }
}

const fn keysym_to_direction(raw: u32) -> Option<Direction> {
    match raw {
        keysyms::KEY_Up => Some(Direction::Up),
        keysyms::KEY_Down => Some(Direction::Down),
        keysyms::KEY_Left => Some(Direction::Left),
        keysyms::KEY_Right => Some(Direction::Right),
        _ => None,
    }
}

fn parse_key_combo(spec: &str) -> Result<KeyCombo, KeybindConfigError> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(KeybindConfigError::InvalidKeyCombo(spec.to_string()));
    }

    let mut logo = false;
    let mut shift = false;
    let mut ctrl = false;
    let mut alt = false;
    let mut keysym: Option<u32> = None;

    for raw_token in trimmed.split('+') {
        let token = raw_token.trim();
        if token.is_empty() {
            return Err(KeybindConfigError::InvalidKeyCombo(spec.to_string()));
        }
        match token.to_ascii_lowercase().as_str() {
            "meta" | "super" | "logo" | "mod4" => logo = true,
            "shift" => shift = true,
            "ctrl" | "control" => ctrl = true,
            "alt" | "mod1" => alt = true,
            key_name => {
                if keysym.is_some() {
                    return Err(KeybindConfigError::InvalidKeyCombo(spec.to_string()));
                }
                keysym = Some(
                    parse_key_name(key_name)
                        .ok_or_else(|| KeybindConfigError::InvalidKeyCombo(spec.to_string()))?,
                );
            }
        }
    }

    let Some(ks) = keysym else {
        return Err(KeybindConfigError::InvalidKeyCombo(spec.to_string()));
    };

    Ok(KeyCombo::new(logo, shift, ctrl, alt, ks))
}

fn parse_key_name(name: &str) -> Option<u32> {
    if name.len() == 1 {
        let b = name.as_bytes()[0];
        if b.is_ascii_lowercase() {
            return Some(keysyms::KEY_a + u32::from(b - b'a'));
        }
        if b.is_ascii_digit() {
            return Some(keysyms::KEY_0 + u32::from(b - b'0'));
        }
        if b == b'/' {
            return Some(keysyms::KEY_slash);
        }
    }

    match name {
        "return" | "enter" => Some(keysyms::KEY_Return),
        "tab" | "iso_left_tab" => Some(keysyms::KEY_Tab),
        "space" => Some(keysyms::KEY_space),
        "escape" | "esc" => Some(keysyms::KEY_Escape),
        "backspace" => Some(keysyms::KEY_BackSpace),
        "slash" => Some(keysyms::KEY_slash),
        "print" | "printscreen" => Some(keysyms::KEY_Print),
        "up" => Some(keysyms::KEY_Up),
        "down" => Some(keysyms::KEY_Down),
        "left" => Some(keysyms::KEY_Left),
        "right" => Some(keysyms::KEY_Right),
        "f1" => Some(keysyms::KEY_F1),
        "f2" => Some(keysyms::KEY_F2),
        "f3" => Some(keysyms::KEY_F3),
        "f4" => Some(keysyms::KEY_F4),
        "f5" => Some(keysyms::KEY_F5),
        "f6" => Some(keysyms::KEY_F6),
        "f7" => Some(keysyms::KEY_F7),
        "f8" => Some(keysyms::KEY_F8),
        "f9" => Some(keysyms::KEY_F9),
        "f10" => Some(keysyms::KEY_F10),
        "f11" => Some(keysyms::KEY_F11),
        "f12" => Some(keysyms::KEY_F12),
        "minus" => Some(keysyms::KEY_minus),
        "equal" => Some(keysyms::KEY_equal),
        "comma" => Some(keysyms::KEY_comma),
        "period" => Some(keysyms::KEY_period),
        "grave" => Some(keysyms::KEY_grave),
        "xf86audioraisevolume" => Some(keysyms::KEY_XF86AudioRaiseVolume),
        "xf86audiolowervolume" => Some(keysyms::KEY_XF86AudioLowerVolume),
        "xf86audiomute" => Some(keysyms::KEY_XF86AudioMute),
        "xf86audiomicmute" => Some(keysyms::KEY_XF86AudioMicMute),
        "xf86monbrightnessup" => Some(keysyms::KEY_XF86MonBrightnessUp),
        "xf86monbrightnessdown" => Some(keysyms::KEY_XF86MonBrightnessDown),
        "xf86audioplay" => Some(keysyms::KEY_XF86AudioPlay),
        "xf86audionext" => Some(keysyms::KEY_XF86AudioNext),
        "xf86audioprev" => Some(keysyms::KEY_XF86AudioPrev),
        "xf86poweroff" => Some(keysyms::KEY_XF86PowerOff),
        _ => None,
    }
}

fn parse_action(
    binding: &str,
    raw: &RawBindingValue,
) -> Result<Option<CompositorAction>, KeybindConfigError> {
    match raw {
        RawBindingValue::Exec { exec } => {
            let Some(program) = exec.first().filter(|p| !p.trim().is_empty()) else {
                return Err(KeybindConfigError::InvalidAction {
                    binding: binding.to_string(),
                    action: "exec requires a non-empty command vector".to_string(),
                });
            };
            Ok(Some(CompositorAction::SpawnCommand {
                program: program.clone(),
                args: exec[1..].to_vec(),
            }))
        }
        RawBindingValue::Simple(text) => {
            let trimmed = text.trim();
            match trimmed {
                "none" | "unbind" => Ok(None),
                "close_focused" => Ok(Some(CompositorAction::CloseFocused)),
                "toggle_floating" => Ok(Some(CompositorAction::ToggleFloating)),
                "toggle_fullscreen" => Ok(Some(CompositorAction::ToggleFullscreen)),
                "exit_session" => Ok(Some(CompositorAction::ExitSession)),
                "focus_next" => Ok(Some(CompositorAction::FocusNext { reverse: false })),
                "focus_prev" => Ok(Some(CompositorAction::FocusNext { reverse: true })),
                "focus_left" => Ok(Some(CompositorAction::FocusDirection(Direction::Left))),
                "focus_right" => Ok(Some(CompositorAction::FocusDirection(Direction::Right))),
                "focus_up" => Ok(Some(CompositorAction::FocusDirection(Direction::Up))),
                "focus_down" => Ok(Some(CompositorAction::FocusDirection(Direction::Down))),
                "move_left" => Ok(Some(CompositorAction::MoveTile(Direction::Left))),
                "move_right" => Ok(Some(CompositorAction::MoveTile(Direction::Right))),
                "move_up" => Ok(Some(CompositorAction::MoveTile(Direction::Up))),
                "move_down" => Ok(Some(CompositorAction::MoveTile(Direction::Down))),
                "edge_jump_left" => Ok(Some(CompositorAction::EdgeJump(Direction::Left))),
                "edge_jump_right" => Ok(Some(CompositorAction::EdgeJump(Direction::Right))),
                "edge_jump_up" => Ok(Some(CompositorAction::EdgeJump(Direction::Up))),
                "edge_jump_down" => Ok(Some(CompositorAction::EdgeJump(Direction::Down))),
                "zone_preset:cockpit" => {
                    Ok(Some(CompositorAction::ApplyZonePreset(ZonePreset::Cockpit)))
                }
                "zone_preset:triple_equal" => Ok(Some(CompositorAction::ApplyZonePreset(
                    ZonePreset::TripleEqual,
                ))),
                "zone_preset:dual_16x9" => Ok(Some(CompositorAction::ApplyZonePreset(
                    ZonePreset::Dual16x9,
                ))),
                other => {
                    if let Some(ws_str) = other.strip_prefix("workspace:") {
                        let idx =
                            ws_str
                                .parse::<u32>()
                                .ok()
                                .filter(|&n| n >= 1)
                                .ok_or_else(|| KeybindConfigError::InvalidAction {
                                    binding: binding.to_string(),
                                    action: trimmed.to_string(),
                                })?;
                        return Ok(Some(CompositorAction::SwitchWorkspace(idx)));
                    }
                    if let Some(ws_str) = other.strip_prefix("move_to_workspace:") {
                        let idx =
                            ws_str
                                .parse::<u32>()
                                .ok()
                                .filter(|&n| n >= 1)
                                .ok_or_else(|| KeybindConfigError::InvalidAction {
                                    binding: binding.to_string(),
                                    action: trimmed.to_string(),
                                })?;
                        return Ok(Some(CompositorAction::MoveToWorkspace(idx)));
                    }
                    if let Some(slot_id) = other.strip_prefix("slot:") {
                        let slot_id = slot_id.trim();
                        if slot_id.is_empty() {
                            return Err(KeybindConfigError::InvalidAction {
                                binding: binding.to_string(),
                                action: trimmed.to_string(),
                            });
                        }
                        return Ok(Some(spawn_cmd("tycho-slot-launch", &[slot_id])));
                    }
                    if let Some(slot_id) = other
                        .strip_prefix("slot_in_terminal:")
                        .or_else(|| other.strip_prefix("slot_terminal:"))
                    {
                        let slot_id = slot_id.trim();
                        if slot_id.is_empty() {
                            return Err(KeybindConfigError::InvalidAction {
                                binding: binding.to_string(),
                                action: trimmed.to_string(),
                            });
                        }
                        return Ok(Some(spawn_cmd(
                            "tycho-slot-launch",
                            &["--in-terminal", slot_id],
                        )));
                    }

                    Err(KeybindConfigError::InvalidAction {
                        binding: binding.to_string(),
                        action: trimmed.to_string(),
                    })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> ModifierState {
        ModifierState {
            logo: true,
            ..ModifierState::default()
        }
    }

    fn meta_shift() -> ModifierState {
        ModifierState {
            logo: true,
            shift: true,
            ..ModifierState::default()
        }
    }

    #[test]
    fn meta_wasd_arrow_chords_and_caps_lock_events() {
        let mut router = InputRouter::new();
        assert_eq!(router.snap_mode(), SnapMode::Free);

        // Hold Meta + W, then press Up -> ResizeEdge(Top, Up).
        let press_w = router.handle_key(Keysym::new(keysyms::KEY_w), true, meta());
        assert_eq!(press_w.action, None);
        assert_eq!(router.active_edge(), Some(Edge::Top));

        let resize_up = router.handle_key(Keysym::new(keysyms::KEY_Up), true, meta());
        assert_eq!(
            resize_up.action,
            Some(CompositorAction::ResizeEdge(Edge::Top, Direction::Up))
        );

        // Release W, then Meta + Right -> MoveTile(Right).
        let release_w = router.handle_key(Keysym::new(keysyms::KEY_w), false, meta());
        assert_eq!(release_w.action, None);
        assert_eq!(router.active_edge(), None);

        let move_right = router.handle_key(Keysym::new(keysyms::KEY_Right), true, meta());
        assert_eq!(
            move_right.action,
            Some(CompositorAction::MoveTile(Direction::Right))
        );

        // Meta + Shift + Right -> EdgeJump(Right).
        let edge_jump = router.handle_key(Keysym::new(keysyms::KEY_Right), true, meta_shift());
        assert_eq!(
            edge_jump.action,
            Some(CompositorAction::EdgeJump(Direction::Right))
        );

        // Floating drag with Meta + Shift held -> SnapMode::MagneticAll.
        router.handle_pointer_motion(1200.0, 500.0);
        router.handle_pointer_button(0x110, true);
        assert!(router.is_pointer_dragging());
        assert_eq!(router.snap_mode(), SnapMode::MagneticAll);

        // Release Shift -> SnapMode::Free unless explicit sticky override is active.
        let _ = router.update_modifiers(meta());
        assert_eq!(router.snap_mode(), SnapMode::Free);
        router.set_sticky_modifier(true);
        assert_eq!(router.snap_mode(), SnapMode::MagneticAll);
        router.set_sticky_modifier(false);
        router.handle_pointer_button(0x110, false);

        // Caps Lock transition emits IpcEvent::ModifiersChanged.
        let caps_mods = ModifierState {
            caps_lock: true,
            ..ModifierState::default()
        };
        let caps_event = router.update_modifiers(caps_mods);
        assert_eq!(
            caps_event,
            Some(IpcEvent::ModifiersChanged {
                caps_lock: true,
                num_lock: false,
            })
        );
        // Repeat with unchanged lock state emits None.
        assert_eq!(router.update_modifiers(caps_mods), None);
    }

    #[test]
    fn workspace_fullscreen_floating_and_exit_bindings() {
        let mut router = InputRouter::new();

        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_f), true, meta())
                .action,
            Some(CompositorAction::ToggleFullscreen)
        );
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_space), true, meta())
                .action,
            Some(CompositorAction::ToggleFloating)
        );
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_3), true, meta())
                .action,
            Some(CompositorAction::SwitchWorkspace(3))
        );
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_Q), true, meta_shift())
                .action,
            Some(CompositorAction::ExitSession)
        );
        // Meta + Q without Shift closes the focused window rather than exiting the session.
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_q), true, meta())
                .action,
            Some(CompositorAction::CloseFocused)
        );
        // Meta + Shift + C also closes the focused window.
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_C), true, meta_shift())
                .action,
            Some(CompositorAction::CloseFocused)
        );
        // Meta + Shift + 2 (shifted sym KEY_at with raw KEY_2) moves to workspace 2.
        assert_eq!(
            router
                .handle_key_with_raw(
                    Keysym::new(keysyms::KEY_at),
                    Some(Keysym::new(keysyms::KEY_2)),
                    true,
                    meta_shift(),
                )
                .action,
            Some(CompositorAction::MoveToWorkspace(2))
        );
        // Meta + Tab / Meta + Shift + ISO_Left_Tab cycle focus.
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_Tab), true, meta())
                .action,
            Some(CompositorAction::FocusNext { reverse: false })
        );
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_ISO_Left_Tab), true, meta_shift())
                .action,
            Some(CompositorAction::FocusNext { reverse: true })
        );
        // Zone presets and XF86 hardware keys work out of the box.
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_F1), true, meta())
                .action,
            Some(CompositorAction::ApplyZonePreset(ZonePreset::Cockpit))
        );
        assert_eq!(
            router
                .handle_key(
                    Keysym::new(keysyms::KEY_XF86AudioRaiseVolume),
                    true,
                    ModifierState::default()
                )
                .action,
            Some(spawn_cmd("tycho-power-session", &["--key", "volume-up"]))
        );
    }

    #[test]
    fn chord_prefix_consumed_without_leaking_to_client() {
        let mut router = InputRouter::new();

        // Plain `w` and `Ctrl + w` are not compositor keys and must not be consumed.
        let plain_w =
            router.handle_key(Keysym::new(keysyms::KEY_w), true, ModifierState::default());
        assert!(!plain_w.consumed);
        assert_eq!(plain_w.action, None);

        let ctrl = ModifierState {
            ctrl: true,
            ..ModifierState::default()
        };
        let ctrl_w = router.handle_key(Keysym::new(keysyms::KEY_w), true, ctrl);
        assert!(!ctrl_w.consumed);
        assert_eq!(ctrl_w.action, None);

        // Meta + c with no held chord edges is not consumed.
        let meta_c = router.handle_key(Keysym::new(keysyms::KEY_c), true, meta());
        assert!(!meta_c.consumed);
        assert_eq!(meta_c.action, None);

        // Meta + W press consumes the prefix without emitting an action yet.
        let press_w = router.handle_key(Keysym::new(keysyms::KEY_w), true, meta());
        assert!(press_w.consumed);
        assert_eq!(press_w.action, None);

        // Meta + Up with W held consumes and emits ResizeEdge(Top, Up).
        let press_up = router.handle_key(Keysym::new(keysyms::KEY_Up), true, meta());
        assert!(press_up.consumed);
        assert_eq!(
            press_up.action,
            Some(CompositorAction::ResizeEdge(Edge::Top, Direction::Up))
        );

        // Unbound key while chord edge is held is still consumed.
        let chord_c = router.handle_key(Keysym::new(keysyms::KEY_c), true, meta());
        assert!(chord_c.consumed);
        assert_eq!(chord_c.action, None);

        // Releasing W removes the held chord edge and is consumed.
        let release_w = router.handle_key(Keysym::new(keysyms::KEY_w), false, meta());
        assert!(release_w.consumed);
        assert_eq!(release_w.action, None);

        // Releasing W again when not held is not consumed.
        let extra_release_w = router.handle_key(Keysym::new(keysyms::KEY_w), false, meta());
        assert!(!extra_release_w.consumed);
        assert_eq!(extra_release_w.action, None);

        // Meta-first release: Meta + W pressed, Meta released (clears active_edge), then W released
        // must still be consumed so no orphan release leaks to clients.
        let press_w2 = router.handle_key(Keysym::new(keysyms::KEY_w), true, meta());
        assert!(press_w2.consumed);
        assert_eq!(router.active_edge(), Some(Edge::Top));
        let _ = router.update_modifiers(ModifierState::default());
        assert_eq!(router.active_edge(), None);
        let release_w_after_meta =
            router.handle_key(Keysym::new(keysyms::KEY_w), false, ModifierState::default());
        assert!(release_w_after_meta.consumed);
        assert_eq!(release_w_after_meta.action, None);

        // Plain W pressed without Meta and released must never be consumed.
        let plain_press =
            router.handle_key(Keysym::new(keysyms::KEY_w), true, ModifierState::default());
        assert!(!plain_press.consumed);
        let plain_release =
            router.handle_key(Keysym::new(keysyms::KEY_w), false, ModifierState::default());
        assert!(!plain_release.consumed);
    }

    #[test]
    fn keybind_config_parses_overrides_unbinds_and_protects_wasd_chords() {
        let valid_toml = r#"
[bindings]
"Meta+Return" = "slot:editor"
"Meta+B" = "none"
"Meta+Shift+P" = { exec = ["tycho-capture", "window"] }
"#;
        let config = load_keybinds_from_str(valid_toml).expect("valid keybinds.toml must parse");
        assert!(config.wasd_resize_chords);

        let mut router = InputRouter::with_keybinds(config);

        // Overridden Meta+Return now launches slot:editor.
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_Return), true, meta())
                .action,
            Some(spawn_cmd("tycho-slot-launch", &["editor"]))
        );

        // Unbound Meta+B returns None and is not consumed.
        let meta_b = router.handle_key(Keysym::new(keysyms::KEY_b), true, meta());
        assert_eq!(meta_b.action, None);
        assert!(!meta_b.consumed);

        // Custom exec binding Meta+Shift+P works.
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_P), true, meta_shift())
                .action,
            Some(spawn_cmd("tycho-capture", &["window"]))
        );

        // Meta+D+Right still performs ResizeEdge(Right, Right) without triggering any launcher.
        let press_d = router.handle_key(Keysym::new(keysyms::KEY_d), true, meta());
        assert!(press_d.consumed);
        assert_eq!(press_d.action, None);
        let press_right = router.handle_key(Keysym::new(keysyms::KEY_Right), true, meta());
        assert_eq!(
            press_right.action,
            Some(CompositorAction::ResizeEdge(Edge::Right, Direction::Right))
        );
        let _ = router.handle_key(Keysym::new(keysyms::KEY_d), false, meta());

        // Accidental override of reserved Meta+D while wasd_resize_chords = true is rejected.
        let conflicting_toml = r#"
[bindings]
"Meta+D" = { exec = ["tycho-launcher", "--spotlight"] }
"#;
        let err = load_keybinds_from_str(conflicting_toml)
            .expect_err("Meta+D override must fail when wasd_resize_chords = true");
        assert!(matches!(err, KeybindConfigError::ReservedWasdChord { .. }));

        // Explicitly disabling wasd_resize_chords allows binding Meta+D.
        let opt_out_toml = r#"
wasd_resize_chords = false

[bindings]
"Meta+D" = { exec = ["tycho-launcher", "--spotlight"] }
"#;
        let opt_out = load_keybinds_from_str(opt_out_toml)
            .expect("Meta+D override should succeed when wasd_resize_chords = false");
        assert!(!opt_out.wasd_resize_chords);
        let mut opt_out_router = InputRouter::with_keybinds(opt_out);
        assert_eq!(
            opt_out_router
                .handle_key(Keysym::new(keysyms::KEY_d), true, meta())
                .action,
            Some(spawn_cmd("tycho-launcher", &["--spotlight"]))
        );
    }

    #[test]
    fn input_conf_parser_honors_precedence_and_rejects_out_of_range_values() {
        use std::ffi::OsString;
        use std::time::{SystemTime, UNIX_EPOCH};

        // 1. Parse quoted and unquoted KEY=VALUE settings.
        let mut cfg = CompositorInputConfig::default();
        assert_eq!(cfg.kb_repeat_delay_ms, 300);
        assert_eq!(cfg.kb_repeat_rate, 30);
        assert_eq!(cfg.pointer_accel_profile, PointerAccelProfile::Flat);
        assert_eq!(cfg.pointer_accel_speed, 0.0);
        assert!(!cfg.pointer_natural_scroll);
        assert!(cfg.touchpad_tap_to_click);

        let sample = r#"
# Comment line
TYCHO_XKB_LAYOUT='de'
TYCHO_XKB_VARIANT=nodeadkeys
TYCHO_XKB_OPTIONS="ctrl:nocaps"
TYCHO_KB_REPEAT_DELAY_MS="220"
TYCHO_KB_REPEAT_RATE="45"
TYCHO_POINTER_ACCEL_PROFILE="adaptive"
TYCHO_POINTER_ACCEL_SPEED="-0.35"
TYCHO_POINTER_NATURAL_SCROLL="1"
TYCHO_TOUCHPAD_TAP_TO_CLICK="0"
TYCHO_IME_ENABLE="1"
"#;
        cfg.parse_input_conf_str(sample)
            .expect("valid input.conf must parse");
        assert_eq!(cfg.xkb_layout, "de");
        assert_eq!(cfg.xkb_variant, "nodeadkeys");
        assert_eq!(cfg.xkb_options.as_deref(), Some("ctrl:nocaps"));
        assert_eq!(cfg.kb_repeat_delay_ms, 220);
        assert_eq!(cfg.kb_repeat_rate, 45);
        assert_eq!(cfg.pointer_accel_profile, PointerAccelProfile::Adaptive);
        assert!((cfg.pointer_accel_speed - (-0.35)).abs() < 1e-9);
        assert!(cfg.pointer_natural_scroll);
        assert!(!cfg.touchpad_tap_to_click);

        // 2. Reject out-of-range / invalid values without mutating existing config.
        let snapshot = cfg.clone();
        for invalid in [
            "TYCHO_POINTER_ACCEL_SPEED=\"1.5\"\n",
            "TYCHO_KB_REPEAT_DELAY_MS=\"0\"\n",
            "TYCHO_KB_REPEAT_RATE=\"-10\"\n",
            "TYCHO_POINTER_ACCEL_PROFILE=\"turbo\"\n",
            "TYCHO_POINTER_NATURAL_SCROLL=\"yes\"\n",
            "TYCHO_TOUCHPAD_TAP_TO_CLICK=\"2\"\n",
            "TYCHO_XKB_LAYOUT=\"\"\n",
            "NOT_A_VALID_LINE\n",
        ] {
            let err = cfg
                .parse_input_conf_str(invalid)
                .expect_err("invalid input.conf must be rejected");
            assert!(
                matches!(
                    err,
                    InputConfigError::InvalidValue { .. } | InputConfigError::InvalidLine { .. }
                ),
                "unexpected error for `{invalid}`: {err:?}"
            );
            assert_eq!(cfg, snapshot, "failed parse must leave config unchanged");
        }

        // 3. Verify layering precedence: system -> XDG user -> env overrides, and explicit path.
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let base_dir = env::temp_dir().join(format!(
            "tycho-input-conf-test-{}-{stamp}",
            std::process::id()
        ));
        let sys_conf = base_dir.join("etc-input.conf");
        let xdg_dir = base_dir.join("xdg");
        let user_conf = xdg_dir.join("tycho").join("input.conf");
        let explicit_conf = base_dir.join("explicit.conf");
        fs::create_dir_all(user_conf.parent().expect("user_conf parent"))
            .expect("create test dirs");

        fs::write(
            &sys_conf,
            "TYCHO_KB_REPEAT_DELAY_MS=280\nTYCHO_KB_REPEAT_RATE=35\nTYCHO_POINTER_ACCEL_PROFILE=adaptive\n",
        )
        .expect("write sys_conf");
        fs::write(
            &user_conf,
            "TYCHO_KB_REPEAT_DELAY_MS=250\nTYCHO_POINTER_NATURAL_SCROLL=1\n",
        )
        .expect("write user_conf");
        fs::write(
            &explicit_conf,
            "TYCHO_KB_REPEAT_DELAY_MS=190\nTYCHO_KB_REPEAT_RATE=50\n",
        )
        .expect("write explicit_conf");

        // System + XDG user + env overrides (XKB_DEFAULT_LAYOUT overridden by TYCHO_XKB_LAYOUT).
        let layered = resolve_effective_input_config_with(None, &sys_conf, |k| match k {
            "XDG_CONFIG_HOME" => Some(xdg_dir.as_os_str().to_os_string()),
            "XKB_DEFAULT_LAYOUT" => Some(OsString::from("fr")),
            "TYCHO_XKB_LAYOUT" => Some(OsString::from("gb")),
            "TYCHO_KB_REPEAT_RATE" => Some(OsString::from("60")),
            _ => None,
        })
        .expect("layered resolution must succeed");
        assert_eq!(layered.kb_repeat_delay_ms, 250);
        assert_eq!(layered.kb_repeat_rate, 60);
        assert_eq!(layered.pointer_accel_profile, PointerAccelProfile::Adaptive);
        assert!(layered.pointer_natural_scroll);
        assert_eq!(layered.xkb_layout, "gb");

        // Explicit path ignores ambient env overrides and uses built-in defaults + explicit file.
        let explicit =
            resolve_effective_input_config_with(Some(&explicit_conf), &sys_conf, |k| match k {
                "TYCHO_KB_REPEAT_RATE" => Some(OsString::from("99")),
                _ => None,
            })
            .expect("explicit path resolution must succeed");
        assert_eq!(explicit.kb_repeat_delay_ms, 190);
        assert_eq!(explicit.kb_repeat_rate, 50);
        assert_eq!(explicit.pointer_accel_profile, PointerAccelProfile::Flat);

        // Missing explicit path returns Io error.
        let missing = resolve_effective_input_config(Some(&base_dir.join("missing.conf")))
            .expect_err("missing explicit path must error");
        assert!(matches!(missing, InputConfigError::Io { .. }));

        let _ = fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn non_meta_wasd_keybinds_fire_when_wasd_resize_chords_enabled() {
        let table = load_keybinds_from_str(
            r#"
[bindings]
"Ctrl+W" = "close_focused"
"Alt+D" = "toggle_floating"
"#,
        )
        .expect("valid TOML overlay");
        assert!(table.wasd_resize_chords);

        let mut router = InputRouter::with_keybinds(table);

        let ctrl_w = router.handle_key(
            Keysym::new(keysyms::KEY_w),
            true,
            ModifierState {
                ctrl: true,
                ..ModifierState::default()
            },
        );
        assert_eq!(ctrl_w.action, Some(CompositorAction::CloseFocused));
        assert!(ctrl_w.consumed);

        let alt_d = router.handle_key(
            Keysym::new(keysyms::KEY_d),
            true,
            ModifierState {
                alt: true,
                ..ModifierState::default()
            },
        );
        assert_eq!(alt_d.action, Some(CompositorAction::ToggleFloating));
        assert!(alt_d.consumed);

        let meta_only = ModifierState {
            logo: true,
            ..ModifierState::default()
        };
        let meta_w = router.handle_key(Keysym::new(keysyms::KEY_w), true, meta_only);
        assert_eq!(meta_w.action, None);
        assert!(meta_w.consumed);

        let resize = router.handle_key(Keysym::new(keysyms::KEY_Right), true, meta_only);
        assert_eq!(
            resize.action,
            Some(CompositorAction::ResizeEdge(Edge::Top, Direction::Right))
        );
        assert!(resize.consumed);
    }
}
