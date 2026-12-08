use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Serialize;
use tycho_sharing::{
    build_remote_desktop_launch_argv, load_sharing_config_file, render_samba_shares_conf,
    SharingConfig, SharingError, SharingManager, SystemCommandRunner, SHARING_CONTRACT_VERSION,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Status { config: Option<PathBuf> },
    ValidateConfig { path: PathBuf },
    RenderSmb { path: PathBuf },
    VncLaunchCmd { config: Option<PathBuf> },
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    action: CliAction,
    dry_run: bool,
}

#[derive(Debug, Serialize)]
struct ErrorPayload {
    version: u32,
    error: String,
}

#[derive(Debug, Serialize)]
struct ValidatePayload {
    version: u32,
    valid: bool,
    path: String,
    share_count: usize,
}

#[derive(Debug, Serialize)]
struct VncLaunchPayload {
    version: u32,
    slot_command: String,
    argv: Vec<String>,
}

#[derive(Debug, Serialize)]
struct PlannedCommand {
    program: String,
    args: Vec<String>,
}

#[derive(Debug, Serialize)]
struct DryRunPayload<'a> {
    version: u32,
    dry_run: bool,
    action: &'a str,
    commands: Vec<PlannedCommand>,
}

fn usage_text() -> &'static str {
    "Usage: tycho-sharing-ctl [--dry-run] <COMMAND>\n\
     \n\
     Commands:\n\
       status [--config <PATH>]         Report versioned JSON SharingSnapshot\n\
       validate-config <PATH>           Parse and validate sharing.toml\n\
       render-smb <PATH>                Render deterministic /etc/samba/tycho-shares.conf\n\
       vnc launch-cmd [--config <PATH>] Emit resolved remote-desktop launch argv as JSON\n\
       -h, --help                       Show this help message"
}

fn parse_optional_config(args: &[String]) -> Result<Option<PathBuf>, String> {
    match args {
        [] => Ok(None),
        [flag, path] if flag == "--config" => Ok(Some(PathBuf::from(path))),
        _ => Err(format!("unexpected arguments: {}", args.join(" "))),
    }
}

fn parse_args(raw_args: &[String]) -> Result<CliOptions, String> {
    let mut dry_run = false;
    let mut positional = Vec::new();
    for arg in raw_args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "-h" | "--help" => {
                return Ok(CliOptions {
                    action: CliAction::Help,
                    dry_run,
                });
            }
            _ => positional.push(arg.clone()),
        }
    }

    if positional.is_empty() {
        return Err("missing command (try --help)".to_string());
    }

    let action = match positional[0].as_str() {
        "status" => CliAction::Status {
            config: parse_optional_config(&positional[1..])?,
        },
        "validate-config" => {
            if positional.len() != 2 {
                return Err("validate-config requires exactly one <PATH> argument".to_string());
            }
            CliAction::ValidateConfig {
                path: PathBuf::from(&positional[1]),
            }
        }
        "render-smb" => {
            if positional.len() != 2 {
                return Err("render-smb requires exactly one <PATH> argument".to_string());
            }
            CliAction::RenderSmb {
                path: PathBuf::from(&positional[1]),
            }
        }
        "vnc" => {
            if positional.len() < 2 || positional[1] != "launch-cmd" {
                return Err("expected 'vnc launch-cmd [--config <PATH>]'".to_string());
            }
            CliAction::VncLaunchCmd {
                config: parse_optional_config(&positional[2..])?,
            }
        }
        other => return Err(format!("unknown command '{other}' (try --help)")),
    };

    Ok(CliOptions { action, dry_run })
}

fn load_or_default(config: Option<&PathBuf>) -> Result<SharingConfig, SharingError> {
    match config {
        Some(path) => load_sharing_config_file(path),
        None => {
            let cfg = SharingConfig::default();
            cfg.validate()?;
            Ok(cfg)
        }
    }
}

fn print_json<T: Serialize>(value: &T) -> Result<(), SharingError> {
    let line =
        serde_json::to_string(value).map_err(|err| SharingError::ParseError(err.to_string()))?;
    println!("{line}");
    Ok(())
}

fn run_cli(opts: CliOptions) -> Result<(), SharingError> {
    match opts.action {
        CliAction::Help => {
            println!("{}", usage_text());
            Ok(())
        }
        CliAction::Status { config } => {
            let cfg = load_or_default(config.as_ref())?;
            if opts.dry_run {
                let commands = vec![
                    PlannedCommand {
                        program: "resolvectl".to_string(),
                        args: vec!["mdns".to_string()],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec!["is-active".to_string(), "wsdd.service".to_string()],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec!["is-enabled".to_string(), "wsdd.service".to_string()],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec![
                            "--user".to_string(),
                            "is-active".to_string(),
                            "wayvnc.service".to_string(),
                        ],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec!["is-active".to_string(), "sshd.service".to_string()],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec!["is-enabled".to_string(), "sshd.service".to_string()],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec!["is-active".to_string(), cfg.ftp.service_unit.clone()],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec!["is-enabled".to_string(), cfg.ftp.service_unit.clone()],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec!["is-active".to_string(), "smbd.service".to_string()],
                    },
                    PlannedCommand {
                        program: "systemctl".to_string(),
                        args: vec!["is-enabled".to_string(), "smbd.service".to_string()],
                    },
                ];
                return print_json(&DryRunPayload {
                    version: SHARING_CONTRACT_VERSION,
                    dry_run: true,
                    action: "status",
                    commands,
                });
            }
            let runner = SystemCommandRunner;
            let manager = SharingManager::new(&runner);
            let snapshot = manager.snapshot(&cfg)?;
            print_json(&snapshot)
        }
        CliAction::ValidateConfig { path } => {
            let cfg = load_sharing_config_file(&path)?;
            print_json(&ValidatePayload {
                version: SHARING_CONTRACT_VERSION,
                valid: true,
                path: path.display().to_string(),
                share_count: cfg.smb.shares.len(),
            })
        }
        CliAction::RenderSmb { path } => {
            let cfg = load_sharing_config_file(&path)?;
            let rendered = render_samba_shares_conf(&cfg.smb)?;
            print!("{rendered}");
            Ok(())
        }
        CliAction::VncLaunchCmd { config } => {
            let cfg = load_or_default(config.as_ref())?;
            let argv = build_remote_desktop_launch_argv(&cfg.remote_desktop)?;
            print_json(&VncLaunchPayload {
                version: SHARING_CONTRACT_VERSION,
                slot_command: cfg.remote_desktop.slot_command,
                argv,
            })
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(opts) => opts,
        Err(msg) => {
            let payload = ErrorPayload {
                version: SHARING_CONTRACT_VERSION,
                error: msg,
            };
            if let Ok(line) = serde_json::to_string(&payload) {
                eprintln!("{line}");
            }
            return ExitCode::FAILURE;
        }
    };

    match run_cli(opts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let payload = ErrorPayload {
                version: SHARING_CONTRACT_VERSION,
                error: err.to_string(),
            };
            if let Ok(line) = serde_json::to_string(&payload) {
                eprintln!("{line}");
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parse_cli_subcommands_and_flags() {
        let status = parse_args(&vec_s(&["status", "--dry-run"])).expect("status dry-run");
        assert!(status.dry_run);
        assert_eq!(status.action, CliAction::Status { config: None });

        let validate =
            parse_args(&vec_s(&["validate-config", "/tmp/sharing.toml"])).expect("validate-config");
        assert_eq!(
            validate.action,
            CliAction::ValidateConfig {
                path: PathBuf::from("/tmp/sharing.toml")
            }
        );

        let render = parse_args(&vec_s(&["render-smb", "/tmp/sharing.toml"])).expect("render-smb");
        assert_eq!(
            render.action,
            CliAction::RenderSmb {
                path: PathBuf::from("/tmp/sharing.toml")
            }
        );

        let vnc = parse_args(&vec_s(&[
            "vnc",
            "launch-cmd",
            "--config",
            "/tmp/sharing.toml",
        ]))
        .expect("vnc launch-cmd");
        assert_eq!(
            vnc.action,
            CliAction::VncLaunchCmd {
                config: Some(PathBuf::from("/tmp/sharing.toml"))
            }
        );

        let help = parse_args(&vec_s(&["--help"])).expect("help");
        assert_eq!(help.action, CliAction::Help);
    }
}
