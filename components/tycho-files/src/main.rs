use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Serialize;

use tycho_files::fs_core::{index_directory, resolve_start_dir, FilterQuery};
use tycho_files::ops::{discover_mounts, inspect_archive, prioritize_mounts_for_ui};
use tycho_files::preview::detect_kitty_graphics_support;
use tycho_files::tui::run_tui;
use tycho_files::{FilesConfig, FilesError};

const PROC_MOUNTS_PATH: &str = "/proc/mounts";

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    path: PathBuf,
    config: Option<PathBuf>,
    mount_root: Option<PathBuf>,
    chooser_file: Option<PathBuf>,
    list_json: bool,
    inspect: Option<PathBuf>,
    dry_run: bool,
    show_help: bool,
}

impl Default for CliArgs {
    fn default() -> Self {
        Self {
            path: PathBuf::from("."),
            config: None,
            mount_root: None,
            chooser_file: None,
            list_json: false,
            inspect: None,
            dry_run: false,
            show_help: false,
        }
    }
}

fn usage_text() -> &'static str {
    "Usage: tycho-files [OPTIONS] [PATH]\n\
     \n\
     Options:\n\
       --config <PATH>        Path to TOML configuration file\n\
       --mount-root <PATH>    Override removable media mount root (default: /run/media)\n\
       --chooser-file <PATH>  Write newline-separated selected paths on exit\n\
       --list-json            Index starting directory and print DirListing JSON\n\
       --inspect <ARCHIVE>    Print ArchiveSummary JSON for a .tar/.tar.gz/.tgz/.zip archive\n\
       --dry-run              Print effective config, Kitty Graphics support, mounts, and DirListing summary\n\
       -h, --help             Show this help message and exit\n"
}

fn parse_cli_args<I, S>(args: I) -> Result<CliArgs, FilesError>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let raw_args: Vec<String> = args.into_iter().map(Into::into).collect();
    if raw_args.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(CliArgs {
            show_help: true,
            ..CliArgs::default()
        });
    }

    let mut parsed = CliArgs::default();
    let mut positional_set = false;
    let mut iter = raw_args.into_iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--config" => {
                let val = iter.next().ok_or_else(|| {
                    FilesError::Validation("--config requires a <PATH> value".to_string())
                })?;
                if val.is_empty() || val.starts_with('-') {
                    return Err(FilesError::Validation(
                        "--config requires a valid <PATH> value".to_string(),
                    ));
                }
                parsed.config = Some(PathBuf::from(val));
            }
            "--mount-root" => {
                let val = iter.next().ok_or_else(|| {
                    FilesError::Validation("--mount-root requires a <PATH> value".to_string())
                })?;
                if val.is_empty() || val.starts_with('-') {
                    return Err(FilesError::Validation(
                        "--mount-root requires a valid <PATH> value".to_string(),
                    ));
                }
                parsed.mount_root = Some(PathBuf::from(val));
            }
            "--chooser-file" => {
                let val = iter.next().ok_or_else(|| {
                    FilesError::Validation("--chooser-file requires a <PATH> value".to_string())
                })?;
                if val.is_empty() || val.starts_with('-') {
                    return Err(FilesError::Validation(
                        "--chooser-file requires a valid <PATH> value".to_string(),
                    ));
                }
                parsed.chooser_file = Some(PathBuf::from(val));
            }
            "--list-json" => {
                parsed.list_json = true;
            }
            "--inspect" => {
                let val = iter.next().ok_or_else(|| {
                    FilesError::Validation("--inspect requires an <ARCHIVE> value".to_string())
                })?;
                if val.is_empty() || val.starts_with('-') {
                    return Err(FilesError::Validation(
                        "--inspect requires a valid <ARCHIVE> value".to_string(),
                    ));
                }
                parsed.inspect = Some(PathBuf::from(val));
            }
            "--dry-run" => {
                parsed.dry_run = true;
            }
            other if other.starts_with('-') => {
                return Err(FilesError::Validation(format!("unknown flag: {other}")));
            }
            positional => {
                if positional_set {
                    return Err(FilesError::Validation(format!(
                        "unexpected extra positional argument: {positional}"
                    )));
                }
                parsed.path = PathBuf::from(positional);
                positional_set = true;
            }
        }
    }

    let action_count = usize::from(parsed.list_json)
        + usize::from(parsed.inspect.is_some())
        + usize::from(parsed.dry_run);
    if action_count > 1 {
        return Err(FilesError::Validation(
            "--list-json, --inspect, and --dry-run are mutually exclusive".to_string(),
        ));
    }

    Ok(parsed)
}

#[derive(Debug, Serialize)]
struct DryRunSummary {
    config: FilesConfig,
    kitty_graphics_detected: bool,
    mounts_discovered: usize,
    listing_dir: PathBuf,
    total_count: usize,
    filtered_count: usize,
}

fn run_cli(args: CliArgs) -> Result<(), FilesError> {
    if args.show_help {
        print!("{}", usage_text());
        return Ok(());
    }

    let mut config = match args.config {
        Some(ref path) => FilesConfig::load_from_path(path)?,
        None => FilesConfig::default(),
    };
    if let Some(mount_root) = args.mount_root {
        config.mount_root = mount_root;
    }
    config.validate()?;

    if let Some(ref archive_path) = args.inspect {
        let summary = inspect_archive(archive_path, config.preview_max_lines)?;
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }

    let start_dir = resolve_start_dir(&args.path)?;

    if args.list_json || args.dry_run {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let query = FilterQuery {
            text: String::new(),
            show_hidden: config.show_hidden,
            sort_by: config.sort_by,
            sort_descending: config.sort_descending,
            dirs_first: config.dirs_first,
        };
        let listing = rt.block_on(index_directory(&start_dir, &query))?;

        if args.list_json {
            println!("{}", serde_json::to_string_pretty(&listing)?);
            return Ok(());
        }

        let kitty_detected =
            config.kitty_graphics && detect_kitty_graphics_support(|k| std::env::var(k).ok());
        let mounts_discovered = discover_mounts(Path::new(PROC_MOUNTS_PATH), &config.mount_root)
            .map(|m| prioritize_mounts_for_ui(m).len())
            .unwrap_or(0);
        let summary = DryRunSummary {
            config,
            kitty_graphics_detected: kitty_detected,
            mounts_discovered,
            listing_dir: listing.dir,
            total_count: listing.total_count,
            filtered_count: listing.filtered_count,
        };
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }

    let chooser_mode = args.chooser_file.is_some();
    let chosen = run_tui(start_dir, config, chooser_mode, Path::new(PROC_MOUNTS_PATH))?;

    if let Some(ref chooser_path) = args.chooser_file {
        let body = chosen
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let content = if body.is_empty() {
            String::new()
        } else {
            format!("{body}\n")
        };
        std::fs::write(chooser_path, content)?;
    }

    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_cli_args(std::env::args().skip(1)) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("tycho-files: {err}");
            return ExitCode::from(2);
        }
    };

    match run_cli(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("tycho-files: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tycho_files_cli_parses_flags_and_rejects_conflicts() {
        // Defaults
        let defaults = parse_cli_args(Vec::<&str>::new()).expect("defaults");
        assert_eq!(defaults, CliArgs::default());
        assert_eq!(defaults.path, PathBuf::from("."));

        // Positional path + options
        let full = parse_cli_args([
            "--config",
            "/etc/tycho/files.toml",
            "--mount-root",
            "/run/media/testuser",
            "--chooser-file",
            "/tmp/chosen.txt",
            "/home/testuser/docs",
        ])
        .expect("full flags");
        assert_eq!(full.config, Some(PathBuf::from("/etc/tycho/files.toml")));
        assert_eq!(full.mount_root, Some(PathBuf::from("/run/media/testuser")));
        assert_eq!(full.chooser_file, Some(PathBuf::from("/tmp/chosen.txt")));
        assert_eq!(full.path, PathBuf::from("/home/testuser/docs"));
        assert!(!full.list_json && !full.dry_run && full.inspect.is_none());

        // Action modes individually
        let list_json = parse_cli_args(["--list-json", "/tmp"]).expect("list-json");
        assert!(list_json.list_json);
        assert_eq!(list_json.path, PathBuf::from("/tmp"));

        let inspect = parse_cli_args(["--inspect", "bundle.tar.gz"]).expect("inspect");
        assert_eq!(inspect.inspect, Some(PathBuf::from("bundle.tar.gz")));

        let dry_run = parse_cli_args(["--dry-run", "."]).expect("dry-run");
        assert!(dry_run.dry_run);

        // -h / --help short-circuits even alongside conflicting flags
        let help_short =
            parse_cli_args(["--list-json", "--dry-run", "-h"]).expect("help short-circuit");
        assert!(help_short.show_help);

        let help_long = parse_cli_args(["--inspect", "a.tar", "--list-json", "--help"])
            .expect("help long short-circuit");
        assert!(help_long.show_help);

        // Mutually exclusive action modes rejected
        assert!(matches!(
            parse_cli_args(["--list-json", "--inspect", "a.tar"]),
            Err(FilesError::Validation(_))
        ));
        assert!(matches!(
            parse_cli_args(["--list-json", "--dry-run"]),
            Err(FilesError::Validation(_))
        ));
        assert!(matches!(
            parse_cli_args(["--inspect", "a.tar", "--dry-run"]),
            Err(FilesError::Validation(_))
        ));

        // Missing flag values rejected
        assert!(matches!(
            parse_cli_args(["--config"]),
            Err(FilesError::Validation(_))
        ));
        assert!(matches!(
            parse_cli_args(["--mount-root"]),
            Err(FilesError::Validation(_))
        ));
        assert!(matches!(
            parse_cli_args(["--chooser-file"]),
            Err(FilesError::Validation(_))
        ));
        assert!(matches!(
            parse_cli_args(["--inspect"]),
            Err(FilesError::Validation(_))
        ));

        // Extra positional rejected
        assert!(matches!(
            parse_cli_args(["/tmp/one", "/tmp/two"]),
            Err(FilesError::Validation(_))
        ));

        // Unknown flag rejected
        assert!(matches!(
            parse_cli_args(["--bogus-flag"]),
            Err(FilesError::Validation(_))
        ));
    }
}
