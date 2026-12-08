use std::env;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};

use serde::Serialize;
use tycho_sharing::{
    build_firewall_plan, build_remote_desktop_launch_argv, canonicalize_sharing_unit,
    load_sharing_config_file, render_samba_shares_conf, SharingConfig, SharingError,
    SharingManager, SystemCommandRunner, MAX_SHARING_CONFIG_BYTES, SHARING_CONTRACT_VERSION,
};

const POLKIT_HELPER_PATH: &str = "/usr/libexec/tycho-sharing-helper";

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Status { config: Option<PathBuf> },
    ValidateConfig { path: PathBuf },
    RenderSmb { path: PathBuf },
    ApplySmb { config: PathBuf },
    SetMdns { enabled: bool },
    Service { unit: String, enable: bool },
    VncLaunchCmd { config: Option<PathBuf> },
    FirewallPlan { config: PathBuf },
    FirewallApply { config: PathBuf, confirm: bool },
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
struct ActionStatusPayload<'a> {
    version: u32,
    action: &'a str,
    status: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rule_count: Option<usize>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct PlannedCommand {
    program: String,
    args: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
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
       status [--config <PATH>]                       Report versioned JSON SharingSnapshot\n\
       validate-config <PATH>                         Parse and validate sharing.toml\n\
       render-smb <PATH>                              Render deterministic /etc/samba/tycho-shares.conf\n\
       apply-smb --config <PATH>                      Install Samba shares via Polkit helper\n\
       set-mdns <on|off>                              Toggle systemd-resolved mDNS via Polkit helper\n\
       service <UNIT> <enable|disable>                Enable or disable a whitelisted sharing unit via Polkit\n\
       vnc launch-cmd [--config <PATH>]               Emit resolved remote-desktop launch argv as JSON\n\
       firewall plan --config <PATH>                  Print JSON ufw FirewallPlan (read-only)\n\
       firewall apply --config <PATH> [--confirm]     Apply ufw FirewallPlan via Polkit (requires --confirm)\n\
       -h, --help                                     Show this help message"
}

fn parse_optional_config(args: &[String]) -> Result<Option<PathBuf>, String> {
    match args {
        [] => Ok(None),
        [flag, path] if flag == "--config" => Ok(Some(PathBuf::from(path))),
        _ => Err(format!("unexpected arguments: {}", args.join(" "))),
    }
}

fn parse_required_config(args: &[String], usage: &str) -> Result<PathBuf, String> {
    match args {
        [flag, path] if flag == "--config" => Ok(PathBuf::from(path)),
        _ => Err(format!("expected '{usage}'")),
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
        "apply-smb" => CliAction::ApplySmb {
            config: parse_required_config(&positional[1..], "apply-smb --config <PATH>")?,
        },
        "set-mdns" => {
            if positional.len() != 2 {
                return Err("expected 'set-mdns <on|off>'".to_string());
            }
            let enabled = match positional[1].as_str() {
                "on" => true,
                "off" => false,
                other => {
                    return Err(format!(
                        "invalid set-mdns state '{other}' (expected 'on' or 'off')"
                    ))
                }
            };
            CliAction::SetMdns { enabled }
        }
        "service" => {
            if positional.len() != 3 {
                return Err("expected 'service <UNIT> <enable|disable>'".to_string());
            }
            let enable = match positional[2].as_str() {
                "enable" => true,
                "disable" => false,
                other => {
                    return Err(format!(
                        "invalid service action '{other}' (expected 'enable' or 'disable')"
                    ))
                }
            };
            CliAction::Service {
                unit: positional[1].clone(),
                enable,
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
        "firewall" => {
            if positional.len() < 2 {
                return Err(
                    "expected 'firewall plan --config <PATH>' or 'firewall apply --config <PATH> [--confirm]'"
                        .to_string(),
                );
            }
            match positional[1].as_str() {
                "plan" => CliAction::FirewallPlan {
                    config: parse_required_config(
                        &positional[2..],
                        "firewall plan --config <PATH>",
                    )?,
                },
                "apply" => {
                    let mut config: Option<PathBuf> = None;
                    let mut confirm = false;
                    let mut idx = 2;
                    while idx < positional.len() {
                        match positional[idx].as_str() {
                            "--config" => {
                                if idx + 1 >= positional.len() {
                                    return Err(
                                        "firewall apply --config requires a <PATH> argument"
                                            .to_string(),
                                    );
                                }
                                config = Some(PathBuf::from(&positional[idx + 1]));
                                idx += 2;
                            }
                            "--confirm" => {
                                confirm = true;
                                idx += 1;
                            }
                            other => {
                                return Err(format!(
                                    "unexpected argument for firewall apply: '{other}'"
                                ));
                            }
                        }
                    }
                    let config = config.ok_or_else(|| {
                        "expected 'firewall apply --config <PATH> [--confirm]'".to_string()
                    })?;
                    CliAction::FirewallApply { config, confirm }
                }
                other => {
                    return Err(format!(
                        "unknown firewall subcommand '{other}' (expected 'plan' or 'apply')"
                    ))
                }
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

fn serialize_validated_config(cfg: &SharingConfig) -> Result<String, SharingError> {
    let serialized =
        toml::to_string(cfg).map_err(|err| SharingError::ParseError(err.to_string()))?;
    if serialized.len() > MAX_SHARING_CONFIG_BYTES {
        return Err(SharingError::Validation(format!(
            "serialized sharing config exceeds {MAX_SHARING_CONFIG_BYTES} bytes"
        )));
    }
    Ok(serialized)
}

fn run_polkit_helper(args: &[&str], stdin_payload: Option<&str>) -> Result<(), SharingError> {
    let mut cmd = Command::new("pkexec");
    cmd.arg(POLKIT_HELPER_PATH)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_payload.is_some() {
        cmd.stdin(Stdio::piped());
    }

    let mut child = cmd.spawn().map_err(|source| SharingError::CommandSpawn {
        program: "pkexec".to_string(),
        source,
    })?;

    if let Some(payload) = stdin_payload {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(payload.as_bytes())?;
        }
    }

    let output = child.wait_with_output()?;
    if !output.status.success() {
        let mut command = format!("pkexec {POLKIT_HELPER_PATH}");
        for arg in args {
            command.push(' ');
            command.push_str(arg);
        }
        return Err(SharingError::CommandFailed {
            command,
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }

    Ok(())
}

fn print_json<T: Serialize>(value: &T) -> Result<(), SharingError> {
    let line =
        serde_json::to_string(value).map_err(|err| SharingError::ParseError(err.to_string()))?;
    println!("{line}");
    Ok(())
}

fn build_dry_run_payload(
    action: &CliAction,
) -> Result<Option<DryRunPayload<'static>>, SharingError> {
    match action {
        CliAction::Status { config } => {
            let cfg = load_or_default(config.as_ref())?;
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
                    args: vec!["is-active".to_string(), "ssh.service".to_string()],
                },
                PlannedCommand {
                    program: "systemctl".to_string(),
                    args: vec!["is-enabled".to_string(), "ssh.service".to_string()],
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
            Ok(Some(DryRunPayload {
                version: SHARING_CONTRACT_VERSION,
                dry_run: true,
                action: "status",
                commands,
            }))
        }
        CliAction::ApplySmb { config } => {
            let cfg = load_sharing_config_file(config)?;
            let _ = render_samba_shares_conf(&cfg.smb)?;
            let _ = serialize_validated_config(&cfg)?;
            Ok(Some(DryRunPayload {
                version: SHARING_CONTRACT_VERSION,
                dry_run: true,
                action: "apply-smb",
                commands: vec![PlannedCommand {
                    program: "pkexec".to_string(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_string(),
                        "install-smb-conf".to_string(),
                    ],
                }],
            }))
        }
        CliAction::SetMdns { enabled } => {
            let state = if *enabled { "on" } else { "off" };
            Ok(Some(DryRunPayload {
                version: SHARING_CONTRACT_VERSION,
                dry_run: true,
                action: "set-mdns",
                commands: vec![PlannedCommand {
                    program: "pkexec".to_string(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_string(),
                        "set-mdns".to_string(),
                        state.to_string(),
                    ],
                }],
            }))
        }
        CliAction::Service { unit, enable } => {
            let canonical = canonicalize_sharing_unit(unit)?;
            let verb = if *enable { "enable" } else { "disable" };
            Ok(Some(DryRunPayload {
                version: SHARING_CONTRACT_VERSION,
                dry_run: true,
                action: "service",
                commands: vec![PlannedCommand {
                    program: "pkexec".to_string(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_string(),
                        "service".to_string(),
                        canonical.to_string(),
                        verb.to_string(),
                    ],
                }],
            }))
        }
        CliAction::FirewallApply { config, confirm } => {
            let cfg = load_sharing_config_file(config)?;
            let _ = build_firewall_plan(&cfg)?;
            if !confirm {
                return Err(SharingError::ConfirmationRequired(
                    "firewall apply requires explicit --confirm after reviewing `tycho-sharing-ctl firewall plan`"
                        .to_string(),
                ));
            }
            let _ = serialize_validated_config(&cfg)?;
            Ok(Some(DryRunPayload {
                version: SHARING_CONTRACT_VERSION,
                dry_run: true,
                action: "firewall-apply",
                commands: vec![PlannedCommand {
                    program: "pkexec".to_string(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_string(),
                        "apply-firewall".to_string(),
                        "--confirm-firewall".to_string(),
                    ],
                }],
            }))
        }
        CliAction::Help
        | CliAction::ValidateConfig { .. }
        | CliAction::RenderSmb { .. }
        | CliAction::VncLaunchCmd { .. }
        | CliAction::FirewallPlan { .. } => Ok(None),
    }
}

fn run_cli(opts: CliOptions) -> Result<(), SharingError> {
    if opts.dry_run {
        if let Some(payload) = build_dry_run_payload(&opts.action)? {
            return print_json(&payload);
        }
    }

    match opts.action {
        CliAction::Help => {
            println!("{}", usage_text());
            Ok(())
        }
        CliAction::Status { config } => {
            let cfg = load_or_default(config.as_ref())?;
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
        CliAction::ApplySmb { config } => {
            let cfg = load_sharing_config_file(&config)?;
            let _ = render_samba_shares_conf(&cfg.smb)?;
            let payload = serialize_validated_config(&cfg)?;
            run_polkit_helper(&["install-smb-conf"], Some(&payload))?;
            print_json(&ActionStatusPayload {
                version: SHARING_CONTRACT_VERSION,
                action: "apply-smb",
                status: "applied",
                unit: None,
                rule_count: None,
            })
        }
        CliAction::SetMdns { enabled } => {
            let state = if enabled { "on" } else { "off" };
            run_polkit_helper(&["set-mdns", state], None)?;
            print_json(&ActionStatusPayload {
                version: SHARING_CONTRACT_VERSION,
                action: "set-mdns",
                status: state,
                unit: Some("systemd-resolved.service"),
                rule_count: None,
            })
        }
        CliAction::Service { unit, enable } => {
            let canonical = canonicalize_sharing_unit(&unit)?;
            let verb = if enable { "enable" } else { "disable" };
            run_polkit_helper(&["service", canonical, verb], None)?;
            print_json(&ActionStatusPayload {
                version: SHARING_CONTRACT_VERSION,
                action: "service",
                status: verb,
                unit: Some(canonical),
                rule_count: None,
            })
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
        CliAction::FirewallPlan { config } => {
            let cfg = load_sharing_config_file(&config)?;
            let plan = build_firewall_plan(&cfg)?;
            print_json(&plan)
        }
        CliAction::FirewallApply { config, confirm } => {
            let cfg = load_sharing_config_file(&config)?;
            let plan = build_firewall_plan(&cfg)?;
            if !confirm {
                return Err(SharingError::ConfirmationRequired(
                    "firewall apply requires explicit --confirm after reviewing `tycho-sharing-ctl firewall plan`"
                        .to_string(),
                ));
            }
            let payload = serialize_validated_config(&cfg)?;
            run_polkit_helper(&["apply-firewall", "--confirm-firewall"], Some(&payload))?;
            print_json(&ActionStatusPayload {
                version: SHARING_CONTRACT_VERSION,
                action: "firewall-apply",
                status: "applied",
                unit: None,
                rule_count: Some(plan.rules.len()),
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
            let exit_code = match err {
                SharingError::ConfirmationRequired(_) => ExitCode::from(2),
                _ => ExitCode::FAILURE,
            };
            let payload = ErrorPayload {
                version: SHARING_CONTRACT_VERSION,
                error: err.to_string(),
            };
            if let Ok(line) = serde_json::to_string(&payload) {
                eprintln!("{line}");
            }
            exit_code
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

        let apply_smb = parse_args(&vec_s(&[
            "apply-smb",
            "--config",
            "/tmp/sharing.toml",
            "--dry-run",
        ]))
        .expect("apply-smb");
        assert!(apply_smb.dry_run);
        assert_eq!(
            apply_smb.action,
            CliAction::ApplySmb {
                config: PathBuf::from("/tmp/sharing.toml")
            }
        );

        let service =
            parse_args(&vec_s(&["service", "smbd.service", "enable"])).expect("service enable");
        assert_eq!(
            service.action,
            CliAction::Service {
                unit: "smbd.service".to_string(),
                enable: true,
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

        let fw_plan = parse_args(&vec_s(&[
            "firewall",
            "plan",
            "--config",
            "/tmp/sharing.toml",
        ]))
        .expect("firewall plan");
        assert_eq!(
            fw_plan.action,
            CliAction::FirewallPlan {
                config: PathBuf::from("/tmp/sharing.toml")
            }
        );

        let fw_apply_unconfirmed = parse_args(&vec_s(&[
            "firewall",
            "apply",
            "--config",
            "/tmp/sharing.toml",
        ]))
        .expect("firewall apply unconfirmed");
        assert_eq!(
            fw_apply_unconfirmed.action,
            CliAction::FirewallApply {
                config: PathBuf::from("/tmp/sharing.toml"),
                confirm: false,
            }
        );

        let fw_apply_confirmed = parse_args(&vec_s(&[
            "firewall",
            "apply",
            "--config",
            "/tmp/sharing.toml",
            "--confirm",
            "--dry-run",
        ]))
        .expect("firewall apply confirmed");
        assert!(fw_apply_confirmed.dry_run);
        assert_eq!(
            fw_apply_confirmed.action,
            CliAction::FirewallApply {
                config: PathBuf::from("/tmp/sharing.toml"),
                confirm: true,
            }
        );

        let help = parse_args(&vec_s(&["--help"])).expect("help");
        assert_eq!(help.action, CliAction::Help);
    }

    #[test]
    fn cli_parses_set_mdns_and_canonicalizes_sshd_service_dry_run() {
        let mdns_on = parse_args(&vec_s(&["set-mdns", "on", "--dry-run"])).expect("set-mdns on");
        assert!(mdns_on.dry_run);
        assert_eq!(mdns_on.action, CliAction::SetMdns { enabled: true });

        let mdns_off = parse_args(&vec_s(&["set-mdns", "off"])).expect("set-mdns off");
        assert!(!mdns_off.dry_run);
        assert_eq!(mdns_off.action, CliAction::SetMdns { enabled: false });

        assert!(parse_args(&vec_s(&["set-mdns", "maybe"])).is_err());
        assert!(parse_args(&vec_s(&["set-mdns"])).is_err());
        assert!(parse_args(&vec_s(&["set-mdns", "on", "extra"])).is_err());

        let mdns_dry = build_dry_run_payload(&mdns_on.action)
            .expect("set-mdns dry-run should succeed")
            .expect("set-mdns should return dry-run payload");
        assert_eq!(
            mdns_dry,
            DryRunPayload {
                version: SHARING_CONTRACT_VERSION,
                dry_run: true,
                action: "set-mdns",
                commands: vec![PlannedCommand {
                    program: "pkexec".to_string(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_string(),
                        "set-mdns".to_string(),
                        "on".to_string(),
                    ],
                }],
            }
        );

        let sshd_service = parse_args(&vec_s(&["service", "sshd.service", "enable", "--dry-run"]))
            .expect("service sshd.service enable");
        assert!(sshd_service.dry_run);
        let service_dry = build_dry_run_payload(&sshd_service.action)
            .expect("service sshd.service dry-run should succeed")
            .expect("service should return dry-run payload");
        assert_eq!(
            service_dry,
            DryRunPayload {
                version: SHARING_CONTRACT_VERSION,
                dry_run: true,
                action: "service",
                commands: vec![PlannedCommand {
                    program: "pkexec".to_string(),
                    args: vec![
                        POLKIT_HELPER_PATH.to_string(),
                        "service".to_string(),
                        "ssh.service".to_string(),
                        "enable".to_string(),
                    ],
                }],
            }
        );

        let status_dry = build_dry_run_payload(&CliAction::Status { config: None })
            .expect("status dry-run should succeed")
            .expect("status should return dry-run payload");
        assert!(status_dry
            .commands
            .iter()
            .any(|cmd| cmd.program == "systemctl" && cmd.args == vec!["is-active", "ssh.service"]));
        assert!(
            status_dry
                .commands
                .iter()
                .any(|cmd| cmd.program == "systemctl"
                    && cmd.args == vec!["is-enabled", "ssh.service"])
        );
    }
}
