use std::env;
use std::process::ExitCode;

use serde::Serialize;
use tycho_audio_ctl::{
    AudioController, AudioTarget, SystemWpctlRunner, AUDIO_CONTRACT_VERSION, MAX_VOLUME_LIMIT_PCT,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    Status,
    Up(u16),
    Down(u16),
    Set(u16),
    ToggleMute,
    Mute,
    Unmute,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    action: CliAction,
    target: AudioTarget,
    max_pct: u16,
}

#[derive(Debug, Serialize)]
struct ErrorPayload {
    version: u32,
    error: String,
}

fn print_usage() {
    println!(
        "\
Usage: tycho-audio-ctl [OPTIONS] <COMMAND>

Commands:
  status         Print current volume, mute, and node metadata as JSON.
  up <PCT>       Raise volume by <PCT> percent (capped by --max).
  down <PCT>     Lower volume by <PCT> percent.
  set <PCT>      Set absolute volume percentage (clamped to 0..=--max).
  toggle-mute    Toggle mute state.
  mute           Mute target endpoint.
  unmute         Unmute target endpoint.

Options:
  --source       Operate on @DEFAULT_AUDIO_SOURCE@ instead of @DEFAULT_AUDIO_SINK@.
  --max <PCT>    Volume ceiling percentage (clamped to 1..={MAX_VOLUME_LIMIT_PCT}, default {MAX_VOLUME_LIMIT_PCT}).
  -h, --help     Show this help text."
    );
}

fn parse_pct(label: &str, value: Option<String>) -> Result<u16, String> {
    let raw = value.ok_or_else(|| format!("{label} requires a percentage argument"))?;
    raw.parse::<u16>()
        .map_err(|_| format!("invalid {label} percentage `{raw}`"))
}

fn parse_args<I>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = String>,
{
    let mut target = AudioTarget::Sink;
    let mut max_pct = MAX_VOLUME_LIMIT_PCT;
    let mut positionals: Vec<String> = Vec::new();

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(CliOptions {
                    action: CliAction::Help,
                    target,
                    max_pct,
                });
            }
            "--source" => target = AudioTarget::Source,
            "--max" => {
                max_pct = parse_pct("--max", iter.next())?;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}`"));
            }
            _ => positionals.push(arg),
        }
    }

    let mut pos = positionals.into_iter();
    let Some(cmd) = pos.next() else {
        return Err("missing command (run with --help for usage)".to_owned());
    };

    let action = match cmd.as_str() {
        "status" => CliAction::Status,
        "up" => CliAction::Up(parse_pct("up", pos.next())?),
        "down" => CliAction::Down(parse_pct("down", pos.next())?),
        "set" => CliAction::Set(parse_pct("set", pos.next())?),
        "toggle-mute" => CliAction::ToggleMute,
        "mute" => CliAction::Mute,
        "unmute" => CliAction::Unmute,
        other => return Err(format!("unknown command `{other}`")),
    };

    if let Some(extra) = pos.next() {
        return Err(format!("unexpected extra argument `{extra}`"));
    }

    Ok(CliOptions {
        action,
        target,
        max_pct,
    })
}

fn emit_error(message: &str) -> ExitCode {
    let payload = ErrorPayload {
        version: AUDIO_CONTRACT_VERSION,
        error: message.to_owned(),
    };
    match serde_json::to_string(&payload) {
        Ok(json) => eprintln!("{json}"),
        Err(_) => eprintln!("{message}"),
    }
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let opts = match parse_args(env::args().skip(1)) {
        Ok(opts) => opts,
        Err(msg) => return emit_error(&msg),
    };

    if opts.action == CliAction::Help {
        print_usage();
        return ExitCode::SUCCESS;
    }

    let mut controller = AudioController::new(SystemWpctlRunner);
    let result = match opts.action {
        CliAction::Status => controller.status(opts.target),
        CliAction::Up(pct) => {
            let delta = i16::try_from(pct.min(MAX_VOLUME_LIMIT_PCT)).unwrap_or(i16::MAX);
            controller.adjust_volume(opts.target, delta, opts.max_pct)
        }
        CliAction::Down(pct) => {
            let delta = i16::try_from(pct.min(MAX_VOLUME_LIMIT_PCT)).unwrap_or(i16::MAX);
            controller.adjust_volume(opts.target, -delta, opts.max_pct)
        }
        CliAction::Set(pct) => controller.set_volume(opts.target, pct, opts.max_pct),
        CliAction::ToggleMute => controller.toggle_mute(opts.target),
        CliAction::Mute => controller.set_mute(opts.target, true),
        CliAction::Unmute => controller.set_mute(opts.target, false),
        CliAction::Help => unreachable!(),
    };

    match result {
        Ok(status) => match serde_json::to_string(&status) {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(err) => emit_error(&format!("failed to serialize audio status: {err}")),
        },
        Err(err) => emit_error(&err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parse_cli_flags_and_commands() {
        let opts = parse_args(to_strings(&["up", "5", "--max", "120", "--source"])).unwrap();
        assert_eq!(
            opts,
            CliOptions {
                action: CliAction::Up(5),
                target: AudioTarget::Source,
                max_pct: 120,
            }
        );

        let help = parse_args(to_strings(&["--help"])).unwrap();
        assert_eq!(help.action, CliAction::Help);

        assert!(parse_args(to_strings(&[])).is_err());
        assert!(parse_args(to_strings(&["up"])).is_err());
        assert!(parse_args(to_strings(&["unknown"])).is_err());
    }
}
