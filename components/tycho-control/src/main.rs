use std::collections::BTreeMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tycho_control::gui::{run_gui, GUI_PAGE_IDS};
use tycho_control::tui::run_tui;
use tycho_control::{
    compile_configs, load_effective_slots, validate_slot_id, validate_slot_spec, ControlBackend,
    ControlConfig, ControlError, SlotCategory, SlotRegistry, SlotSpec, SystemControlBackend,
    CONTROL_CONTRACT_VERSION,
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliCommand {
    Help,
    Status {
        config_dir: Option<PathBuf>,
    },
    SlotsList {
        config_dir: Option<PathBuf>,
    },
    SlotsGet {
        id: String,
        config_dir: Option<PathBuf>,
    },
    SlotsSet {
        id: String,
        command: String,
        category: Option<SlotCategory>,
        args: Vec<String>,
        config_dir: Option<PathBuf>,
        dry_run: bool,
    },
    Compile {
        config: Option<PathBuf>,
        output_dir: Option<PathBuf>,
        dry_run: bool,
    },
    DisplaySetVrr {
        mode: String,
        output: Option<String>,
        dry_run: bool,
    },
    DisplaySetTearing {
        allow_tearing: bool,
        output: Option<String>,
        dry_run: bool,
    },
    PowerSetProfile {
        profile: String,
        dry_run: bool,
    },
    Tui {
        config_dir: Option<PathBuf>,
        dry_run: bool,
    },
    Gui {
        config_dir: Option<PathBuf>,
        dry_run: bool,
    },
}

#[derive(Debug, Serialize)]
struct ErrorPayload {
    version: u32,
    error: String,
}

#[derive(Debug, Serialize)]
struct DryRunSlotSetPayload {
    version: u32,
    dry_run: bool,
    path: PathBuf,
    slot: SlotSpec,
}

#[derive(Debug, Serialize)]
struct DryRunCompilePayload {
    version: u32,
    dry_run: bool,
    planned_files: Vec<PathBuf>,
}

#[derive(Debug, Serialize)]
struct DryRunUiPayload<'a> {
    version: u32,
    dry_run: bool,
    mode: &'a str,
    pages: [&'static str; 7],
    config_dir: PathBuf,
}

#[derive(Debug, Serialize)]
struct ActionResultPayload<'a> {
    version: u32,
    dry_run: bool,
    action: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<&'a str>,
    status: &'a str,
}

fn usage_text() -> &'static str {
    "\
Usage: tycho-control <COMMAND> [OPTIONS]

Commands:
  status [--config-dir <DIR>]
      Print aggregated versioned JSON ControlSnapshot (degrades gracefully if daemons are offline).
  slots list [--config-dir <DIR>]
      Print effective JSON SlotRegistry (defaults + slots.toml + user.d/*.toml).
  slots get <ID> [--config-dir <DIR>]
      Print a single SlotSpec as JSON (exit 1 if missing, 2 if invalid ID).
  slots set <ID> <CMD> [--category <shell|session|app|tui_suite>] [--arg <ARG>]...
            [--config-dir <DIR>] [--dry-run]
      Validate and atomically update slots.toml without touching user.d/.
  compile [--config <FILE>] [--output-dir <DIR>] [--dry-run]
      Compile ControlConfig into slots.toml, outputs.toml, and input.conf while preserving user.d/.
  display set-vrr <off|on|fullscreen-only> [--output <NAME>] [--dry-run]
      Set live compositor VRR mode via TYCHO_COMPOSITOR_SOCK.
  display set-tearing <on|off> [--output <NAME>] [--dry-run]
      Toggle live compositor tearing policy via TYCHO_COMPOSITOR_SOCK.
  power set-profile <performance|balanced|power-saver> [--dry-run]
      Switch system power profile via tycho-power-session.
  tui [--config-dir <DIR>] [--dry-run]
      Launch the ratatui Control Deck terminal settings UI.
  gui [--config-dir <DIR>] [--dry-run]
      Launch the zero-animation GTK 4 settings UI (sway-settings port).
  -h, --help
      Show this help text."
}

fn default_config_dir() -> PathBuf {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("tycho");
    }
    if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join(".config").join("tycho");
    }
    PathBuf::from("/etc/tycho")
}

fn parse_category(raw: &str) -> Result<SlotCategory, String> {
    match raw {
        "shell" => Ok(SlotCategory::Shell),
        "session" => Ok(SlotCategory::Session),
        "app" => Ok(SlotCategory::App),
        "tui_suite" => Ok(SlotCategory::TuiSuite),
        other => Err(format!(
            "invalid slot category '{other}' (expected shell, session, app, or tui_suite)"
        )),
    }
}

fn is_help_flag(arg: &str) -> bool {
    matches!(arg, "-h" | "--help")
}

fn parse_args<I>(raw_args: I) -> Result<CliCommand, String>
where
    I: IntoIterator<Item = String>,
{
    let args: Vec<String> = raw_args.into_iter().collect();
    if args.is_empty() {
        return Err("missing command (run with --help for usage)".to_string());
    }

    match args[0].as_str() {
        "-h" | "--help" => Ok(CliCommand::Help),
        "status" => {
            let mut config_dir = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--config-dir" => {
                        let val = args
                            .get(i + 1)
                            .ok_or_else(|| "--config-dir requires a <DIR> argument".to_string())?;
                        config_dir = Some(PathBuf::from(val));
                        i += 2;
                    }
                    other => return Err(format!("unexpected argument '{other}' for status")),
                }
            }
            Ok(CliCommand::Status { config_dir })
        }
        "slots" => {
            let sub = args
                .get(1)
                .ok_or_else(|| "slots requires a subcommand: list | get | set".to_string())?;
            if is_help_flag(sub) {
                return Ok(CliCommand::Help);
            }
            match sub.as_str() {
                "list" => {
                    let mut config_dir = None;
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "-h" | "--help" => return Ok(CliCommand::Help),
                            "--config-dir" => {
                                let val = args.get(i + 1).ok_or_else(|| {
                                    "--config-dir requires a <DIR> argument".to_string()
                                })?;
                                config_dir = Some(PathBuf::from(val));
                                i += 2;
                            }
                            other => {
                                return Err(format!("unexpected argument '{other}' for slots list"))
                            }
                        }
                    }
                    Ok(CliCommand::SlotsList { config_dir })
                }
                "get" => {
                    let id = args
                        .get(2)
                        .ok_or_else(|| "slots get requires <ID>".to_string())?
                        .clone();
                    if is_help_flag(&id) {
                        return Ok(CliCommand::Help);
                    }
                    validate_slot_id(&id).map_err(|e| e.to_string())?;
                    let mut config_dir = None;
                    let mut i = 3;
                    while i < args.len() {
                        match args[i].as_str() {
                            "-h" | "--help" => return Ok(CliCommand::Help),
                            "--config-dir" => {
                                let val = args.get(i + 1).ok_or_else(|| {
                                    "--config-dir requires a <DIR> argument".to_string()
                                })?;
                                config_dir = Some(PathBuf::from(val));
                                i += 2;
                            }
                            other => {
                                return Err(format!("unexpected argument '{other}' for slots get"))
                            }
                        }
                    }
                    Ok(CliCommand::SlotsGet { id, config_dir })
                }
                "set" => {
                    let id = args
                        .get(2)
                        .ok_or_else(|| "slots set requires <ID> <CMD>".to_string())?
                        .clone();
                    if is_help_flag(&id) {
                        return Ok(CliCommand::Help);
                    }
                    let command = args
                        .get(3)
                        .ok_or_else(|| "slots set requires <ID> <CMD>".to_string())?
                        .clone();
                    if is_help_flag(&command) {
                        return Ok(CliCommand::Help);
                    }
                    if command.starts_with('-') {
                        return Err(format!(
                            "invalid slot command '{command}': <CMD> must not start with '-'"
                        ));
                    }
                    validate_slot_id(&id).map_err(|e| e.to_string())?;
                    let mut category = None;
                    let mut slot_args = Vec::new();
                    let mut config_dir = None;
                    let mut dry_run = false;
                    let mut i = 4;
                    while i < args.len() {
                        match args[i].as_str() {
                            "-h" | "--help" => return Ok(CliCommand::Help),
                            "--category" => {
                                let val = args.get(i + 1).ok_or_else(|| {
                                    "--category requires a category value".to_string()
                                })?;
                                category = Some(parse_category(val)?);
                                i += 2;
                            }
                            "--arg" => {
                                let val = args.get(i + 1).ok_or_else(|| {
                                    "--arg requires an argument value".to_string()
                                })?;
                                slot_args.push(val.clone());
                                i += 2;
                            }
                            "--config-dir" => {
                                let val = args.get(i + 1).ok_or_else(|| {
                                    "--config-dir requires a <DIR> argument".to_string()
                                })?;
                                config_dir = Some(PathBuf::from(val));
                                i += 2;
                            }
                            "--dry-run" => {
                                dry_run = true;
                                i += 1;
                            }
                            other => {
                                return Err(format!("unexpected argument '{other}' for slots set"))
                            }
                        }
                    }
                    Ok(CliCommand::SlotsSet {
                        id,
                        command,
                        category,
                        args: slot_args,
                        config_dir,
                        dry_run,
                    })
                }
                other => Err(format!(
                    "unknown slots subcommand '{other}' (expected list, get, or set)"
                )),
            }
        }
        "compile" => {
            let mut config = None;
            let mut output_dir = None;
            let mut dry_run = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--config" => {
                        let val = args
                            .get(i + 1)
                            .ok_or_else(|| "--config requires a <FILE> argument".to_string())?;
                        config = Some(PathBuf::from(val));
                        i += 2;
                    }
                    "--output-dir" => {
                        let val = args
                            .get(i + 1)
                            .ok_or_else(|| "--output-dir requires a <DIR> argument".to_string())?;
                        output_dir = Some(PathBuf::from(val));
                        i += 2;
                    }
                    "--dry-run" => {
                        dry_run = true;
                        i += 1;
                    }
                    other => return Err(format!("unexpected argument '{other}' for compile")),
                }
            }
            Ok(CliCommand::Compile {
                config,
                output_dir,
                dry_run,
            })
        }
        "display" => {
            let sub = args.get(1).ok_or_else(|| {
                "display requires a subcommand: set-vrr | set-tearing".to_string()
            })?;
            if is_help_flag(sub) {
                return Ok(CliCommand::Help);
            }
            match sub.as_str() {
                "set-vrr" => {
                    let mode = args
                        .get(2)
                        .ok_or_else(|| {
                            "display set-vrr requires <off|on|fullscreen-only>".to_string()
                        })?
                        .clone();
                    if is_help_flag(&mode) {
                        return Ok(CliCommand::Help);
                    }
                    if !matches!(mode.as_str(), "off" | "on" | "fullscreen-only") {
                        return Err(format!(
                            "invalid VRR mode '{mode}' (expected off, on, or fullscreen-only)"
                        ));
                    }
                    let mut output = None;
                    let mut dry_run = false;
                    let mut i = 3;
                    while i < args.len() {
                        match args[i].as_str() {
                            "-h" | "--help" => return Ok(CliCommand::Help),
                            "--output" => {
                                let val = args.get(i + 1).ok_or_else(|| {
                                    "--output requires a <NAME> argument".to_string()
                                })?;
                                output = Some(val.clone());
                                i += 2;
                            }
                            "--dry-run" => {
                                dry_run = true;
                                i += 1;
                            }
                            other => {
                                return Err(format!(
                                    "unexpected argument '{other}' for display set-vrr"
                                ))
                            }
                        }
                    }
                    Ok(CliCommand::DisplaySetVrr {
                        mode,
                        output,
                        dry_run,
                    })
                }
                "set-tearing" => {
                    let raw_state = args
                        .get(2)
                        .ok_or_else(|| "display set-tearing requires <on|off>".to_string())?;
                    if is_help_flag(raw_state) {
                        return Ok(CliCommand::Help);
                    }
                    let allow_tearing = match raw_state.as_str() {
                        "on" => true,
                        "off" => false,
                        other => {
                            return Err(format!(
                                "invalid tearing state '{other}' (expected on or off)"
                            ))
                        }
                    };
                    let mut output = None;
                    let mut dry_run = false;
                    let mut i = 3;
                    while i < args.len() {
                        match args[i].as_str() {
                            "-h" | "--help" => return Ok(CliCommand::Help),
                            "--output" => {
                                let val = args.get(i + 1).ok_or_else(|| {
                                    "--output requires a <NAME> argument".to_string()
                                })?;
                                output = Some(val.clone());
                                i += 2;
                            }
                            "--dry-run" => {
                                dry_run = true;
                                i += 1;
                            }
                            other => {
                                return Err(format!(
                                    "unexpected argument '{other}' for display set-tearing"
                                ))
                            }
                        }
                    }
                    Ok(CliCommand::DisplaySetTearing {
                        allow_tearing,
                        output,
                        dry_run,
                    })
                }
                other => Err(format!(
                    "unknown display subcommand '{other}' (expected set-vrr or set-tearing)"
                )),
            }
        }
        "power" => {
            let sub = args
                .get(1)
                .ok_or_else(|| "power requires subcommand: set-profile".to_string())?;
            if is_help_flag(sub) {
                return Ok(CliCommand::Help);
            }
            if sub != "set-profile" {
                return Err(format!(
                    "unknown power subcommand '{sub}' (expected set-profile)"
                ));
            }
            let profile = args
                .get(2)
                .ok_or_else(|| {
                    "power set-profile requires <performance|balanced|power-saver>".to_string()
                })?
                .clone();
            if is_help_flag(&profile) {
                return Ok(CliCommand::Help);
            }
            if !matches!(profile.as_str(), "performance" | "balanced" | "power-saver") {
                return Err(format!(
                    "invalid power profile '{profile}' (expected performance, balanced, or power-saver)"
                ));
            }
            let mut dry_run = false;
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--dry-run" => {
                        dry_run = true;
                        i += 1;
                    }
                    other => {
                        return Err(format!(
                            "unexpected argument '{other}' for power set-profile"
                        ))
                    }
                }
            }
            Ok(CliCommand::PowerSetProfile { profile, dry_run })
        }
        "tui" | "gui" => {
            let is_tui = args[0] == "tui";
            let mut config_dir = None;
            let mut dry_run = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "-h" | "--help" => return Ok(CliCommand::Help),
                    "--config-dir" => {
                        let val = args
                            .get(i + 1)
                            .ok_or_else(|| "--config-dir requires a <DIR> argument".to_string())?;
                        config_dir = Some(PathBuf::from(val));
                        i += 2;
                    }
                    "--dry-run" => {
                        dry_run = true;
                        i += 1;
                    }
                    other => {
                        return Err(format!("unexpected argument '{other}' for {}", args[0]));
                    }
                }
            }
            if is_tui {
                Ok(CliCommand::Tui {
                    config_dir,
                    dry_run,
                })
            } else {
                Ok(CliCommand::Gui {
                    config_dir,
                    dry_run,
                })
            }
        }
        other => Err(format!(
            "unknown command '{other}' (run with --help for usage)"
        )),
    }
}

fn write_slots_atomic(config_dir: &Path, registry: &SlotRegistry) -> Result<PathBuf, ControlError> {
    let content = registry.to_toml_string()?;
    let target = config_dir.join("slots.toml");

    match fs::symlink_metadata(config_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err(ControlError::Validation(format!(
                    "config directory '{}' must be a real directory",
                    config_dir.display()
                )));
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(ControlError::Io(err)),
    }

    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(ControlError::Validation(format!(
                    "refusing to write through symlink '{}'",
                    target.display()
                )));
            }
            if !meta.file_type().is_file() {
                return Err(ControlError::Validation(format!(
                    "target '{}' exists and is not a regular file",
                    target.display()
                )));
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(ControlError::Io(err)),
    }

    fs::create_dir_all(config_dir)?;
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = config_dir.join(format!(".slots.toml.tmp.{pid}.{seq}"));

    let res = (|| -> Result<(), ControlError> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp_path, &target)?;
        Ok(())
    })();

    if res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    res?;
    Ok(target)
}

fn load_base_slots_for_update(config_dir: &Path) -> Result<SlotRegistry, ControlError> {
    let mut registry = SlotRegistry::default();
    let slots_path = config_dir.join("slots.toml");
    match fs::symlink_metadata(&slots_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(ControlError::Validation(format!(
                    "refusing to read symlink '{}'",
                    slots_path.display()
                )));
            }
            if meta.file_type().is_file() {
                let raw = fs::read_to_string(&slots_path)?;
                let overlay = SlotRegistry::load_from_str(&raw)?;
                registry.merge_overlay(&overlay)?;
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(ControlError::Io(err)),
    }
    Ok(registry)
}

fn emit_json<T: Serialize>(value: &T) -> Result<String, ControlError> {
    Ok(serde_json::to_string_pretty(value)?)
}

fn execute_command(cmd: CliCommand, backend: &dyn ControlBackend) -> Result<String, ControlError> {
    match cmd {
        CliCommand::Help => Ok(usage_text().to_string()),
        CliCommand::Status { config_dir } => {
            let dir = config_dir.unwrap_or_else(default_config_dir);
            let snapshot = backend.snapshot(&dir);
            emit_json(&snapshot)
        }
        CliCommand::SlotsList { config_dir } => {
            let dir = config_dir.unwrap_or_else(default_config_dir);
            let slots = load_effective_slots(&dir)?;
            emit_json(&slots)
        }
        CliCommand::SlotsGet { id, config_dir } => {
            validate_slot_id(&id)?;
            let dir = config_dir.unwrap_or_else(default_config_dir);
            let slots = load_effective_slots(&dir)?;
            let spec = slots
                .get(&id)
                .ok_or_else(|| ControlError::NotFound(format!("slot '{id}' not found")))?;
            emit_json(spec)
        }
        CliCommand::SlotsSet {
            id,
            command,
            category,
            args,
            config_dir,
            dry_run,
        } => {
            let dir = config_dir.unwrap_or_else(default_config_dir);
            let mut registry = load_base_slots_for_update(&dir)?;
            let existing = registry.get(&id).cloned();
            let resolved_category = category
                .or_else(|| existing.as_ref().map(|s| s.category))
                .unwrap_or(SlotCategory::App);
            let spec = SlotSpec {
                id,
                category: resolved_category,
                command,
                args,
                env: existing
                    .as_ref()
                    .map(|s| s.env.clone())
                    .unwrap_or_else(BTreeMap::new),
                description: existing
                    .as_ref()
                    .map(|s| s.description.clone())
                    .unwrap_or_default(),
            };
            validate_slot_spec(&spec)?;
            if dry_run {
                let payload = DryRunSlotSetPayload {
                    version: CONTROL_CONTRACT_VERSION,
                    dry_run: true,
                    path: dir.join("slots.toml"),
                    slot: spec,
                };
                return emit_json(&payload);
            }
            registry.set(spec.clone())?;
            write_slots_atomic(&dir, &registry)?;
            emit_json(&spec)
        }
        CliCommand::Compile {
            config,
            output_dir,
            dry_run,
        } => {
            let cfg = match config {
                Some(path) => {
                    let raw = fs::read_to_string(&path)?;
                    ControlConfig::load_from_str(&raw)?
                }
                None => ControlConfig::default(),
            };
            cfg.validate()?;
            let out_dir = output_dir.unwrap_or_else(default_config_dir);
            if dry_run {
                let payload = DryRunCompilePayload {
                    version: CONTROL_CONTRACT_VERSION,
                    dry_run: true,
                    planned_files: vec![
                        out_dir.join("slots.toml"),
                        out_dir.join("outputs.toml"),
                        out_dir.join("input.conf"),
                    ],
                };
                return emit_json(&payload);
            }
            let report = compile_configs(&cfg, &out_dir)?;
            emit_json(&report)
        }
        CliCommand::DisplaySetVrr {
            mode,
            output,
            dry_run,
        } => {
            if dry_run {
                return emit_json(&ActionResultPayload {
                    version: CONTROL_CONTRACT_VERSION,
                    dry_run: true,
                    action: "display.set-vrr",
                    output: output.as_deref(),
                    value: Some(&mode),
                    status: "planned",
                });
            }
            backend.set_output_vrr(output.as_deref(), &mode)?;
            emit_json(&ActionResultPayload {
                version: CONTROL_CONTRACT_VERSION,
                dry_run: false,
                action: "display.set-vrr",
                output: output.as_deref(),
                value: Some(&mode),
                status: "applied",
            })
        }
        CliCommand::DisplaySetTearing {
            allow_tearing,
            output,
            dry_run,
        } => {
            let state = if allow_tearing { "on" } else { "off" };
            if dry_run {
                return emit_json(&ActionResultPayload {
                    version: CONTROL_CONTRACT_VERSION,
                    dry_run: true,
                    action: "display.set-tearing",
                    output: output.as_deref(),
                    value: Some(state),
                    status: "planned",
                });
            }
            backend.set_output_tearing(output.as_deref(), allow_tearing)?;
            emit_json(&ActionResultPayload {
                version: CONTROL_CONTRACT_VERSION,
                dry_run: false,
                action: "display.set-tearing",
                output: output.as_deref(),
                value: Some(state),
                status: "applied",
            })
        }
        CliCommand::PowerSetProfile { profile, dry_run } => {
            if dry_run {
                return emit_json(&ActionResultPayload {
                    version: CONTROL_CONTRACT_VERSION,
                    dry_run: true,
                    action: "power.set-profile",
                    output: None,
                    value: Some(&profile),
                    status: "planned",
                });
            }
            let view = backend.set_power_profile(&profile)?;
            emit_json(&view)
        }
        CliCommand::Tui {
            config_dir,
            dry_run,
        } => {
            let dir = config_dir.unwrap_or_else(default_config_dir);
            if dry_run {
                return emit_json(&DryRunUiPayload {
                    version: CONTROL_CONTRACT_VERSION,
                    dry_run: true,
                    mode: "tui",
                    pages: GUI_PAGE_IDS,
                    config_dir: dir,
                });
            }
            run_tui(backend, &dir)?;
            Ok(String::new())
        }
        CliCommand::Gui {
            config_dir,
            dry_run,
        } => {
            let dir = config_dir.unwrap_or_else(default_config_dir);
            if dry_run {
                return emit_json(&DryRunUiPayload {
                    version: CONTROL_CONTRACT_VERSION,
                    dry_run: true,
                    mode: "gui",
                    pages: GUI_PAGE_IDS,
                    config_dir: dir,
                });
            }
            run_gui(Arc::new(SystemControlBackend::new()), dir)?;
            Ok(String::new())
        }
    }
}

fn emit_error(msg: &str, code: u8) -> ExitCode {
    let payload = ErrorPayload {
        version: CONTROL_CONTRACT_VERSION,
        error: msg.to_string(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&payload) {
        eprintln!("{json}");
    } else {
        eprintln!("{msg}");
    }
    ExitCode::from(code)
}

fn main() -> ExitCode {
    let cmd = match parse_args(env::args().skip(1)) {
        Ok(cmd) => cmd,
        Err(msg) => return emit_error(&msg, 2),
    };

    let backend = SystemControlBackend::new();
    match execute_command(cmd, &backend) {
        Ok(output) => {
            if !output.is_empty() {
                println!("{output}");
            }
            ExitCode::SUCCESS
        }
        Err(ControlError::Validation(msg)) => emit_error(&msg, 2),
        Err(err) => emit_error(&err.to_string(), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn cli_parses_subcommands_and_dry_run_preserves_disk() {
        assert_eq!(
            parse_args(to_strings(&["status"])).expect("parse status"),
            CliCommand::Status { config_dir: None }
        );
        assert_eq!(
            parse_args(to_strings(&["slots", "list"])).expect("parse slots list"),
            CliCommand::SlotsList { config_dir: None }
        );
        assert_eq!(
            parse_args(to_strings(&[
                "slots",
                "set",
                "terminal",
                "foot",
                "--arg",
                "-e",
                "--dry-run"
            ]))
            .expect("parse slots set"),
            CliCommand::SlotsSet {
                id: "terminal".to_string(),
                command: "foot".to_string(),
                category: None,
                args: vec!["-e".to_string()],
                config_dir: None,
                dry_run: true,
            }
        );
        assert_eq!(
            parse_args(to_strings(&[
                "compile",
                "--output-dir",
                "/tmp/tycho-dry-run-test",
                "--dry-run"
            ]))
            .expect("parse compile"),
            CliCommand::Compile {
                config: None,
                output_dir: Some(PathBuf::from("/tmp/tycho-dry-run-test")),
                dry_run: true,
            }
        );
        assert_eq!(
            parse_args(to_strings(&["display", "set-vrr", "fullscreen-only"]))
                .expect("parse display set-vrr"),
            CliCommand::DisplaySetVrr {
                mode: "fullscreen-only".to_string(),
                output: None,
                dry_run: false,
            }
        );
        assert_eq!(
            parse_args(to_strings(&["display", "set-tearing", "on"]))
                .expect("parse display set-tearing"),
            CliCommand::DisplaySetTearing {
                allow_tearing: true,
                output: None,
                dry_run: false,
            }
        );
        assert_eq!(
            parse_args(to_strings(&["power", "set-profile", "performance"]))
                .expect("parse power set-profile"),
            CliCommand::PowerSetProfile {
                profile: "performance".to_string(),
                dry_run: false,
            }
        );

        // Reject unknown flags and invalid modes
        assert!(parse_args(to_strings(&["status", "--unknown-flag"])).is_err());
        assert!(parse_args(to_strings(&["display", "set-vrr", "always"])).is_err());
        assert!(parse_args(to_strings(&["display", "set-tearing", "maybe"])).is_err());
        assert!(parse_args(to_strings(&["power", "set-profile", "turbo"])).is_err());
        assert!(parse_args(to_strings(&["slots", "get", "../bad"])).is_err());

        // Verify dry-run operations do not create or modify files on disk
        let pid = std::process::id();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tycho-control-cli-dryrun-{pid}-{seq}"));
        fs::create_dir_all(&dir).expect("create temp dir");

        let backend = SystemControlBackend::new();
        let slot_set_cmd = parse_args(to_strings(&[
            "slots",
            "set",
            "terminal",
            "foot",
            "--arg",
            "-e",
            "--config-dir",
            dir.to_str().expect("utf8 path"),
            "--dry-run",
        ]))
        .expect("parse dry-run slots set");
        let slot_out = execute_command(slot_set_cmd, &backend).expect("execute dry-run slots set");
        assert!(slot_out.contains("\"dry_run\": true"));
        assert!(!dir.join("slots.toml").exists());

        let compile_cmd = parse_args(to_strings(&[
            "compile",
            "--output-dir",
            dir.to_str().expect("utf8 path"),
            "--dry-run",
        ]))
        .expect("parse dry-run compile");
        let compile_out = execute_command(compile_cmd, &backend).expect("execute dry-run compile");
        assert!(compile_out.contains("\"dry_run\": true"));
        assert!(!dir.join("slots.toml").exists());
        assert!(!dir.join("outputs.toml").exists());
        assert!(!dir.join("input.conf").exists());

        let tui_cmd = parse_args(to_strings(&[
            "tui",
            "--config-dir",
            dir.to_str().expect("utf8 path"),
            "--dry-run",
        ]))
        .expect("parse dry-run tui");
        let tui_out = execute_command(tui_cmd, &backend).expect("execute dry-run tui");
        assert!(tui_out.contains("\"mode\": \"tui\""));
        assert!(tui_out.contains("\"display\""));

        let gui_cmd = parse_args(to_strings(&[
            "gui",
            "--config-dir",
            dir.to_str().expect("utf8 path"),
            "--dry-run",
        ]))
        .expect("parse dry-run gui");
        let gui_out = execute_command(gui_cmd, &backend).expect("execute dry-run gui");
        assert!(gui_out.contains("\"mode\": \"gui\""));
        assert!(gui_out.contains("\"slots\""));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cli_slots_set_rejects_flag_as_cmd_allows_help_in_arg_and_writes_atomically() {
        // Reject flag-like tokens in <CMD> position without touching disk.
        assert!(parse_args(to_strings(&["slots", "set", "browser", "--dry-run"])).is_err());
        assert!(parse_args(to_strings(&[
            "slots",
            "set",
            "browser",
            "--category",
            "app"
        ]))
        .is_err());

        // Help flags in command/subcommand positions still yield CliCommand::Help.
        assert_eq!(
            parse_args(to_strings(&["--help"])).expect("parse --help"),
            CliCommand::Help
        );
        assert_eq!(
            parse_args(to_strings(&["-h"])).expect("parse -h"),
            CliCommand::Help
        );
        assert_eq!(
            parse_args(to_strings(&["slots", "--help"])).expect("parse slots --help"),
            CliCommand::Help
        );
        assert_eq!(
            parse_args(to_strings(&["slots", "set", "--help"])).expect("parse slots set --help"),
            CliCommand::Help
        );
        assert_eq!(
            parse_args(to_strings(&["slots", "set", "browser", "--help"]))
                .expect("parse slots set browser --help"),
            CliCommand::Help
        );

        // Help flags passed as values to --arg are captured verbatim, not hijacked.
        assert_eq!(
            parse_args(to_strings(&[
                "slots", "set", "mytool", "mycmd", "--arg", "-h", "--arg", "--help"
            ]))
            .expect("parse slots set with -h/--help in --arg"),
            CliCommand::SlotsSet {
                id: "mytool".to_string(),
                command: "mycmd".to_string(),
                category: None,
                args: vec!["-h".to_string(), "--help".to_string()],
                config_dir: None,
                dry_run: false,
            }
        );

        // Execute non-dry-run SlotsSet against a temp --config-dir and verify atomic write.
        let pid = std::process::id();
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tycho-control-cli-slotset-{pid}-{seq}"));
        fs::create_dir_all(&dir).expect("create temp dir");

        let cmd = parse_args(to_strings(&[
            "slots",
            "set",
            "mytool",
            "mycmd",
            "--arg",
            "-h",
            "--arg",
            "--help",
            "--config-dir",
            dir.to_str().expect("utf8 path"),
        ]))
        .expect("parse real slots set");
        let backend = SystemControlBackend::new();
        execute_command(cmd, &backend).expect("execute real slots set");

        let slots_path = dir.join("slots.toml");
        assert!(slots_path.is_file(), "slots.toml must be written");
        let raw = fs::read_to_string(&slots_path).expect("read written slots.toml");
        let parsed = SlotRegistry::load_from_str(&raw).expect("parse written slots.toml");
        let spec = parsed.get("mytool").expect("mytool slot present");
        assert_eq!(spec.command, "mycmd");
        assert_eq!(spec.args, vec!["-h".to_string(), "--help".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }
}
