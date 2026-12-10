pub mod desktop;
pub mod spotlight;
pub mod ui;

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const LAUNCHER_CONTRACT_VERSION: u32 = 1;
pub const DEFAULT_DESKTOP_NAME: &str = "Tycho";
pub const SYSTEM_LAUNCHER_CONFIG_PATH: &str = "/etc/tycho/launcher.toml";

const TOGGLE_IO_TIMEOUT: Duration = Duration::from_secs(2);
const TOGGLE_READ_TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Debug, Error)]
pub enum LauncherError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("path '{0}' exists and is not a Unix domain socket")]
    NotASocket(PathBuf),
    #[error("launch command cannot be empty")]
    EmptyCommand,
    #[error("failed to spawn command '{program}': {source}")]
    CommandSpawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("validation error: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub pinned_ids: Vec<String>,
    pub max_spotlight_results: usize,
    pub menu_width_px: i32,
    pub menu_height_px: i32,
    pub spotlight_width_px: i32,
    pub spotlight_max_height_px: i32,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            pinned_ids: vec![
                "chromium.desktop".to_string(),
                "rio.desktop".to_string(),
                "tycho-control.desktop".to_string(),
            ],
            max_spotlight_results: 14,
            menu_width_px: 600,
            menu_height_px: 560,
            spotlight_width_px: 620,
            spotlight_max_height_px: 420,
        }
    }
}

impl LauncherConfig {
    /// Parses a TOML configuration string and validates numeric bounds.
    pub fn from_toml_str(input: &str) -> Result<Self, LauncherError> {
        let cfg: Self = toml::from_str(input)?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Reads and parses a TOML configuration file from disk.
    pub fn load_from_path(path: &Path) -> Result<Self, LauncherError> {
        let content = fs::read_to_string(path)?;
        Self::from_toml_str(&content)
    }

    /// Validates configuration dimensions and result limits.
    pub fn validate(&self) -> Result<(), LauncherError> {
        if self.max_spotlight_results == 0 {
            return Err(LauncherError::Validation(
                "max_spotlight_results must be >= 1".to_string(),
            ));
        }
        if self.menu_width_px <= 0 || self.menu_height_px <= 0 {
            return Err(LauncherError::Validation(
                "menu dimensions must be positive".to_string(),
            ));
        }
        if self.spotlight_width_px <= 0 || self.spotlight_max_height_px <= 0 {
            return Err(LauncherError::Validation(
                "spotlight dimensions must be positive".to_string(),
            ));
        }
        Ok(())
    }
}

fn default_user_launcher_config_path() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("tycho").join("launcher.toml"));
    }
    env::var_os("HOME").filter(|v| !v.is_empty()).map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("tycho")
            .join("launcher.toml")
    })
}

/// Loads effective `LauncherConfig` with precedence:
/// `explicit` > `user_path` (if file exists) > `system_path` (if file exists) > `LauncherConfig::default()`.
pub fn load_effective_launcher_config_with_paths(
    explicit: Option<&Path>,
    user_path: Option<&Path>,
    system_path: &Path,
) -> Result<LauncherConfig, LauncherError> {
    if let Some(path) = explicit {
        return LauncherConfig::load_from_path(path);
    }
    if let Some(path) = user_path {
        if path.is_file() {
            return LauncherConfig::load_from_path(path);
        }
    }
    if system_path.is_file() {
        return LauncherConfig::load_from_path(system_path);
    }
    Ok(LauncherConfig::default())
}

/// Loads effective `LauncherConfig` using standard user and system paths:
/// `explicit` > `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/launcher.toml` > `/etc/tycho/launcher.toml` > defaults.
pub fn load_effective_launcher_config(
    explicit: Option<&Path>,
) -> Result<LauncherConfig, LauncherError> {
    let user_path = default_user_launcher_config_path();
    load_effective_launcher_config_with_paths(
        explicit,
        user_path.as_deref(),
        Path::new(SYSTEM_LAUNCHER_CONFIG_PATH),
    )
}

/// Filters arbitrary stdin lines for `--dmenu` mode, preserving original indices.
///
/// - Empty or whitespace-only query returns all items with original indices in order.
/// - Non-empty query matches case-insensitively, ranking prefix matches ahead of interior
///   substring matches while preserving original index order within each rank.
pub fn filter_dmenu_items(items: &[String], query: &str) -> Vec<(usize, String)> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return items
            .iter()
            .enumerate()
            .map(|(idx, item)| (idx, item.clone()))
            .collect();
    }

    let mut prefixes = Vec::new();
    let mut substrings = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let lower = item.to_lowercase();
        if lower.starts_with(&q) {
            prefixes.push((idx, item.clone()));
        } else if lower.contains(&q) {
            substrings.push((idx, item.clone()));
        }
    }
    prefixes.extend(substrings);
    prefixes
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotCommand {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSlots {
    slots: BTreeMap<String, SlotCommand>,
}

impl Default for LoadedSlots {
    fn default() -> Self {
        let mut slots = BTreeMap::new();
        let defaults: [(&str, &str, &[&str]); 9] = [
            ("terminal", "rio", &[]),
            ("browser", "chromium", &[]),
            ("file_manager", "tycho-files", &[]),
            ("system_monitor", "btop", &[]),
            ("bluetooth", "bluetui", &[]),
            ("mixer", "wiremix", &[]),
            ("power_menu", "tycho-power-session", &["--menu"]),
            ("lock", "tycho-lock", &[]),
            ("control", "tycho-control", &[]),
        ];

        for (id, command, args) in defaults {
            slots.insert(
                id.to_string(),
                SlotCommand {
                    command: command.to_string(),
                    args: args.iter().map(|a| (*a).to_string()).collect(),
                    env: BTreeMap::new(),
                },
            );
        }

        Self { slots }
    }
}

impl LoadedSlots {
    /// Returns the resolved command specification for `slot_id`, if present.
    pub fn get(&self, slot_id: &str) -> Option<&SlotCommand> {
        self.slots.get(slot_id)
    }

    /// Returns the full resolved slot table.
    pub fn slots(&self) -> &BTreeMap<String, SlotCommand> {
        &self.slots
    }

    /// Inserts or overrides a slot entry.
    pub fn insert(&mut self, slot_id: impl Into<String>, spec: SlotCommand) {
        self.slots.insert(slot_id.into(), spec);
    }

    fn apply_overlay_file(&mut self, path: &Path) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
        if !meta.file_type().is_file() {
            return;
        }
        let Ok(raw) = fs::read_to_string(path) else {
            return;
        };
        let Ok(overlay) = toml::from_str::<SlotFileOverlay>(&raw) else {
            return;
        };

        for (id, entry) in overlay.slots {
            if entry.command.trim().is_empty() {
                continue;
            }
            self.slots.insert(
                id,
                SlotCommand {
                    command: entry.command,
                    args: entry.args,
                    env: entry.env,
                },
            );
        }
    }

    fn apply_dir_layers(&mut self, dir: &Path) {
        self.apply_overlay_file(&dir.join("slots.toml"));

        let user_d = dir.join("user.d");
        let Ok(meta) = fs::symlink_metadata(&user_d) else {
            return;
        };
        if !meta.file_type().is_dir() {
            return;
        }

        let Ok(read_dir) = fs::read_dir(&user_d) else {
            return;
        };

        let mut dropins: Vec<(OsString, PathBuf)> = Vec::new();
        for entry in read_dir.flatten() {
            let path = entry.path();
            if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false)
                && path.extension().and_then(|ext| ext.to_str()) == Some("toml")
            {
                dropins.push((entry.file_name(), path));
            }
        }
        dropins.sort_by(|a, b| a.0.cmp(&b.0));

        for (_, path) in dropins {
            self.apply_overlay_file(&path);
        }
    }
}

#[derive(Debug, Deserialize)]
struct SlotFileOverlay {
    #[serde(default)]
    slots: BTreeMap<String, SlotEntryOverlay>,
}

#[derive(Debug, Deserialize)]
struct SlotEntryOverlay {
    command: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

/// Loads effective Tycho slot commands with canonical defaults and layered overrides:
/// `<system_config_dir>/slots.toml` -> `<system_config_dir>/user.d/*.toml`
/// -> `<user_config_dir>/slots.toml` -> `<user_config_dir>/user.d/*.toml`.
pub fn load_slots_from_dirs(
    user_config_dir: Option<&Path>,
    system_config_dir: Option<&Path>,
) -> LoadedSlots {
    let mut loaded = LoadedSlots::default();
    if let Some(sys_dir) = system_config_dir {
        loaded.apply_dir_layers(sys_dir);
    }
    if let Some(user_dir) = user_config_dir {
        loaded.apply_dir_layers(user_dir);
    }
    loaded
}

/// RAII guard owning a hardened `0o600` single-instance toggle Unix domain socket.
pub struct ToggleGuard {
    socket_path: PathBuf,
    shutdown: Arc<AtomicBool>,
    listener_thread: Option<JoinHandle<()>>,
}

impl ToggleGuard {
    /// Returns the path of the owned toggle Unix domain socket.
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }
}

impl Drop for ToggleGuard {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if UnixStream::connect(&self.socket_path).is_ok() {
            if let Some(handle) = self.listener_thread.take() {
                let _ = handle.join();
            }
        }
        if let Ok(meta) = fs::symlink_metadata(&self.socket_path) {
            if meta.file_type().is_socket() {
                let _ = fs::remove_file(&self.socket_path);
            }
        }
    }
}

/// Acquires a single-instance toggle socket at `socket_path` or signals the running instance.
///
/// - Inspects `socket_path` via `fs::symlink_metadata` and refuses regular files, directories,
///   or symlinks with `Err(LauncherError::NotASocket(_))`.
/// - If an active listener holds `socket_path`, writes `"toggle\n"` and returns `Ok(None)`.
/// - If `socket_path` is a stale socket (`ConnectionRefused`), verifies it is still a socket,
///   unlinks it, rebinds with `0o600` permissions, and spawns a listener thread calling `on_toggle`.
pub fn acquire_or_toggle<F>(
    socket_path: &Path,
    on_toggle: F,
) -> Result<Option<ToggleGuard>, LauncherError>
where
    F: Fn() + Send + 'static,
{
    match fs::symlink_metadata(socket_path) {
        Ok(meta) => {
            if !meta.file_type().is_socket() {
                return Err(LauncherError::NotASocket(socket_path.to_path_buf()));
            }
            match UnixStream::connect(socket_path) {
                Ok(mut stream) => {
                    stream.set_write_timeout(Some(TOGGLE_IO_TIMEOUT))?;
                    stream.write_all(b"toggle\n")?;
                    stream.flush()?;
                    return Ok(None);
                }
                Err(err) if err.kind() == ErrorKind::ConnectionRefused => {
                    let refreshed = fs::symlink_metadata(socket_path)?;
                    if !refreshed.file_type().is_socket() {
                        return Err(LauncherError::NotASocket(socket_path.to_path_buf()));
                    }
                    fs::remove_file(socket_path)?;
                }
                Err(err) => return Err(LauncherError::Io(err)),
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(LauncherError::Io(err)),
    }

    let listener = UnixListener::bind(socket_path)?;
    if let Err(err) = fs::set_permissions(socket_path, fs::Permissions::from_mode(0o600)) {
        let _ = fs::remove_file(socket_path);
        return Err(LauncherError::Io(err));
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_flag = Arc::clone(&shutdown);
    let listener_thread = thread::spawn(move || {
        for incoming in listener.incoming() {
            if shutdown_flag.load(Ordering::SeqCst) {
                break;
            }
            match incoming {
                Ok(mut stream) => {
                    let _ = stream.set_read_timeout(Some(TOGGLE_READ_TIMEOUT));
                    let mut buf = [0u8; 64];
                    let _ = stream.read(&mut buf);
                    if shutdown_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    on_toggle();
                }
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });

    Ok(Some(ToggleGuard {
        socket_path: socket_path.to_path_buf(),
        shutdown,
        listener_thread: Some(listener_thread),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchPlan {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub working_dir: Option<PathBuf>,
}

fn is_xdg_field_code(ch: char) -> bool {
    matches!(
        ch,
        'f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'i' | 'c' | 'k' | 'v' | 'm'
    )
}

fn strip_field_codes(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    let mut chars = token.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '%' {
            match chars.peek().copied() {
                Some('%') => {
                    chars.next();
                    out.push('%');
                }
                Some(code) if is_xdg_field_code(code) => {
                    chars.next();
                }
                _ => out.push('%'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Parses an XDG Desktop Entry `Exec` string into argv tokens without invoking a shell,
/// stripping XDG field codes (`%f`, `%F`, `%u`, `%U`, `%d`, `%D`, `%n`, `%N`, `%i`, `%c`,
/// `%k`, `%v`, `%m`) and unescaping `%%` to `%`.
pub fn parse_exec_tokens(exec: &str) -> Vec<String> {
    let mut raw_tokens: Vec<(String, bool)> = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut was_quoted = false;
    let mut in_double_quote = false;
    let mut in_single_quote = false;
    let mut chars = exec.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_double_quote {
            match ch {
                '"' => in_double_quote = false,
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    } else {
                        current.push('\\');
                    }
                }
                _ => current.push(ch),
            }
        } else if in_single_quote {
            if ch == '\'' {
                in_single_quote = false;
            } else {
                current.push(ch);
            }
        } else {
            match ch {
                '"' => {
                    in_double_quote = true;
                    in_token = true;
                    was_quoted = true;
                }
                '\'' => {
                    in_single_quote = true;
                    in_token = true;
                    was_quoted = true;
                }
                '\\' => {
                    in_token = true;
                    if let Some(next) = chars.next() {
                        current.push(next);
                    } else {
                        current.push('\\');
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        raw_tokens.push((std::mem::take(&mut current), was_quoted));
                        in_token = false;
                        was_quoted = false;
                    }
                }
                _ => {
                    in_token = true;
                    current.push(ch);
                }
            }
        }
    }

    if in_token {
        raw_tokens.push((current, was_quoted));
    }

    let mut result = Vec::with_capacity(raw_tokens.len());
    for (token, quoted) in raw_tokens {
        let cleaned = strip_field_codes(&token);
        if cleaned.is_empty() && !quoted {
            continue;
        }
        if cleaned.is_empty() && token.contains('%') {
            continue;
        }
        result.push(cleaned);
    }

    result
}

/// Builds a `LaunchPlan` for a parsed `DesktopEntry`, wrapping `Terminal=true` entries
/// through the resolved `terminal` slot (`<terminal.command> [terminal.args...] -e <argv...>`).
pub fn build_desktop_launch_plan(
    entry: &desktop::DesktopEntry,
    slots: &LoadedSlots,
) -> Result<LaunchPlan, LauncherError> {
    let tokens = parse_exec_tokens(&entry.exec);
    let mut iter = tokens.into_iter();
    let Some(program) = iter.next().filter(|p| !p.trim().is_empty()) else {
        return Err(LauncherError::EmptyCommand);
    };
    let rest: Vec<String> = iter.collect();

    if entry.terminal {
        let terminal = slots.get("terminal").cloned().unwrap_or(SlotCommand {
            command: "rio".to_string(),
            args: Vec::new(),
            env: BTreeMap::new(),
        });
        if terminal.command.trim().is_empty() {
            return Err(LauncherError::EmptyCommand);
        }
        let mut args = terminal.args;
        args.push("-e".to_string());
        args.push(program);
        args.extend(rest);
        Ok(LaunchPlan {
            program: terminal.command,
            args,
            env: terminal.env,
            working_dir: entry.working_dir.clone(),
        })
    } else {
        Ok(LaunchPlan {
            program,
            args: rest,
            env: BTreeMap::new(),
            working_dir: entry.working_dir.clone(),
        })
    }
}

/// Abstraction for spawning detached launcher commands (testable without real process execution).
pub trait CommandLauncher {
    fn launch(&self, plan: &LaunchPlan) -> Result<(), LauncherError>;
    fn launch_shell(&self, cmd: &str) -> Result<(), LauncherError>;
}

/// Production `CommandLauncher` that spawns detached child processes with null stdio.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommandLauncher;

impl CommandLauncher for SystemCommandLauncher {
    fn launch(&self, plan: &LaunchPlan) -> Result<(), LauncherError> {
        if plan.program.trim().is_empty() {
            return Err(LauncherError::EmptyCommand);
        }
        let mut cmd = Command::new(&plan.program);
        cmd.args(&plan.args)
            .envs(&plan.env)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        if let Some(ref dir) = plan.working_dir {
            cmd.current_dir(dir);
        }
        cmd.spawn().map_err(|source| LauncherError::CommandSpawn {
            program: plan.program.clone(),
            source,
        })?;
        Ok(())
    }

    fn launch_shell(&self, cmd_str: &str) -> Result<(), LauncherError> {
        let trimmed = cmd_str.trim();
        if trimmed.is_empty() {
            return Err(LauncherError::EmptyCommand);
        }
        Command::new("/bin/sh")
            .args(["-c", trimmed])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|source| LauncherError::CommandSpawn {
                program: "/bin/sh".to_string(),
                source,
            })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::mpsc;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tycho-launcher-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn launcher_toggle_socket_and_layered_slots_resolution() {
        let dir = unique_temp_dir("socket-slots");

        // 1. Acquire socket, verify 0o600 permissions, and signal running instance.
        let sock_path = dir.join("launcher.sock");
        let (tx, rx) = mpsc::channel();
        let guard = acquire_or_toggle(&sock_path, move || {
            let _ = tx.send(());
        })
        .expect("acquire fresh socket")
        .expect("expected ToggleGuard for first instance");

        assert_eq!(guard.socket_path(), sock_path.as_path());
        let mode = fs::symlink_metadata(&sock_path)
            .expect("socket metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "toggle socket must have 0o600 permissions");

        let second = acquire_or_toggle(&sock_path, || {}).expect("signal running instance");
        assert!(second.is_none(), "second instance should toggle and exit");
        rx.recv_timeout(Duration::from_secs(2))
            .expect("running instance should receive toggle signal");

        drop(guard);
        assert!(
            !sock_path.exists(),
            "dropping ToggleGuard should remove owned socket"
        );

        // 2. Refuse regular files and symlinks with LauncherError::NotASocket.
        let regular_file = dir.join("not-a-socket.txt");
        fs::write(&regular_file, "keep me").expect("write regular file");
        let regular_err = acquire_or_toggle(&regular_file, || {})
            .err()
            .expect("regular file must be rejected");
        assert!(matches!(regular_err, LauncherError::NotASocket(_)));
        assert_eq!(
            fs::read_to_string(&regular_file).expect("regular file preserved"),
            "keep me"
        );

        let symlink_path = dir.join("socket-link");
        symlink(&regular_file, &symlink_path).expect("create symlink");
        let symlink_err = acquire_or_toggle(&symlink_path, || {})
            .err()
            .expect("symlink must be rejected");
        assert!(matches!(symlink_err, LauncherError::NotASocket(_)));
        assert!(
            fs::symlink_metadata(&symlink_path).is_ok(),
            "symlink must not be unlinked"
        );

        // 3. Layered slot resolution: system -> system/user.d -> user -> user/user.d
        let sys_dir = dir.join("etc-tycho");
        let sys_user_d = sys_dir.join("user.d");
        let user_dir = dir.join("user-tycho");
        let user_user_d = user_dir.join("user.d");
        fs::create_dir_all(&sys_user_d).expect("create sys user.d");
        fs::create_dir_all(&user_user_d).expect("create user user.d");

        fs::write(
            sys_dir.join("slots.toml"),
            r#"
version = 1

[slots.terminal]
command = "alacritty"
args = ["--class", "sys"]

[slots.browser]
command = "firefox"
args = ["--new-window"]
"#,
        )
        .expect("write system slots.toml");

        fs::write(
            sys_user_d.join("10-sys-override.toml"),
            r#"
[slots.browser]
command = "chromium"
args = ["--enable-features=UseOzonePlatform"]
"#,
        )
        .expect("write system user.d override");

        fs::write(
            user_dir.join("slots.toml"),
            r#"
version = 1

[slots.terminal]
command = "rio"
args = ["--title", "user-base"]
"#,
        )
        .expect("write user slots.toml");

        fs::write(
            user_user_d.join("10-first.toml"),
            r#"
[slots.terminal]
command = "rio"
args = ["--title", "from-10"]
[slots.terminal.env]
TYCHO_TERM = "10"
"#,
        )
        .expect("write user.d 10-first.toml");

        fs::write(
            user_user_d.join("20-second.toml"),
            r#"
[slots.terminal]
command = "rio"
args = ["--title", "from-20"]
[slots.terminal.env]
TYCHO_TERM = "20"
"#,
        )
        .expect("write user.d 20-second.toml");

        let slots = load_slots_from_dirs(Some(&user_dir), Some(&sys_dir));
        let term = slots.get("terminal").expect("terminal slot");
        assert_eq!(term.command, "rio");
        assert_eq!(term.args, vec!["--title", "from-20"]);
        assert_eq!(term.env.get("TYCHO_TERM").map(String::as_str), Some("20"));

        let browser = slots.get("browser").expect("browser slot");
        assert_eq!(browser.command, "chromium");
        assert_eq!(browser.args, vec!["--enable-features=UseOzonePlatform"]);

        // Canonical defaults untouched by overlays remain available.
        assert_eq!(
            slots.get("system_monitor").map(|s| s.command.as_str()),
            Some("btop")
        );
        assert_eq!(
            slots.get("power_menu").map(|s| s.args.as_slice()),
            Some(&["--menu".to_string()][..])
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn launcher_effective_config_precedence_default_file_and_dmenu_filter() {
        // 1. Default shipped config/launcher.toml parses and matches LauncherConfig::default()
        let shipped_toml = include_str!("../config/launcher.toml");
        let parsed_shipped =
            LauncherConfig::from_toml_str(shipped_toml).expect("parse shipped launcher.toml");
        assert_eq!(parsed_shipped, LauncherConfig::default());
        assert!(!shipped_toml.contains("/home/"));
        assert!(!shipped_toml.to_lowercase().contains("sway"));
        assert!(!shipped_toml.to_lowercase().contains("cosmic"));

        // 2. Effective config precedence: explicit > user > system > default
        let dir = unique_temp_dir("config-precedence");
        let sys_cfg = dir.join("system-launcher.toml");
        let user_cfg = dir.join("user-launcher.toml");
        let explicit_cfg = dir.join("explicit-launcher.toml");

        // None exist -> default
        let default_loaded =
            load_effective_launcher_config_with_paths(None, Some(&user_cfg), &sys_cfg)
                .expect("fallback to default");
        assert_eq!(default_loaded, LauncherConfig::default());

        // System exists -> system wins over default
        fs::write(&sys_cfg, "max_spotlight_results = 10\n").expect("write system config");
        let sys_loaded = load_effective_launcher_config_with_paths(None, Some(&user_cfg), &sys_cfg)
            .expect("load system config");
        assert_eq!(sys_loaded.max_spotlight_results, 10);

        // User exists -> user wins over system
        fs::write(&user_cfg, "max_spotlight_results = 20\n").expect("write user config");
        let user_loaded =
            load_effective_launcher_config_with_paths(None, Some(&user_cfg), &sys_cfg)
                .expect("load user config");
        assert_eq!(user_loaded.max_spotlight_results, 20);

        // Explicit provided -> explicit wins over user and system
        fs::write(&explicit_cfg, "max_spotlight_results = 30\n").expect("write explicit config");
        let explicit_loaded = load_effective_launcher_config_with_paths(
            Some(&explicit_cfg),
            Some(&user_cfg),
            &sys_cfg,
        )
        .expect("load explicit config");
        assert_eq!(explicit_loaded.max_spotlight_results, 30);

        // 3. filter_dmenu_items: empty, prefix-before-substring, case-insensitive, empty result
        let items: Vec<String> = vec![
            "Clipboard: Alpha".to_string(),
            "alpha item".to_string(),
            "Beta Alpha".to_string(),
            "ALPHA SECOND".to_string(),
            "Gamma".to_string(),
        ];

        assert_eq!(
            filter_dmenu_items(&items, "   "),
            vec![
                (0, "Clipboard: Alpha".to_string()),
                (1, "alpha item".to_string()),
                (2, "Beta Alpha".to_string()),
                (3, "ALPHA SECOND".to_string()),
                (4, "Gamma".to_string()),
            ]
        );

        assert_eq!(
            filter_dmenu_items(&items, "AlPhA"),
            vec![
                (1, "alpha item".to_string()),
                (3, "ALPHA SECOND".to_string()),
                (0, "Clipboard: Alpha".to_string()),
                (2, "Beta Alpha".to_string()),
            ]
        );

        assert!(filter_dmenu_items(&items, "nonexistent-match").is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
