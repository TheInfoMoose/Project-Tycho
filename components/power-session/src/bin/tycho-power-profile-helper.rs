use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;

use tycho_power_session::PowerProfile;

const PLATFORM_PROFILE_PATH: &str = "/sys/firmware/acpi/platform_profile";
const PLATFORM_PROFILE_CHOICES_PATH: &str = "/sys/firmware/acpi/platform_profile_choices";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HelperCommand {
    Help,
    Set(PowerProfile),
}

fn print_usage() {
    println!(
        "\
Usage: tycho-power-profile-helper <performance|balanced|power-saver>
       tycho-power-profile-helper -h | --help

Privileged helper writing a validated ACPI platform_profile token to
{PLATFORM_PROFILE_PATH}."
    );
}

fn parse_helper_args<I>(args: I) -> Result<HelperCommand, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let Some(first) = iter.next() else {
        return Err(
            "missing profile argument (expected performance, balanced, or power-saver)".to_owned(),
        );
    };

    if iter.next().is_some() {
        return Err("expected strictly one argument (profile name or --help)".to_owned());
    }

    if matches!(first.as_str(), "-h" | "--help") {
        return Ok(HelperCommand::Help);
    }

    PowerProfile::from_str(&first).map(HelperCommand::Set)
}

fn apply_platform_profile_at(
    profile: PowerProfile,
    profile_path: &Path,
    choices_path: &Path,
) -> Result<(), String> {
    if let Ok(raw_choices) = fs::read_to_string(choices_path) {
        let mut supported = Vec::new();
        for token in raw_choices.split_whitespace() {
            if let Ok(parsed) = PowerProfile::from_str(token) {
                if !supported.contains(&parsed) {
                    supported.push(parsed);
                }
            }
        }
        if !supported.is_empty() && !supported.contains(&profile) {
            return Err(format!(
                "power profile `{}` is not supported by `{}`",
                profile.as_id(),
                choices_path.display()
            ));
        }
    }

    let payload = format!("{}\n", profile.as_sysfs_name());
    fs::write(profile_path, payload).map_err(|err| {
        format!(
            "failed to write `{}` to `{}`: {err}",
            profile.as_sysfs_name(),
            profile_path.display()
        )
    })
}

fn main() -> ExitCode {
    match parse_helper_args(env::args().skip(1)) {
        Ok(HelperCommand::Help) => {
            print_usage();
            ExitCode::SUCCESS
        }
        Ok(HelperCommand::Set(profile)) => {
            match apply_platform_profile_at(
                profile,
                Path::new(PLATFORM_PROFILE_PATH),
                Path::new(PLATFORM_PROFILE_CHOICES_PATH),
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("tycho-power-profile-helper: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(err) => {
            eprintln!("tycho-power-profile-helper: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "tycho-power-profile-helper-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn power_profile_helper_validates_profile_and_writes_sysfs_token() {
        let dir = unique_temp_dir("apply");
        let profile_path = dir.join("platform_profile");
        let choices_path = dir.join("platform_profile_choices");
        fs::write(&choices_path, "low-power balanced\n").expect("write choices");

        apply_platform_profile_at(PowerProfile::PowerSaver, &profile_path, &choices_path)
            .expect("PowerSaver is supported and writes low-power");
        assert_eq!(
            fs::read_to_string(&profile_path).expect("read written profile"),
            "low-power\n"
        );

        let unsupported =
            apply_platform_profile_at(PowerProfile::Performance, &profile_path, &choices_path)
                .expect_err("unsupported Performance profile must fail");
        assert!(unsupported.contains("not supported"));

        assert_eq!(
            parse_helper_args(["power-saver".to_owned()]),
            Ok(HelperCommand::Set(PowerProfile::PowerSaver))
        );
        assert_eq!(
            parse_helper_args(["--help".to_owned()]),
            Ok(HelperCommand::Help)
        );
        assert!(parse_helper_args(Vec::<String>::new()).is_err());
        assert!(parse_helper_args(["balanced".to_owned(), "extra".to_owned()]).is_err());
        assert!(parse_helper_args(["/etc/passwd".to_owned()]).is_err());
        assert!(parse_helper_args(["turbo".to_owned()]).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
