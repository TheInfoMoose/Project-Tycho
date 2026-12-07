use std::process::Command;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version of the JSON audio status contract emitted by `tycho-audio-ctl`.
pub const AUDIO_CONTRACT_VERSION: u32 = 1;

/// Maximum permitted volume ceiling percentage (150% overboost cap).
pub const MAX_VOLUME_LIMIT_PCT: u16 = 150;

/// Target default PipeWire/WirePlumber audio endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioTarget {
    Sink,
    Source,
}

impl AudioTarget {
    /// Returns the WirePlumber symbolic node identifier for `wpctl`.
    pub const fn wpctl_id(self) -> &'static str {
        match self {
            Self::Sink => "@DEFAULT_AUDIO_SINK@",
            Self::Source => "@DEFAULT_AUDIO_SOURCE@",
        }
    }
}

/// Versioned JSON status payload consumed by `power-session`, `osd`, `bar`, and `tycho-control`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioStatus {
    pub version: u32,
    pub target: AudioTarget,
    pub volume_pct: u16,
    pub muted: bool,
    pub node_name: Option<String>,
    pub node_description: Option<String>,
}

/// Errors returned by `tycho-audio-ctl` operations.
#[derive(Debug, Error)]
pub enum AudioError {
    #[error("failed to parse wpctl volume output: {0}")]
    ParseVolume(String),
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
}

/// Parses standard `wpctl get-volume` stdout into `(volume_pct, muted)`.
///
/// Examples:
/// - `"Volume: 0.75"` -> `Ok((75, false))`
/// - `"Volume: 0.00 [MUTED]"` -> `Ok((0, true))`
/// - `"Volume: 1.25"` -> `Ok((125, false))`
pub fn parse_wpctl_volume(output: &str) -> Result<(u16, bool), AudioError> {
    let trimmed = output.trim();
    let rest = trimmed
        .strip_prefix("Volume:")
        .ok_or_else(|| AudioError::ParseVolume(format!("missing `Volume:` prefix in `{trimmed}`")))?
        .trim();

    let mut parts = rest.split_whitespace();
    let raw_scalar = parts
        .next()
        .ok_or_else(|| AudioError::ParseVolume(format!("missing volume scalar in `{trimmed}`")))?;

    let scalar: f64 = raw_scalar
        .parse()
        .map_err(|_| AudioError::ParseVolume(format!("invalid volume scalar `{raw_scalar}`")))?;

    if !scalar.is_finite() || scalar < 0.0 {
        return Err(AudioError::ParseVolume(format!(
            "volume scalar out of range: `{raw_scalar}`"
        )));
    }

    let rounded = (scalar * 100.0).round();
    if !rounded.is_finite() || rounded < 0.0 || rounded > f64::from(u16::MAX) {
        return Err(AudioError::ParseVolume(format!(
            "volume percentage overflow: `{raw_scalar}`"
        )));
    }
    let volume_pct = rounded as u16;

    let muted = match parts.next() {
        None => false,
        Some("[MUTED]") => {
            if let Some(extra) = parts.next() {
                return Err(AudioError::ParseVolume(format!(
                    "unexpected trailing token `{extra}` in `{trimmed}`"
                )));
            }
            true
        }
        Some(other) => {
            return Err(AudioError::ParseVolume(format!(
                "unexpected token `{other}` in `{trimmed}`"
            )));
        }
    };

    Ok((volume_pct, muted))
}

/// Extracts trimmed `node.name` and `node.description` string values from `wpctl inspect` output.
pub fn parse_wpctl_inspect(output: &str) -> (Option<String>, Option<String>) {
    let mut node_name = None;
    let mut node_description = None;

    for line in output.lines() {
        let cleaned = line.trim().trim_start_matches('*').trim();
        let Some((key, raw_val)) = cleaned.split_once('=') else {
            continue;
        };

        let key = key.trim();
        let val = raw_val.trim();
        let unquoted = val
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(val)
            .trim();

        if unquoted.is_empty() {
            continue;
        }

        match key {
            "node.name" => node_name = Some(unquoted.to_owned()),
            "node.description" => node_description = Some(unquoted.to_owned()),
            _ => {}
        }
    }

    (node_name, node_description)
}

/// Injectable command runner abstraction for `wpctl`.
pub trait WpctlRunner {
    fn run(&mut self, args: &[&str]) -> Result<String, AudioError>;
}

/// Production `WpctlRunner` invoking the host `wpctl` binary.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemWpctlRunner;

impl WpctlRunner for SystemWpctlRunner {
    fn run(&mut self, args: &[&str]) -> Result<String, AudioError> {
        let output = Command::new("wpctl")
            .args(args)
            .output()
            .map_err(|source| AudioError::CommandSpawn {
                program: "wpctl".to_owned(),
                source,
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(AudioError::CommandFailed {
                command: format!("wpctl {}", args.join(" ")),
                code: output.status.code(),
                stderr,
            });
        }

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

/// Stateful controller executing volume, mute, and status operations over a `WpctlRunner`.
#[derive(Debug)]
pub struct AudioController<R> {
    runner: R,
}

impl<R: WpctlRunner> AudioController<R> {
    pub fn new(runner: R) -> Self {
        Self { runner }
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    pub fn into_inner(self) -> R {
        self.runner
    }

    /// Queries current volume, mute state, and best-effort node metadata for `target`.
    pub fn status(&mut self, target: AudioTarget) -> Result<AudioStatus, AudioError> {
        let id = target.wpctl_id();
        let vol_out = self.runner.run(&["get-volume", id])?;
        let (volume_pct, muted) = parse_wpctl_volume(&vol_out)?;

        let (node_name, node_description) = match self.runner.run(&["inspect", id]) {
            Ok(inspect_out) => parse_wpctl_inspect(&inspect_out),
            Err(_) => (None, None),
        };

        Ok(AudioStatus {
            version: AUDIO_CONTRACT_VERSION,
            target,
            volume_pct,
            muted,
            node_name,
            node_description,
        })
    }

    /// Adjusts volume by `delta_pct` (positive raises with `-l` ceiling, negative lowers, 0 is a no-op).
    pub fn adjust_volume(
        &mut self,
        target: AudioTarget,
        delta_pct: i16,
        max_pct: u16,
    ) -> Result<AudioStatus, AudioError> {
        let clamped_max = max_pct.clamp(1, MAX_VOLUME_LIMIT_PCT);
        let id = target.wpctl_id();

        if delta_pct > 0 {
            let limit = format_wpctl_limit(clamped_max);
            let step = format!("{}%+", delta_pct.unsigned_abs());
            self.runner.run(&["set-volume", "-l", &limit, id, &step])?;
        } else if delta_pct < 0 {
            let step = format!("{}%-", delta_pct.unsigned_abs());
            self.runner.run(&["set-volume", id, &step])?;
        }

        self.status(target)
    }

    /// Sets volume to `pct` clamped to `0..=max_pct.clamp(1, MAX_VOLUME_LIMIT_PCT)`.
    pub fn set_volume(
        &mut self,
        target: AudioTarget,
        pct: u16,
        max_pct: u16,
    ) -> Result<AudioStatus, AudioError> {
        let clamped_max = max_pct.clamp(1, MAX_VOLUME_LIMIT_PCT);
        let clamped_pct = pct.min(clamped_max);
        let limit = format_wpctl_limit(clamped_max);
        let value = format!("{clamped_pct}%");
        let id = target.wpctl_id();

        self.runner.run(&["set-volume", "-l", &limit, id, &value])?;
        self.status(target)
    }

    /// Toggles mute state for `target` and returns fresh status.
    pub fn toggle_mute(&mut self, target: AudioTarget) -> Result<AudioStatus, AudioError> {
        let id = target.wpctl_id();
        self.runner.run(&["set-mute", id, "toggle"])?;
        self.status(target)
    }

    /// Explicitly sets mute state (`true` -> `1`, `false` -> `0`) for `target` and returns fresh status.
    pub fn set_mute(
        &mut self,
        target: AudioTarget,
        muted: bool,
    ) -> Result<AudioStatus, AudioError> {
        let id = target.wpctl_id();
        let flag = if muted { "1" } else { "0" };
        self.runner.run(&["set-mute", id, flag])?;
        self.status(target)
    }
}

fn format_wpctl_limit(max_pct: u16) -> String {
    format!("{:.2}", f64::from(max_pct) / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default)]
    struct MockWpctlRunner {
        calls: Vec<Vec<String>>,
        sink_volume: u16,
        sink_muted: bool,
        source_volume: u16,
        source_muted: bool,
    }

    impl MockWpctlRunner {
        fn new(sink_volume: u16, source_volume: u16) -> Self {
            Self {
                calls: Vec::new(),
                sink_volume,
                sink_muted: false,
                source_volume,
                source_muted: false,
            }
        }
    }

    impl WpctlRunner for MockWpctlRunner {
        fn run(&mut self, args: &[&str]) -> Result<String, AudioError> {
            self.calls
                .push(args.iter().map(|s| (*s).to_owned()).collect());

            match args {
                ["set-volume", "-l", limit, "@DEFAULT_AUDIO_SINK@", step] => {
                    let max_pct =
                        (limit.parse::<f64>().expect("valid limit") * 100.0).round() as u16;
                    if let Some(raw) = step.strip_suffix("%+") {
                        let delta: u16 = raw.parse().expect("valid delta");
                        self.sink_volume = self.sink_volume.saturating_add(delta).min(max_pct);
                    } else if let Some(raw) = step.strip_suffix('%') {
                        let target: u16 = raw.parse().expect("valid pct");
                        self.sink_volume = target.min(max_pct);
                    }
                    Ok(String::new())
                }
                ["set-volume", "@DEFAULT_AUDIO_SINK@", step] => {
                    if let Some(raw) = step.strip_suffix("%-") {
                        let delta: u16 = raw.parse().expect("valid delta");
                        self.sink_volume = self.sink_volume.saturating_sub(delta);
                    }
                    Ok(String::new())
                }
                ["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"] => {
                    self.sink_muted = !self.sink_muted;
                    Ok(String::new())
                }
                ["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"] => {
                    self.source_muted = !self.source_muted;
                    Ok(String::new())
                }
                ["get-volume", "@DEFAULT_AUDIO_SINK@"] => {
                    let suffix = if self.sink_muted { " [MUTED]" } else { "" };
                    Ok(format!(
                        "Volume: {:.2}{suffix}\n",
                        f64::from(self.sink_volume) / 100.0
                    ))
                }
                ["get-volume", "@DEFAULT_AUDIO_SOURCE@"] => {
                    let suffix = if self.source_muted { " [MUTED]" } else { "" };
                    Ok(format!(
                        "Volume: {:.2}{suffix}\n",
                        f64::from(self.source_volume) / 100.0
                    ))
                }
                ["inspect", "@DEFAULT_AUDIO_SINK@"] => Ok(concat!(
                    "id 42, type PipeWire:Interface:Node\n",
                    "    * media.class = \"Audio/Sink\"\n",
                    "    * node.description = \"Test Stereo Output\"\n",
                    "    * node.name = \"alsa_output.test_sink\"\n",
                )
                .to_owned()),
                ["inspect", "@DEFAULT_AUDIO_SOURCE@"] => Ok(concat!(
                    "id 43, type PipeWire:Interface:Node\n",
                    "    * media.class = \"Audio/Source\"\n",
                    "    * node.description = \"Test Microphone\"\n",
                    "    * node.name = \"alsa_input.test_source\"\n",
                )
                .to_owned()),
                other => Err(AudioError::CommandFailed {
                    command: format!("wpctl {}", other.join(" ")),
                    code: Some(1),
                    stderr: "unexpected mock args".to_owned(),
                }),
            }
        }
    }

    #[test]
    fn parse_wpctl_volume_handles_muted_overboost_and_invalid_input() {
        assert_eq!(parse_wpctl_volume("Volume: 0.75\n").unwrap(), (75, false));
        assert_eq!(
            parse_wpctl_volume("Volume: 0.00 [MUTED]\n").unwrap(),
            (0, true)
        );
        assert_eq!(
            parse_wpctl_volume("Volume: 1.25 [MUTED]").unwrap(),
            (125, true)
        );

        assert!(matches!(
            parse_wpctl_volume("Volume: -0.1"),
            Err(AudioError::ParseVolume(_))
        ));
        assert!(matches!(
            parse_wpctl_volume("Volume: NaN"),
            Err(AudioError::ParseVolume(_))
        ));
        assert!(matches!(
            parse_wpctl_volume("unexpected"),
            Err(AudioError::ParseVolume(_))
        ));
    }

    #[test]
    fn audio_controller_adjust_and_toggle_mute_emit_json_status() {
        let mut controller = AudioController::new(MockWpctlRunner::new(50, 80));

        let up_status = controller
            .adjust_volume(AudioTarget::Sink, 5, 150)
            .expect("up 5 should succeed");
        assert_eq!(up_status.version, AUDIO_CONTRACT_VERSION);
        assert_eq!(up_status.target, AudioTarget::Sink);
        assert_eq!(up_status.volume_pct, 55);
        assert!(!up_status.muted);
        assert_eq!(
            up_status.node_name.as_deref(),
            Some("alsa_output.test_sink")
        );
        assert_eq!(
            up_status.node_description.as_deref(),
            Some("Test Stereo Output")
        );

        let down_status = controller
            .adjust_volume(AudioTarget::Sink, -10, 150)
            .expect("down 10 should succeed");
        assert_eq!(down_status.volume_pct, 45);
        assert!(!down_status.muted);

        let sink_mute_status = controller
            .toggle_mute(AudioTarget::Sink)
            .expect("sink toggle_mute should succeed");
        assert_eq!(sink_mute_status.volume_pct, 45);
        assert!(sink_mute_status.muted);

        let source_mute_status = controller
            .toggle_mute(AudioTarget::Source)
            .expect("source toggle_mute should succeed");
        assert_eq!(source_mute_status.target, AudioTarget::Source);
        assert_eq!(source_mute_status.volume_pct, 80);
        assert!(source_mute_status.muted);
        assert_eq!(
            source_mute_status.node_name.as_deref(),
            Some("alsa_input.test_source")
        );
        assert_eq!(
            source_mute_status.node_description.as_deref(),
            Some("Test Microphone")
        );

        let json_str =
            serde_json::to_string(&source_mute_status).expect("status must serialize to JSON");
        let parsed: serde_json::Value =
            serde_json::from_str(&json_str).expect("serialized output must be valid JSON");
        assert_eq!(parsed["version"], 1);
        assert_eq!(parsed["target"], "source");
        assert_eq!(parsed["volume_pct"], 80);
        assert_eq!(parsed["muted"], true);
        assert_eq!(parsed["node_name"], "alsa_input.test_source");
        assert_eq!(parsed["node_description"], "Test Microphone");

        let expected_calls: Vec<Vec<&str>> = vec![
            vec!["set-volume", "-l", "1.50", "@DEFAULT_AUDIO_SINK@", "5%+"],
            vec!["get-volume", "@DEFAULT_AUDIO_SINK@"],
            vec!["inspect", "@DEFAULT_AUDIO_SINK@"],
            vec!["set-volume", "@DEFAULT_AUDIO_SINK@", "10%-"],
            vec!["get-volume", "@DEFAULT_AUDIO_SINK@"],
            vec!["inspect", "@DEFAULT_AUDIO_SINK@"],
            vec!["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
            vec!["get-volume", "@DEFAULT_AUDIO_SINK@"],
            vec!["inspect", "@DEFAULT_AUDIO_SINK@"],
            vec!["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"],
            vec!["get-volume", "@DEFAULT_AUDIO_SOURCE@"],
            vec!["inspect", "@DEFAULT_AUDIO_SOURCE@"],
        ];
        let actual_calls: Vec<Vec<&str>> = controller
            .runner()
            .calls
            .iter()
            .map(|c| c.iter().map(String::as_str).collect())
            .collect();
        assert_eq!(actual_calls, expected_calls);
    }
}
