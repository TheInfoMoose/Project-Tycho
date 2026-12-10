use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tycho_tiler::{AspectProfile, PixelRect};

/// Default system-wide output profile configuration file loaded when `--outputs-config`
/// is omitted and no environment or user-level override exists.
pub const SYSTEM_OUTPUTS_CONFIG_PATH: &str = "/etc/tycho/outputs.toml";

/// Environment variable overriding the default `outputs.toml` search path when
/// `--outputs-config` is omitted.
pub const OUTPUTS_CONFIG_ENV: &str = "TYCHO_OUTPUT_PROFILES_FILE";

/// Minimum permitted refresh rate (in millihertz, `1 Hz`) used by [`FramePacer`].
pub const MIN_REFRESH_MHZ: u32 = 1_000;

/// Nanoseconds per second multiplied by `1_000` (since refresh rate is in millihertz).
const NS_PER_MILLIHERTZ_SEC: u64 = 1_000_000_000_000;

/// Per-output Variable Refresh Rate (VRR / Adaptive Sync) policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VrrMode {
    #[default]
    Off,
    On,
    FullscreenOnly,
}

/// Hardware VRR capability reported by the DRM/KMS output backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VrrSupportState {
    #[default]
    NotSupported,
    RequiresModeset,
    Supported,
}

/// Declarative physical/HiDPI output configuration prior to multi-output arrangement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputProfileConfig {
    pub connector: String,
    pub physical_px: (u32, u32),
    pub refresh_mhz: u32,
    pub scale: f64,
    pub position: Option<(i32, i32)>,
    #[serde(default)]
    pub vrr: VrrMode,
    #[serde(default)]
    pub allow_tearing: bool,
}

/// Validated, arranged output geometry in logical coordinates with its resolved
/// `tycho-tiler` [`AspectProfile`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedOutput {
    pub connector: String,
    pub physical_px: (u32, u32),
    pub refresh_mhz: u32,
    pub scale: f64,
    pub logical_rect: PixelRect,
    pub aspect_profile: AspectProfile,
    #[serde(default)]
    pub vrr: VrrMode,
    #[serde(default)]
    pub allow_tearing: bool,
}

/// Structured errors returned when validating or arranging outputs.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum OutputConfigError {
    #[error("output connector name must not be empty")]
    EmptyConnector,
    #[error("duplicate output connector `{0}`")]
    DuplicateConnector(String),
    #[error("invalid physical dimensions {physical_px:?} for connector `{connector}`")]
    InvalidPhysicalSize {
        connector: String,
        physical_px: (u32, u32),
    },
    #[error(
        "invalid HiDPI scale `{scale}` for connector `{connector}` (must be finite and > 0.0)"
    )]
    InvalidScale { connector: String, scale: f64 },
    #[error(
        "explicit logical positions overlap between `{first}` ({first_rect:?}) and `{second}` ({second_rect:?})"
    )]
    OverlappingExplicitOutputs {
        first: String,
        first_rect: PixelRect,
        second: String,
        second_rect: PixelRect,
    },
    #[error("auto-placed output `{connector}` exceeds i32 coordinate range")]
    CoordinateOverflow { connector: String },
    #[error("failed to read output config file: {0}")]
    Io(String),
    #[error("failed to parse output config TOML: {0}")]
    TomlParse(String),
}

#[derive(Deserialize)]
struct OutputProfilesFile {
    #[serde(default)]
    outputs: Vec<OutputProfileConfig>,
}

/// Parses an `outputs.toml` document containing `[[outputs]]` entries, validates them
/// via [`arrange_outputs`], and returns the parsed profiles.
pub fn load_output_profiles_from_str(
    contents: &str,
) -> Result<Vec<OutputProfileConfig>, OutputConfigError> {
    let file: OutputProfilesFile =
        toml::from_str(contents).map_err(|err| OutputConfigError::TomlParse(err.to_string()))?;
    arrange_outputs(&file.outputs)?;
    Ok(file.outputs)
}

/// Reads an `outputs.toml` file from `path` and parses/validates its `[[outputs]]` entries.
pub fn load_output_profiles_file(
    path: &Path,
) -> Result<Vec<OutputProfileConfig>, OutputConfigError> {
    let contents =
        fs::read_to_string(path).map_err(|err| OutputConfigError::Io(err.to_string()))?;
    load_output_profiles_from_str(&contents)
}

/// Resolves the effective `outputs.toml` profiles using explicit/env/user/system path
/// precedence:
///
/// 1. When `explicit_path` (`--outputs-config <PATH>`) is `Some(path)`, loads it strictly
///    via [`load_output_profiles_file`] (returning `Err` if missing or invalid).
/// 2. Otherwise checks in order: `env_path` (`$TYCHO_OUTPUT_PROFILES_FILE`), `user_path`
///    (`${XDG_CONFIG_HOME:-$HOME/.config}/tycho/outputs.toml`), and `system_path`
///    (`/etc/tycho/outputs.toml`). The first candidate that exists on disk is loaded and
///    validated (returning `Err` if unreadable, invalid TOML, or invalid arrangement).
/// 3. If no candidate exists on disk, returns `Ok(Vec::new())`.
pub fn resolve_effective_output_profiles_with_paths(
    explicit_path: Option<&Path>,
    env_path: Option<&Path>,
    user_path: Option<&Path>,
    system_path: &Path,
) -> Result<Vec<OutputProfileConfig>, OutputConfigError> {
    if let Some(path) = explicit_path {
        return load_output_profiles_file(path);
    }

    for candidate in [env_path, user_path, Some(system_path)]
        .into_iter()
        .flatten()
    {
        if !candidate.as_os_str().is_empty() && candidate.exists() {
            return load_output_profiles_file(candidate);
        }
    }

    Ok(Vec::new())
}

/// Resolves effective output profiles from `--outputs-config`, `$TYCHO_OUTPUT_PROFILES_FILE`,
/// `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/outputs.toml`, or `/etc/tycho/outputs.toml`.
pub fn resolve_effective_output_profiles(
    explicit_path: Option<&Path>,
) -> Result<Vec<OutputProfileConfig>, OutputConfigError> {
    let env_path = env::var_os(OUTPUTS_CONFIG_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let user_path = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })
        .map(|base| base.join("tycho").join("outputs.toml"));

    resolve_effective_output_profiles_with_paths(
        explicit_path,
        env_path.as_deref(),
        user_path.as_deref(),
        Path::new(SYSTEM_OUTPUTS_CONFIG_PATH),
    )
}

impl OutputProfileConfig {
    /// Validates physical dimensions and HiDPI scale, returning the rounded logical
    /// `(width, height)` clamped to at least `(1, 1)`.
    pub fn logical_size(&self) -> Result<(u32, u32), OutputConfigError> {
        if self.connector.trim().is_empty() {
            return Err(OutputConfigError::EmptyConnector);
        }
        let (w, h) = self.physical_px;
        if w == 0 || h == 0 {
            return Err(OutputConfigError::InvalidPhysicalSize {
                connector: self.connector.clone(),
                physical_px: self.physical_px,
            });
        }
        if !self.scale.is_finite() || self.scale <= 0.0 {
            return Err(OutputConfigError::InvalidScale {
                connector: self.connector.clone(),
                scale: self.scale,
            });
        }
        let logical_w = ((w as f64) / self.scale).round().max(1.0) as u32;
        let logical_h = ((h as f64) / self.scale).round().max(1.0) as u32;
        Ok((logical_w, logical_h))
    }
}

/// Validates and arranges a slice of [`OutputProfileConfig`] entries into non-overlapping
/// logical rectangles.
///
/// - Outputs with `position: Some((x, y))` are placed at their exact logical coordinates and
///   checked pairwise for overlap.
/// - Outputs with `position: None` are auto-placed left-to-right starting at `x = 0` (or at
///   the rightmost edge of already-placed explicit outputs) with zero logical overlap.
/// - The returned `Vec<ResolvedOutput>` preserves the input order of `configs`.
pub fn arrange_outputs(
    configs: &[OutputProfileConfig],
) -> Result<Vec<ResolvedOutput>, OutputConfigError> {
    let mut seen_connectors = HashSet::with_capacity(configs.len());
    let mut logical_sizes = Vec::with_capacity(configs.len());

    for cfg in configs {
        let size = cfg.logical_size()?;
        if !seen_connectors.insert(cfg.connector.as_str()) {
            return Err(OutputConfigError::DuplicateConnector(cfg.connector.clone()));
        }
        logical_sizes.push(size);
    }

    let mut resolved: Vec<Option<ResolvedOutput>> = vec![None; configs.len()];
    let mut explicit_placed: Vec<(&str, PixelRect)> = Vec::new();

    // Pass 1: place all explicit-position outputs and reject any pairwise overlap.
    for (idx, cfg) in configs.iter().enumerate() {
        if let Some((x, y)) = cfg.position {
            let (logical_w, logical_h) = logical_sizes[idx];
            let rect = PixelRect {
                x,
                y,
                width: logical_w,
                height: logical_h,
            };
            for &(other_name, other_rect) in &explicit_placed {
                if rects_overlap(rect, other_rect) {
                    return Err(OutputConfigError::OverlappingExplicitOutputs {
                        first: other_name.to_string(),
                        first_rect: other_rect,
                        second: cfg.connector.clone(),
                        second_rect: rect,
                    });
                }
            }
            explicit_placed.push((cfg.connector.as_str(), rect));
            resolved[idx] = Some(ResolvedOutput {
                connector: cfg.connector.clone(),
                physical_px: cfg.physical_px,
                refresh_mhz: cfg.refresh_mhz,
                scale: cfg.scale,
                logical_rect: rect,
                aspect_profile: AspectProfile::from_dimensions(logical_w, logical_h),
                vrr: cfg.vrr,
                allow_tearing: cfg.allow_tearing,
            });
        }
    }

    // Pass 2: auto-place remaining outputs (`position: None`) left-to-right with zero overlap.
    let mut next_x: i64 = explicit_placed
        .iter()
        .map(|(_, r)| (r.x as i64) + (r.width as i64))
        .max()
        .unwrap_or(0);

    for (idx, cfg) in configs.iter().enumerate() {
        if resolved[idx].is_some() {
            continue;
        }
        let x = i32::try_from(next_x).map_err(|_| OutputConfigError::CoordinateOverflow {
            connector: cfg.connector.clone(),
        })?;
        let (logical_w, logical_h) = logical_sizes[idx];
        let rect = PixelRect {
            x,
            y: 0,
            width: logical_w,
            height: logical_h,
        };
        next_x = next_x.checked_add(logical_w as i64).ok_or_else(|| {
            OutputConfigError::CoordinateOverflow {
                connector: cfg.connector.clone(),
            }
        })?;
        resolved[idx] = Some(ResolvedOutput {
            connector: cfg.connector.clone(),
            physical_px: cfg.physical_px,
            refresh_mhz: cfg.refresh_mhz,
            scale: cfg.scale,
            logical_rect: rect,
            aspect_profile: AspectProfile::from_dimensions(logical_w, logical_h),
            vrr: cfg.vrr,
            allow_tearing: cfg.allow_tearing,
        });
    }

    Ok(resolved.into_iter().flatten().collect())
}

const fn rects_overlap(a: PixelRect, b: PixelRect) -> bool {
    let a_x0 = a.x as i64;
    let a_x1 = a_x0 + a.width as i64;
    let a_y0 = a.y as i64;
    let a_y1 = a_y0 + a.height as i64;

    let b_x0 = b.x as i64;
    let b_x1 = b_x0 + b.width as i64;
    let b_y0 = b.y as i64;
    let b_y1 = b_y0 + b.height as i64;

    a_x0 < b_x1 && b_x0 < a_x1 && a_y0 < b_y1 && b_y0 < a_y1
}

/// Immediate vs. deferred VBlank commit decision produced by [`FramePacer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommitDecision {
    /// No VBlank is in flight; commit the snapped frame immediately.
    CommitNow,
    /// A page-flip is already pending; wait for the next VBlank callback before committing.
    WaitForVBlank,
}

/// Zero-animation VBlank frame pacer for instant-snap output commits.
///
/// Tracks the clamped output refresh period, whether a VBlank page-flip is currently
/// pending, and a monotonic frame counter without any geometry interpolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramePacer {
    refresh_mhz: u32,
    vblank_period_ns: u64,
    pending_vblank: bool,
    frame_count: u64,
}

impl FramePacer {
    /// Constructs a [`FramePacer`] from `refresh_mhz`, clamping rates below
    /// [`MIN_REFRESH_MHZ`] (`1_000 mHz`).
    pub const fn new(refresh_mhz: u32) -> Self {
        let effective = clamp_refresh_mhz(refresh_mhz);
        Self {
            refresh_mhz: effective,
            vblank_period_ns: NS_PER_MILLIHERTZ_SEC / (effective as u64),
            pending_vblank: false,
            frame_count: 0,
        }
    }

    /// Returns the clamped refresh rate in millihertz.
    pub const fn refresh_mhz(&self) -> u32 {
        self.refresh_mhz
    }

    /// Returns the VBlank period in nanoseconds.
    pub const fn vblank_period_ns(&self) -> u64 {
        self.vblank_period_ns
    }

    /// Returns the VBlank period as a [`Duration`].
    pub const fn vblank_period(&self) -> Duration {
        Duration::from_nanos(self.vblank_period_ns)
    }

    /// Returns the Wayland frame-callback refresh interval hint for the next presentation.
    ///
    /// When an asynchronous (`DRM_MODE_PAGE_FLIP_ASYNC`) tearing flip is active, returns
    /// [`Duration::ZERO`] so fullscreen `TearingHint::Async` clients submit their next frame
    /// immediately without VSync throttling; otherwise returns [`Self::vblank_period`].
    pub const fn frame_callback_interval(&self, tearing_active: bool) -> Duration {
        if tearing_active {
            Duration::ZERO
        } else {
            self.vblank_period()
        }
    }

    /// Returns `true` while a page-flip is awaiting its VBlank completion.
    pub const fn pending_vblank(&self) -> bool {
        self.pending_vblank
    }

    /// Returns the monotonic count of frames scheduled through this pacer.
    pub const fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Updates the target refresh rate (clamped `>= MIN_REFRESH_MHZ`) and recalculates
    /// the VBlank period.
    pub fn set_refresh_mhz(&mut self, refresh_mhz: u32) {
        let effective = clamp_refresh_mhz(refresh_mhz);
        self.refresh_mhz = effective;
        self.vblank_period_ns = NS_PER_MILLIHERTZ_SEC / (effective as u64);
    }

    /// Decides whether the next instant-snap frame should be committed immediately or wait
    /// for the in-flight VBlank.
    pub const fn decide_commit(&self) -> CommitDecision {
        if self.pending_vblank {
            CommitDecision::WaitForVBlank
        } else {
            CommitDecision::CommitNow
        }
    }

    /// Records that a frame commit has been submitted to the output backend and returns the
    /// updated monotonic frame counter.
    pub fn mark_commit_scheduled(&mut self) -> u64 {
        self.pending_vblank = true;
        self.frame_count = self.frame_count.saturating_add(1);
        self.frame_count
    }

    /// Marks the pending VBlank as complete so subsequent damage can commit immediately.
    pub fn on_vblank(&mut self) {
        self.pending_vblank = false;
    }
}

const fn clamp_refresh_mhz(refresh_mhz: u32) -> u32 {
    if refresh_mhz < MIN_REFRESH_MHZ {
        MIN_REFRESH_MHZ
    } else {
        refresh_mhz
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_output_hidpi_arrangement_and_frame_pacer() {
        let configs = vec![
            OutputProfileConfig {
                connector: "DP-1".to_string(),
                physical_px: (5120, 1440),
                refresh_mhz: 120_000,
                scale: 1.0,
                position: Some((0, 0)),
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
            OutputProfileConfig {
                connector: "DP-2".to_string(),
                physical_px: (3840, 2160),
                refresh_mhz: 60_000,
                scale: 2.0,
                position: None,
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
        ];

        let arranged = arrange_outputs(&configs).expect("valid multi-output config must arrange");
        assert_eq!(arranged.len(), 2);

        let dp1 = &arranged[0];
        assert_eq!(dp1.connector, "DP-1");
        assert_eq!(dp1.aspect_profile, AspectProfile::SuperUltrawide32x9);
        assert_eq!(
            dp1.logical_rect,
            PixelRect {
                x: 0,
                y: 0,
                width: 5120,
                height: 1440,
            }
        );

        let dp2 = &arranged[1];
        assert_eq!(dp2.connector, "DP-2");
        assert_eq!(dp2.aspect_profile, AspectProfile::Standard16x9);
        assert_eq!(
            dp2.logical_rect,
            PixelRect {
                x: 5120,
                y: 0,
                width: 1920,
                height: 1080,
            }
        );

        let mut pacer = FramePacer::new(dp1.refresh_mhz);
        assert_eq!(pacer.vblank_period_ns(), 8_333_333);
        assert_eq!(pacer.vblank_period(), Duration::from_nanos(8_333_333));
        assert_eq!(
            pacer.frame_callback_interval(false),
            Duration::from_nanos(8_333_333)
        );
        assert_eq!(pacer.frame_callback_interval(true), Duration::ZERO);
        assert_eq!(pacer.decide_commit(), CommitDecision::CommitNow);
        assert_eq!(pacer.mark_commit_scheduled(), 1);
        assert!(pacer.pending_vblank());
        assert_eq!(pacer.decide_commit(), CommitDecision::WaitForVBlank);
        pacer.on_vblank();
        assert!(!pacer.pending_vblank());
        assert_eq!(pacer.decide_commit(), CommitDecision::CommitNow);

        let clamped_pacer = FramePacer::new(0);
        assert_eq!(clamped_pacer.refresh_mhz(), MIN_REFRESH_MHZ);
        assert_eq!(clamped_pacer.vblank_period_ns(), 1_000_000_000);

        let zero_scale = vec![OutputProfileConfig {
            connector: "DP-3".to_string(),
            physical_px: (2560, 1440),
            refresh_mhz: 60_000,
            scale: 0.0,
            position: None,
            vrr: VrrMode::Off,
            allow_tearing: false,
        }];
        let err = arrange_outputs(&zero_scale).expect_err("scale = 0.0 must be rejected");
        assert!(matches!(
            err,
            OutputConfigError::InvalidScale { connector, .. } if connector == "DP-3"
        ));
    }

    #[test]
    fn rejects_non_finite_scale_and_overlapping_explicit_positions() {
        let nan_scale = vec![OutputProfileConfig {
            connector: "HDMI-A-1".to_string(),
            physical_px: (1920, 1080),
            refresh_mhz: 60_000,
            scale: f64::NAN,
            position: None,
            vrr: VrrMode::Off,
            allow_tearing: false,
        }];
        assert!(matches!(
            arrange_outputs(&nan_scale),
            Err(OutputConfigError::InvalidScale { .. })
        ));

        let overlapping = vec![
            OutputProfileConfig {
                connector: "DP-1".to_string(),
                physical_px: (2560, 1440),
                refresh_mhz: 60_000,
                scale: 1.0,
                position: Some((0, 0)),
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
            OutputProfileConfig {
                connector: "DP-2".to_string(),
                physical_px: (1920, 1080),
                refresh_mhz: 60_000,
                scale: 1.0,
                position: Some((2000, 0)),
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
        ];
        assert!(matches!(
            arrange_outputs(&overlapping),
            Err(OutputConfigError::OverlappingExplicitOutputs { .. })
        ));
    }

    #[test]
    fn load_output_profiles_parses_defaults_and_vrr_tearing_fields() {
        let valid_toml = r#"
[[outputs]]
connector = "DP-1"
physical_px = [2560, 1440]
refresh_mhz = 144000
scale = 1.0
position = [0, 0]

[[outputs]]
connector = "DP-2"
physical_px = [3840, 2160]
refresh_mhz = 120000
scale = 2.0
vrr = "fullscreen-only"
allow_tearing = true
"#;
        let profiles =
            load_output_profiles_from_str(valid_toml).expect("valid outputs.toml must parse");
        assert_eq!(profiles.len(), 2);

        assert_eq!(profiles[0].connector, "DP-1");
        assert_eq!(profiles[0].vrr, VrrMode::Off);
        assert!(!profiles[0].allow_tearing);

        assert_eq!(profiles[1].connector, "DP-2");
        assert_eq!(profiles[1].vrr, VrrMode::FullscreenOnly);
        assert!(profiles[1].allow_tearing);

        let arranged = arrange_outputs(&profiles).expect("parsed profiles must arrange");
        assert_eq!(arranged[0].vrr, VrrMode::Off);
        assert!(!arranged[0].allow_tearing);
        assert_eq!(arranged[1].vrr, VrrMode::FullscreenOnly);
        assert!(arranged[1].allow_tearing);

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        let temp_file = std::env::temp_dir().join(format!(
            "tycho-outputs-test-{}-{nanos}.toml",
            std::process::id()
        ));
        fs::write(&temp_file, valid_toml).expect("failed to write temp outputs.toml");
        let loaded_from_file =
            load_output_profiles_file(&temp_file).expect("file loader must parse valid TOML");
        assert_eq!(loaded_from_file, profiles);
        let _ = fs::remove_file(&temp_file);

        let missing_err = load_output_profiles_file(&temp_file)
            .expect_err("missing outputs.toml must return Io error");
        assert!(matches!(missing_err, OutputConfigError::Io(_)));

        let invalid_vrr = r#"
[[outputs]]
connector = "DP-1"
physical_px = [1920, 1080]
refresh_mhz = 60000
scale = 1.0
vrr = "bogus"
"#;
        assert!(matches!(
            load_output_profiles_from_str(invalid_vrr),
            Err(OutputConfigError::TomlParse(_))
        ));

        let overlapping_toml = r#"
[[outputs]]
connector = "DP-1"
physical_px = [2560, 1440]
refresh_mhz = 60000
scale = 1.0
position = [0, 0]

[[outputs]]
connector = "DP-2"
physical_px = [1920, 1080]
refresh_mhz = 60000
scale = 1.0
position = [2000, 0]
"#;
        assert!(matches!(
            load_output_profiles_from_str(overlapping_toml),
            Err(OutputConfigError::OverlappingExplicitOutputs { .. })
        ));
    }

    #[test]
    fn resolve_effective_output_profiles_precedence_and_missing_system_fallback() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "tycho-outputs-precedence-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&temp_dir).expect("failed to create temp test directory");

        let system_path = temp_dir.join("system-outputs.toml");
        let user_path = temp_dir.join("user-outputs.toml");
        let env_path = temp_dir.join("env-outputs.toml");
        let explicit_path = temp_dir.join("explicit-outputs.toml");
        let missing_explicit = temp_dir.join("missing-explicit.toml");

        let make_profile_toml = |connector: &str| {
            format!(
                r#"
[[outputs]]
connector = "{connector}"
physical_px = [1920, 1080]
refresh_mhz = 60000
scale = 1.0
"#
            )
        };

        // 1. No files exist -> Ok(vec![])
        let none_loaded = resolve_effective_output_profiles_with_paths(
            None,
            Some(&env_path),
            Some(&user_path),
            &system_path,
        )
        .expect("missing candidate files must return empty vec");
        assert!(none_loaded.is_empty());

        // 2. Only system_path exists -> loads system_path
        fs::write(&system_path, make_profile_toml("DP-SYSTEM"))
            .expect("failed to write system_path");
        let sys_loaded = resolve_effective_output_profiles_with_paths(
            None,
            Some(&env_path),
            Some(&user_path),
            &system_path,
        )
        .expect("system_path must load when only system exists");
        assert_eq!(sys_loaded.len(), 1);
        assert_eq!(sys_loaded[0].connector, "DP-SYSTEM");

        // 3. user_path preferred over system_path; non-existent env_path falls through to user_path
        fs::write(&user_path, make_profile_toml("DP-USER")).expect("failed to write user_path");
        let user_loaded = resolve_effective_output_profiles_with_paths(
            None,
            Some(&env_path),
            Some(&user_path),
            &system_path,
        )
        .expect("user_path must override system_path and env_path must fall through when missing");
        assert_eq!(user_loaded.len(), 1);
        assert_eq!(user_loaded[0].connector, "DP-USER");

        // 4. env_path preferred over user_path when env_path exists
        fs::write(&env_path, make_profile_toml("DP-ENV")).expect("failed to write env_path");
        let env_loaded = resolve_effective_output_profiles_with_paths(
            None,
            Some(&env_path),
            Some(&user_path),
            &system_path,
        )
        .expect("existing env_path must override user_path");
        assert_eq!(env_loaded.len(), 1);
        assert_eq!(env_loaded[0].connector, "DP-ENV");

        // 5. explicit_path preferred over all others; missing explicit_path returns Err
        fs::write(&explicit_path, make_profile_toml("DP-EXPLICIT"))
            .expect("failed to write explicit_path");
        let explicit_loaded = resolve_effective_output_profiles_with_paths(
            Some(&explicit_path),
            Some(&env_path),
            Some(&user_path),
            &system_path,
        )
        .expect("explicit_path must override all other candidates");
        assert_eq!(explicit_loaded.len(), 1);
        assert_eq!(explicit_loaded[0].connector, "DP-EXPLICIT");

        let missing_err = resolve_effective_output_profiles_with_paths(
            Some(&missing_explicit),
            Some(&env_path),
            Some(&user_path),
            &system_path,
        )
        .expect_err("missing explicit_path must return Err");
        assert!(matches!(missing_err, OutputConfigError::Io(_)));

        // 6. Existing system_path with invalid TOML returns Err
        fs::write(&system_path, "[[outputs]\ninvalid = [").expect("failed to write invalid TOML");
        let invalid_err =
            resolve_effective_output_profiles_with_paths(None, None, None, &system_path)
                .expect_err("invalid TOML in existing system_path must return Err");
        assert!(matches!(invalid_err, OutputConfigError::TomlParse(_)));

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
