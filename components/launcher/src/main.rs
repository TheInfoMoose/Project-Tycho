use std::env;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tycho_launcher::desktop::{
    current_desktop_names, desktop_search_dirs, load_desktop_entries_from_dirs, DesktopEntry,
};
use tycho_launcher::spotlight::{builtin_actions, search_spotlight};
use tycho_launcher::ui::{
    default_toggle_socket_path, format_launcher_dry_run_summary, run_app_menu_with_loader,
    run_dmenu, run_spotlight_with_loader, LauncherMode,
};
use tycho_launcher::{
    load_effective_launcher_config, load_slots_from_dirs, LauncherError, LoadedSlots,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliAction {
    AppMenu,
    Spotlight,
    Dmenu,
    ListApps,
    Search(String),
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    action: CliAction,
    prompt: Option<String>,
    config: Option<PathBuf>,
    slots_dir: Option<PathBuf>,
    toggle_socket: Option<PathBuf>,
    dry_run: bool,
}

fn print_usage() {
    println!(
        "\
Usage: tycho-launcher [OPTIONS]

Modes (default: App Menu):
  --spotlight              Open the centered GTK 4 Spotlight app/action/run launcher.
  --dmenu                  Read lines from stdin, filter interactively, and print selection.
  --list-apps              Print JSON array of discovered XDG .desktop entries.
  --search <QUERY>         Print JSON array of ranked Spotlight results for QUERY.
  -h, --help               Show this help text.

Options:
  --prompt <TEXT>          Prompt text displayed in --dmenu mode.
  --config <PATH>          TOML launcher configuration file path.
  --slots-dir <PATH>       Directory containing slots.toml and optional user.d/*.toml.
  --toggle-socket <PATH>   Single-instance toggle Unix domain socket path.
  --dry-run                Print deterministic launcher layout summary without opening GTK UI."
    );
}

fn parse_args<I>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = String>,
{
    let mut spotlight = false;
    let mut dmenu = false;
    let mut list_apps = false;
    let mut search: Option<String> = None;
    let mut prompt: Option<String> = None;
    let mut config: Option<PathBuf> = None;
    let mut slots_dir: Option<PathBuf> = None;
    let mut toggle_socket: Option<PathBuf> = None;
    let mut dry_run = false;

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(CliOptions {
                    action: CliAction::Help,
                    prompt,
                    config,
                    slots_dir,
                    toggle_socket,
                    dry_run,
                });
            }
            "--spotlight" => {
                spotlight = true;
            }
            "--dmenu" => {
                dmenu = true;
            }
            "--list-apps" => {
                list_apps = true;
            }
            "--search" => {
                let query = iter
                    .next()
                    .ok_or_else(|| "--search requires a query argument".to_owned())?;
                search = Some(query);
            }
            "--prompt" => {
                let text = iter
                    .next()
                    .ok_or_else(|| "--prompt requires a text argument".to_owned())?;
                prompt = Some(text);
            }
            "--config" => {
                let path = iter
                    .next()
                    .ok_or_else(|| "--config requires a path".to_owned())?;
                config = Some(PathBuf::from(path));
            }
            "--slots-dir" => {
                let path = iter
                    .next()
                    .ok_or_else(|| "--slots-dir requires a path".to_owned())?;
                slots_dir = Some(PathBuf::from(path));
            }
            "--toggle-socket" => {
                let path = iter
                    .next()
                    .ok_or_else(|| "--toggle-socket requires a path".to_owned())?;
                toggle_socket = Some(PathBuf::from(path));
            }
            "--dry-run" => {
                dry_run = true;
            }
            other => {
                return Err(format!("unknown argument `{other}`"));
            }
        }
    }

    if list_apps && search.is_some() {
        return Err("specify only one of --list-apps or --search".to_owned());
    }
    if dmenu && (spotlight || list_apps || search.is_some()) {
        return Err(
            "--dmenu cannot be combined with --spotlight, --list-apps, or --search".to_owned(),
        );
    }

    let action = if dmenu {
        CliAction::Dmenu
    } else if list_apps {
        CliAction::ListApps
    } else if let Some(query) = search {
        CliAction::Search(query)
    } else if spotlight {
        CliAction::Spotlight
    } else {
        CliAction::AppMenu
    };

    Ok(CliOptions {
        action,
        prompt,
        config,
        slots_dir,
        toggle_socket,
        dry_run,
    })
}

fn default_user_tycho_config_dir() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("tycho"));
    }
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".config").join("tycho"))
}

fn load_slots(slots_dir: Option<&Path>) -> LoadedSlots {
    if let Some(explicit) = slots_dir {
        load_slots_from_dirs(Some(explicit), None)
    } else {
        let user_dir = default_user_tycho_config_dir();
        load_slots_from_dirs(user_dir.as_deref(), Some(Path::new("/etc/tycho")))
    }
}

fn load_desktop_entries() -> Vec<DesktopEntry> {
    let active_desktops = current_desktop_names(env::var("XDG_CURRENT_DESKTOP").ok().as_deref());
    load_desktop_entries_from_dirs(&desktop_search_dirs(), &active_desktops)
}

fn read_dmenu_lines<R: BufRead>(mut reader: R) -> Result<Vec<String>, LauncherError> {
    let mut items = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        items.push(trimmed.to_owned());
    }
    Ok(items)
}

fn run(options: CliOptions) -> Result<ExitCode, LauncherError> {
    if options.action == CliAction::Help {
        print_usage();
        return Ok(ExitCode::SUCCESS);
    }

    let config = load_effective_launcher_config(options.config.as_deref())?;
    let slots = load_slots(options.slots_dir.as_deref());

    match options.action {
        CliAction::Help => unreachable!("handled above"),
        CliAction::ListApps => {
            let entries = load_desktop_entries();
            let json = serde_json::to_string_pretty(&entries)?;
            println!("{json}");
            Ok(ExitCode::SUCCESS)
        }
        CliAction::Search(query) => {
            let entries = load_desktop_entries();
            let actions = builtin_actions(&slots);
            let results = search_spotlight(
                &entries,
                &actions,
                &config.pinned_ids,
                &query,
                config.max_spotlight_results,
            );
            let json = serde_json::to_string_pretty(&results)?;
            println!("{json}");
            Ok(ExitCode::SUCCESS)
        }
        CliAction::Dmenu => {
            let items = read_dmenu_lines(io::stdin().lock())?;
            let socket = options
                .toggle_socket
                .unwrap_or_else(|| default_toggle_socket_path(LauncherMode::Dmenu));
            if options.dry_run {
                println!(
                    "{}",
                    format_launcher_dry_run_summary(
                        LauncherMode::Dmenu,
                        &config,
                        &slots,
                        &socket,
                        items.len(),
                    )
                );
                return Ok(ExitCode::SUCCESS);
            }
            match run_dmenu(config, items, options.prompt, socket, false)? {
                Some(selected) => {
                    println!("{selected}");
                    Ok(ExitCode::SUCCESS)
                }
                None => Ok(ExitCode::FAILURE),
            }
        }
        CliAction::AppMenu => {
            let socket = options
                .toggle_socket
                .unwrap_or_else(|| default_toggle_socket_path(LauncherMode::AppMenu));
            if options.dry_run {
                let entries = load_desktop_entries();
                println!(
                    "{}",
                    format_launcher_dry_run_summary(
                        LauncherMode::AppMenu,
                        &config,
                        &slots,
                        &socket,
                        entries.len(),
                    )
                );
                return Ok(ExitCode::SUCCESS);
            }
            run_app_menu_with_loader(config, slots, load_desktop_entries, socket, false)?;
            Ok(ExitCode::SUCCESS)
        }
        CliAction::Spotlight => {
            let socket = options
                .toggle_socket
                .unwrap_or_else(|| default_toggle_socket_path(LauncherMode::Spotlight));
            if options.dry_run {
                let entries = load_desktop_entries();
                println!(
                    "{}",
                    format_launcher_dry_run_summary(
                        LauncherMode::Spotlight,
                        &config,
                        &slots,
                        &socket,
                        entries.len(),
                    )
                );
                return Ok(ExitCode::SUCCESS);
            }
            run_spotlight_with_loader(config, slots, load_desktop_entries, socket, false)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    let options = match parse_args(env::args().skip(1)) {
        Ok(opts) => opts,
        Err(err) => {
            eprintln!("error: {err}");
            eprintln!("Try `tycho-launcher --help` for usage.");
            return ExitCode::from(2);
        }
    };

    match run(options) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn launcher_cli_parses_modes_and_rejects_unknown_flags() {
        let default_opts = parse_args(to_strings(&[])).expect("default app-menu mode");
        assert_eq!(default_opts.action, CliAction::AppMenu);
        assert!(!default_opts.dry_run);

        let spot_opts = parse_args(to_strings(&[
            "--spotlight",
            "--dry-run",
            "--config",
            "/tmp/launcher.toml",
            "--slots-dir",
            "/tmp/slots",
            "--toggle-socket",
            "/tmp/spot.sock",
        ]))
        .expect("spotlight mode");
        assert_eq!(spot_opts.action, CliAction::Spotlight);
        assert!(spot_opts.dry_run);
        assert_eq!(spot_opts.config, Some(PathBuf::from("/tmp/launcher.toml")));
        assert_eq!(spot_opts.slots_dir, Some(PathBuf::from("/tmp/slots")));
        assert_eq!(
            spot_opts.toggle_socket,
            Some(PathBuf::from("/tmp/spot.sock"))
        );

        let list_opts = parse_args(to_strings(&["--list-apps"])).expect("list-apps mode");
        assert_eq!(list_opts.action, CliAction::ListApps);

        let search_opts =
            parse_args(to_strings(&["--search", "> echo hi"])).expect("search mode with query");
        assert_eq!(
            search_opts.action,
            CliAction::Search("> echo hi".to_owned())
        );

        let help_opts = parse_args(to_strings(&["--help"])).expect("help flag");
        assert_eq!(help_opts.action, CliAction::Help);

        let short_help = parse_args(to_strings(&["-h"])).expect("short help flag");
        assert_eq!(short_help.action, CliAction::Help);

        assert!(parse_args(to_strings(&["--unknown-flag"])).is_err());
        assert!(parse_args(to_strings(&["--search"])).is_err());
        assert!(parse_args(to_strings(&["--config"])).is_err());
        assert!(parse_args(to_strings(&["--slots-dir"])).is_err());
        assert!(parse_args(to_strings(&["--toggle-socket"])).is_err());
        assert!(parse_args(to_strings(&["--list-apps", "--search", "rio"])).is_err());
    }

    #[test]
    fn cli_parses_dmenu_prompt_and_rejects_conflicting_modes() {
        let dmenu_opts = parse_args(to_strings(&["--dmenu"])).expect("dmenu mode");
        assert_eq!(dmenu_opts.action, CliAction::Dmenu);
        assert_eq!(dmenu_opts.prompt, None);
        assert!(!dmenu_opts.dry_run);

        let prompt_opts =
            parse_args(to_strings(&["--dmenu", "--prompt", "Clipboard:"])).expect("dmenu prompt");
        assert_eq!(prompt_opts.action, CliAction::Dmenu);
        assert_eq!(prompt_opts.prompt.as_deref(), Some("Clipboard:"));

        let dry_run_opts =
            parse_args(to_strings(&["--dmenu", "--dry-run"])).expect("dmenu dry-run");
        assert_eq!(dry_run_opts.action, CliAction::Dmenu);
        assert!(dry_run_opts.dry_run);

        assert!(parse_args(to_strings(&["--dmenu", "--spotlight"])).is_err());
        assert!(parse_args(to_strings(&["--dmenu", "--list-apps"])).is_err());
        assert!(parse_args(to_strings(&["--dmenu", "--search", "foo"])).is_err());
        assert!(parse_args(to_strings(&["--prompt"])).is_err());

        let parsed_lines =
            read_dmenu_lines(io::Cursor::new("alpha\r\nbeta  \ngamma")).expect("read dmenu lines");
        assert_eq!(parsed_lines, vec!["alpha", "beta  ", "gamma"]);
    }
}
