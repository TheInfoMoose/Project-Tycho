use std::collections::BTreeMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::desktop::DesktopEntry;
use crate::{parse_exec_tokens, LauncherError, LoadedSlots, SlotCommand};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpotlightKind {
    App,
    Action,
    Run,
}

impl SpotlightKind {
    pub fn badge(&self) -> &'static str {
        match self {
            SpotlightKind::App => "App",
            SpotlightKind::Action => "Action",
            SpotlightKind::Run => "Run",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotlightAction {
    pub name: String,
    pub comment: String,
    pub icon: String,
    pub keywords: Vec<String>,
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frecency_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpotlightItem {
    App(DesktopEntry),
    Action(SpotlightAction),
    ShellCmd(String),
    RunHint(String),
}

impl SpotlightItem {
    pub fn title(&self) -> &str {
        match self {
            SpotlightItem::App(entry) => &entry.name,
            SpotlightItem::Action(action) => &action.name,
            SpotlightItem::ShellCmd(cmd) => cmd,
            SpotlightItem::RunHint(_) => "Type a command to run...",
        }
    }

    pub fn subtitle(&self) -> &str {
        match self {
            SpotlightItem::App(entry) => &entry.comment,
            SpotlightItem::Action(action) => &action.comment,
            SpotlightItem::ShellCmd(_) => "Run shell command",
            SpotlightItem::RunHint(hint) => {
                if hint.is_empty() {
                    "Run a shell command with > <command>"
                } else {
                    hint.as_str()
                }
            }
        }
    }

    pub fn icon(&self) -> &str {
        match self {
            SpotlightItem::App(entry) => {
                if entry.icon.is_empty() {
                    "application-x-executable"
                } else {
                    &entry.icon
                }
            }
            SpotlightItem::Action(action) => &action.icon,
            SpotlightItem::ShellCmd(_) | SpotlightItem::RunHint(_) => "utilities-terminal-symbolic",
        }
    }

    pub fn kind(&self) -> SpotlightKind {
        match self {
            SpotlightItem::App(_) => SpotlightKind::App,
            SpotlightItem::Action(_) => SpotlightKind::Action,
            SpotlightItem::ShellCmd(_) | SpotlightItem::RunHint(_) => SpotlightKind::Run,
        }
    }

    pub fn frecency_key(&self) -> Option<&str> {
        match self {
            SpotlightItem::App(entry) => Some(entry.id.as_str()),
            SpotlightItem::Action(action) => Some(
                action
                    .frecency_key
                    .as_deref()
                    .unwrap_or(action.name.as_str()),
            ),
            SpotlightItem::ShellCmd(_) | SpotlightItem::RunHint(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrecencyEntry {
    pub count: u32,
    pub last_used_epoch_secs: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrecencyStore {
    #[serde(default)]
    entries: BTreeMap<String, FrecencyEntry>,
}

impl FrecencyStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads frecency state from `path`, gracefully returning an empty store if missing or corrupt.
    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::new();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    /// Atomically persists frecency state to `path` via a same-directory temp file (`0o600`) and rename.
    pub fn save_atomic(&self, path: &Path) -> Result<(), LauncherError> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("launcher-frecency.json");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_path = parent.join(format!(".{file_name}.tmp.{}.{nanos}", std::process::id()));

        let payload = serde_json::to_vec_pretty(self)?;
        let write_result = (|| -> Result<(), LauncherError> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp_path)?;
            fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))?;
            file.write_all(&payload)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp_path, path)?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        write_result
    }

    /// Records a launch for `key` at `now_epoch_secs`.
    pub fn record_launch(&mut self, key: &str, now_epoch_secs: u64) {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return;
        }
        let entry = self
            .entries
            .entry(trimmed.to_owned())
            .or_insert(FrecencyEntry {
                count: 0,
                last_used_epoch_secs: now_epoch_secs,
            });
        entry.count = entry.count.saturating_add(1);
        entry.last_used_epoch_secs = entry.last_used_epoch_secs.max(now_epoch_secs);
    }

    /// Computes a frequency * recency-decay score for `key` at `now_epoch_secs`.
    pub fn score(&self, key: &str, now_epoch_secs: u64) -> u64 {
        let Some(entry) = self.entries.get(key) else {
            return 0;
        };
        if entry.count == 0 {
            return 0;
        }
        let age_secs = now_epoch_secs.saturating_sub(entry.last_used_epoch_secs);
        let recency_weight: u64 = if age_secs <= 4 * 3600 {
            100
        } else if age_secs <= 24 * 3600 {
            80
        } else if age_secs <= 7 * 24 * 3600 {
            60
        } else if age_secs <= 30 * 24 * 3600 {
            40
        } else if age_secs <= 90 * 24 * 3600 {
            20
        } else {
            10
        };
        u64::from(entry.count).saturating_mul(recency_weight)
    }

    /// Returns `${XDG_STATE_HOME:-$HOME/.local/state}/tycho/launcher-frecency.json`.
    pub fn default_frecency_path() -> Option<PathBuf> {
        if let Some(xdg_state) = env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
            return Some(
                PathBuf::from(xdg_state)
                    .join("tycho")
                    .join("launcher-frecency.json"),
            );
        }
        env::var_os("HOME").filter(|v| !v.is_empty()).map(|home| {
            PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("tycho")
                .join("launcher-frecency.json")
        })
    }
}

fn slot_or_default(slots: &LoadedSlots, id: &str, fallback_cmd: &str) -> SlotCommand {
    slots.get(id).cloned().unwrap_or(SlotCommand {
        command: fallback_cmd.to_string(),
        args: Vec::new(),
        env: BTreeMap::new(),
    })
}

fn direct_action(
    name: &str,
    comment: &str,
    icon: &str,
    keywords: &[&str],
    slot: SlotCommand,
    extra_args: &[&str],
) -> SpotlightItem {
    let mut args = slot.args;
    args.extend(extra_args.iter().map(|a| (*a).to_string()));
    SpotlightItem::Action(SpotlightAction {
        name: name.to_string(),
        comment: comment.to_string(),
        icon: icon.to_string(),
        keywords: keywords.iter().map(|k| (*k).to_string()).collect(),
        program: slot.command,
        args,
        env: slot.env,
        frecency_key: None,
    })
}

fn terminal_wrapped_action(
    name: &str,
    comment: &str,
    icon: &str,
    keywords: &[&str],
    terminal: &SlotCommand,
    inner: SlotCommand,
    extra_inner_args: &[&str],
) -> SpotlightItem {
    let mut args = terminal.args.clone();
    args.push("-e".to_string());
    args.push(inner.command);
    args.extend(inner.args);
    args.extend(extra_inner_args.iter().map(|a| (*a).to_string()));

    let mut env = terminal.env.clone();
    env.extend(inner.env);

    SpotlightItem::Action(SpotlightAction {
        name: name.to_string(),
        comment: comment.to_string(),
        icon: icon.to_string(),
        keywords: keywords.iter().map(|k| (*k).to_string()).collect(),
        program: terminal.command.clone(),
        args,
        env,
        frecency_key: None,
    })
}

/// Builds Tycho-native Spotlight builtin actions strictly from resolved `slots`.
pub fn builtin_actions(slots: &LoadedSlots) -> Vec<SpotlightItem> {
    let terminal = slot_or_default(slots, "terminal", "rio");
    let control = slot_or_default(slots, "control", "tycho-control");
    let browser = slot_or_default(slots, "browser", "chromium");
    let file_manager = slot_or_default(slots, "file_manager", "tycho-files");
    let system_monitor = slot_or_default(slots, "system_monitor", "btop");
    let bluetooth = slot_or_default(slots, "bluetooth", "bluetui");
    let power_menu = slot_or_default(slots, "power_menu", "tycho-power-session");
    let lock = slot_or_default(slots, "lock", "tycho-lock");

    vec![
        direct_action(
            "System Settings",
            "Open Tycho Control GUI settings",
            "preferences-system-symbolic",
            &["settings", "config", "control", "preferences"],
            control.clone(),
            &["gui"],
        ),
        terminal_wrapped_action(
            "Control Deck (TUI)",
            "Open Tycho Control terminal deck",
            "preferences-system-symbolic",
            &["control", "deck", "tui", "settings"],
            &terminal,
            control,
            &["tui"],
        ),
        direct_action(
            "Terminal",
            "Launch default terminal emulator",
            "utilities-terminal-symbolic",
            &["shell", "console", "term"],
            terminal.clone(),
            &[],
        ),
        direct_action(
            "Web Browser",
            "Launch default web browser",
            "web-browser-symbolic",
            &["browser", "internet", "web"],
            browser,
            &[],
        ),
        terminal_wrapped_action(
            "File Manager",
            "Open terminal file manager",
            "system-file-manager-symbolic",
            &["files", "folders", "directory"],
            &terminal,
            file_manager,
            &[],
        ),
        terminal_wrapped_action(
            "System Monitor",
            "Inspect CPU, memory, and process usage",
            "utilities-system-monitor-symbolic",
            &["monitor", "processes", "cpu", "ram", "top"],
            &terminal,
            system_monitor,
            &[],
        ),
        terminal_wrapped_action(
            "Bluetooth",
            "Manage Bluetooth devices",
            "bluetooth-active-symbolic",
            &["bt", "wireless", "audio", "devices"],
            &terminal,
            bluetooth,
            &[],
        ),
        direct_action(
            "Power Menu",
            "Open session power and logout menu",
            "system-shutdown-symbolic",
            &["shutdown", "reboot", "suspend", "logout", "power"],
            power_menu,
            &[],
        ),
        direct_action(
            "Lock Screen",
            "Lock the active Wayland session",
            "system-lock-screen-symbolic",
            &["lock", "screen", "session"],
            lock,
            &[],
        ),
    ]
}

fn match_rank(
    title: &str,
    subtitle: &str,
    keywords: &[String],
    id: Option<&str>,
    query_lower: &str,
) -> Option<u8> {
    let title_lower = title.to_lowercase();
    if title_lower == query_lower {
        return Some(0);
    }
    if title_lower.starts_with(query_lower) {
        return Some(1);
    }
    if title_lower
        .split(|c: char| c.is_whitespace() || c == '-' || c == '_')
        .any(|word| !word.is_empty() && word.starts_with(query_lower))
    {
        return Some(2);
    }
    if title_lower.contains(query_lower) {
        return Some(3);
    }
    if subtitle.to_lowercase().contains(query_lower)
        || keywords
            .iter()
            .any(|kw| kw.to_lowercase().contains(query_lower))
        || id
            .map(|desktop_id| desktop_id.to_lowercase().contains(query_lower))
            .unwrap_or(false)
    {
        return Some(4);
    }
    None
}

/// Searches apps, desktop actions, and builtin actions for Spotlight mode with frecency ranking.
///
/// - Bare `>` returns a 1-element `[SpotlightItem::RunHint(_)]` prompting `> <command>`.
/// - Prefix `> <cmd>` returns a single `SpotlightItem::ShellCmd`.
/// - Empty query returns up to 5 pinned apps followed by up to 3 builtin actions, truncated to
///   `max_results`.
/// - Non-empty query ranks matches `0..=4` (exact < prefix < word-prefix < substring <
///   comment/keyword/id), sorting higher `frecency.score(...)` ahead of lower score within the
///   same match rank before alphabetical tie-breaking, truncated to `max_results`.
pub fn search_spotlight_with_frecency(
    apps: &[DesktopEntry],
    actions: &[SpotlightItem],
    pinned_ids: &[String],
    frecency: &FrecencyStore,
    now_epoch_secs: u64,
    raw_query: &str,
    max_results: usize,
) -> Vec<SpotlightItem> {
    if max_results == 0 {
        return Vec::new();
    }

    let query = raw_query.trim();
    if let Some(rest) = query.strip_prefix('>') {
        let cmd = rest.trim();
        if cmd.is_empty() {
            return vec![SpotlightItem::RunHint(
                "Run a shell command with > <command>".to_string(),
            )];
        }
        return vec![SpotlightItem::ShellCmd(cmd.to_string())];
    }

    if query.is_empty() {
        let mut results = Vec::new();
        for pinned_id in pinned_ids {
            if results.len() >= 5 {
                break;
            }
            if let Some(entry) = apps
                .iter()
                .find(|app| app.id.eq_ignore_ascii_case(pinned_id))
            {
                results.push(SpotlightItem::App(entry.clone()));
            }
        }
        for action in actions.iter().take(3) {
            results.push(action.clone());
        }
        results.truncate(max_results);
        return results;
    }

    let query_lower = query.to_lowercase();
    let mut ranked: Vec<(u8, u64, String, u8, SpotlightItem)> = Vec::new();

    for app in apps {
        if let Some(rank) = match_rank(
            &app.name,
            &app.comment,
            &app.keywords,
            Some(&app.id),
            &query_lower,
        ) {
            let score = frecency.score(&app.id, now_epoch_secs);
            ranked.push((
                rank,
                score,
                app.name.to_lowercase(),
                0,
                SpotlightItem::App(app.clone()),
            ));
        }

        for desktop_action in &app.actions {
            let tokens = parse_exec_tokens(&desktop_action.exec);
            let mut iter = tokens.into_iter();
            let Some(program) = iter.next().filter(|p| !p.trim().is_empty()) else {
                continue;
            };
            let args: Vec<String> = iter.collect();
            let title = format!("{} — {}", app.name, desktop_action.name);
            let icon = if !desktop_action.icon.is_empty() {
                desktop_action.icon.clone()
            } else if !app.icon.is_empty() {
                app.icon.clone()
            } else {
                "application-x-executable".to_string()
            };
            let action_key = format!("{}::{}", app.id, desktop_action.id);
            if let Some(rank) = match_rank(
                &title,
                &app.comment,
                &app.keywords,
                Some(&action_key),
                &query_lower,
            ) {
                let score = frecency.score(&action_key, now_epoch_secs);
                let item = SpotlightItem::Action(SpotlightAction {
                    name: title.clone(),
                    comment: app.comment.clone(),
                    icon,
                    keywords: app.keywords.clone(),
                    program,
                    args,
                    env: BTreeMap::new(),
                    frecency_key: Some(action_key),
                });
                ranked.push((rank, score, title.to_lowercase(), 1, item));
            }
        }
    }

    for item in actions {
        let (title, subtitle, keywords) = match item {
            SpotlightItem::Action(action) => (
                action.name.as_str(),
                action.comment.as_str(),
                action.keywords.as_slice(),
            ),
            SpotlightItem::App(entry) => (
                entry.name.as_str(),
                entry.comment.as_str(),
                entry.keywords.as_slice(),
            ),
            SpotlightItem::ShellCmd(cmd) => (cmd.as_str(), "", &[][..]),
            SpotlightItem::RunHint(hint) => (item.title(), hint.as_str(), &[][..]),
        };
        if let Some(rank) = match_rank(title, subtitle, keywords, None, &query_lower) {
            let score = item
                .frecency_key()
                .map(|key| frecency.score(key, now_epoch_secs))
                .unwrap_or(0);
            ranked.push((rank, score, title.to_lowercase(), 2, item.clone()));
        }
    }

    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });

    ranked
        .into_iter()
        .take(max_results)
        .map(|(_, _, _, _, item)| item)
        .collect()
}

/// Searches apps and builtin actions for Spotlight mode (delegates to
/// `search_spotlight_with_frecency` with an empty `FrecencyStore`).
pub fn search_spotlight(
    apps: &[DesktopEntry],
    actions: &[SpotlightItem],
    pinned_ids: &[String],
    raw_query: &str,
    max_results: usize,
) -> Vec<SpotlightItem> {
    let empty_frecency = FrecencyStore::new();
    search_spotlight_with_frecency(
        apps,
        actions,
        pinned_ids,
        &empty_frecency,
        0,
        raw_query,
        max_results,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_app(id: &str, name: &str, comment: &str, keywords: &[&str]) -> DesktopEntry {
        DesktopEntry {
            id: id.to_string(),
            path: PathBuf::from(format!("/usr/share/applications/{id}")),
            name: name.to_string(),
            comment: comment.to_string(),
            icon: "application-x-executable".to_string(),
            exec: format!("{id}-bin"),
            working_dir: None,
            terminal: false,
            categories: vec!["Utility".to_string()],
            keywords: keywords.iter().map(|k| (*k).to_string()).collect(),
            actions: Vec::new(),
        }
    }

    #[test]
    fn spotlight_ranking_run_prefix_and_tycho_builtin_actions() {
        let slots = LoadedSlots::default();
        let actions = builtin_actions(&slots);
        assert_eq!(actions.len(), 9);

        // Assert zero legacy sway/personal-path strings in any builtin action.
        for item in &actions {
            if let SpotlightItem::Action(action) = item {
                for text in std::iter::once(action.program.as_str())
                    .chain(action.args.iter().map(String::as_str))
                    .chain(std::iter::once(action.comment.as_str()))
                {
                    assert!(!text.contains("swaymsg"), "unexpected swaymsg in {text}");
                    assert!(!text.contains("waybar"), "unexpected waybar in {text}");
                    assert!(!text.contains("foot"), "unexpected foot in {text}");
                    assert!(!text.contains("/home/"), "unexpected /home/ in {text}");
                }
            }
        }

        let apps = vec![
            sample_app("mid.desktop", "HyperCode", "Substring match", &["editor"]),
            sample_app("word.desktop", "Tycho Code", "Word-prefix match", &[]),
            sample_app("prefix.desktop", "Code Studio", "Prefix match", &[]),
            sample_app("exact.desktop", "Code", "Exact match", &[]),
            sample_app("kw.desktop", "Notes", "Write snippets", &["code-notes"]),
            sample_app("rio.desktop", "Rio", "Terminal emulator", &[]),
            sample_app("chromium.desktop", "Chromium", "Web browser", &[]),
        ];
        let pinned = vec!["chromium.desktop".to_string(), "rio.desktop".to_string()];

        // Ranking order: exact (0) < prefix (1) < word-prefix (2) < substring (3) < keyword (4)
        let results = search_spotlight(&apps, &[], &pinned, "code", 10);
        let titles: Vec<&str> = results.iter().map(SpotlightItem::title).collect();
        assert_eq!(
            titles,
            vec!["Code", "Code Studio", "Tycho Code", "HyperCode", "Notes"]
        );

        // `> echo hello` returns SpotlightKind::Run
        let run_results = search_spotlight(&apps, &actions, &pinned, "> echo hello", 10);
        assert_eq!(run_results.len(), 1);
        assert_eq!(run_results[0].kind(), SpotlightKind::Run);
        assert_eq!(run_results[0].kind().badge(), "Run");
        assert_eq!(run_results[0].title(), "echo hello");

        // Empty query returns pinned apps (up to 5) + builtin actions (up to 3)
        let default_results = search_spotlight(&apps, &actions, &pinned, "", 10);
        assert_eq!(default_results.len(), 5);
        assert_eq!(default_results[0].title(), "Chromium");
        assert_eq!(default_results[1].title(), "Rio");
        assert_eq!(default_results[2].kind(), SpotlightKind::Action);
        assert_eq!(default_results[3].kind(), SpotlightKind::Action);
        assert_eq!(default_results[4].kind(), SpotlightKind::Action);
    }

    #[test]
    fn spotlight_file_manager_defaults_to_tycho_files_and_honors_override() {
        let default_actions = builtin_actions(&LoadedSlots::default());
        let default_fm = default_actions
            .iter()
            .find_map(|item| match item {
                SpotlightItem::Action(action) if action.name == "File Manager" => Some(action),
                _ => None,
            })
            .expect("File Manager builtin action");
        assert_eq!(default_fm.program, "rio");
        assert_eq!(default_fm.args, vec!["-e", "tycho-files"]);

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "tycho-launcher-fm-override-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        std::fs::write(
            temp_dir.join("slots.toml"),
            r#"
version = 1

[slots.file_manager]
command = "lf"
args = []
"#,
        )
        .expect("write temp slots.toml");

        let overridden_slots = crate::load_slots_from_dirs(Some(&temp_dir), None);
        let overridden_actions = builtin_actions(&overridden_slots);
        let overridden_fm = overridden_actions
            .iter()
            .find_map(|item| match item {
                SpotlightItem::Action(action) if action.name == "File Manager" => Some(action),
                _ => None,
            })
            .expect("File Manager builtin action with override");
        assert_eq!(overridden_fm.program, "rio");
        assert_eq!(overridden_fm.args, vec!["-e", "lf"]);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn spotlight_bare_run_prefix_returns_hint_and_frecency_boosts_rank() {
        use crate::desktop::DesktopAction;

        let mut browser = sample_app("chromium.desktop", "Chromium", "Web browser", &[]);
        browser.actions.push(DesktopAction {
            id: "incognito".to_string(),
            name: "New Incognito Window".to_string(),
            exec: "chromium --incognito %U".to_string(),
            icon: "window-new".to_string(),
        });

        let apps = vec![
            sample_app("alpha-code.desktop", "Code Alpha", "Editor A", &[]),
            sample_app("zeta-code.desktop", "Code Zeta", "Editor Z", &[]),
            browser,
        ];

        // 1. Bare `>` returns a 1-element RunHint list with badge == "Run"
        let hint_results = search_spotlight(&apps, &[], &[], ">", 10);
        assert_eq!(hint_results.len(), 1);
        assert!(matches!(hint_results[0], SpotlightItem::RunHint(_)));
        assert_eq!(hint_results[0].kind(), SpotlightKind::Run);
        assert_eq!(hint_results[0].kind().badge(), "Run");
        assert_eq!(hint_results[0].title(), "Type a command to run...");
        assert!(hint_results[0].subtitle().contains("> <command>"));

        // 2. FrecencyStore atomic round-trip + permissions + recency decay
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "tycho-launcher-frecency-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&temp_dir).expect("create temp dir");
        let frecency_path = temp_dir.join("launcher-frecency.json");

        // Missing file loads cleanly as empty store
        assert_eq!(
            FrecencyStore::load_from_path(&frecency_path),
            FrecencyStore::new()
        );

        let now = 1_700_000_000_u64;
        let mut store = FrecencyStore::new();
        store.record_launch("zeta-code.desktop", now - 60);
        store.record_launch("alpha-code.desktop", now - 40 * 24 * 3600);
        assert!(
            store.score("zeta-code.desktop", now) > store.score("alpha-code.desktop", now),
            "recent launch should outscore older launch with equal count"
        );

        store
            .save_atomic(&frecency_path)
            .expect("save frecency atomically");
        let mode = fs::metadata(&frecency_path)
            .expect("frecency metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "frecency file must have 0o600 permissions");

        let reloaded = FrecencyStore::load_from_path(&frecency_path);
        assert_eq!(reloaded, store);

        // Corrupt JSON gracefully returns empty store
        fs::write(&frecency_path, "{corrupt json").expect("write corrupt json");
        assert_eq!(
            FrecencyStore::load_from_path(&frecency_path),
            FrecencyStore::new()
        );

        // 3. Frecency boosts equal-rank alphabetical peer ("Code Zeta" ahead of "Code Alpha")
        let ranked = search_spotlight_with_frecency(&apps, &[], &[], &reloaded, now, "code", 10);
        let titles: Vec<&str> = ranked.iter().map(SpotlightItem::title).collect();
        assert_eq!(titles, vec!["Code Zeta", "Code Alpha"]);

        // 4. DesktopEntry.actions surfaced in non-empty query as "<App Name> — <Action Name>"
        let action_results =
            search_spotlight_with_frecency(&apps, &[], &[], &reloaded, now, "incognito", 10);
        assert_eq!(action_results.len(), 1);
        match &action_results[0] {
            SpotlightItem::Action(action) => {
                assert_eq!(action.name, "Chromium — New Incognito Window");
                assert_eq!(action.program, "chromium");
                assert_eq!(action.args, vec!["--incognito"]);
                assert_eq!(action.icon, "window-new");
            }
            other => panic!("expected SpotlightItem::Action, got {other:?}"),
        }

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn spotlight_desktop_action_frecency_round_trip() {
        use crate::desktop::DesktopAction;

        let mut browser = sample_app("browser.desktop", "Browser", "Web browser", &[]);
        browser.actions.push(DesktopAction {
            id: "alpha".to_string(),
            name: "Alpha Window".to_string(),
            exec: "browser --alpha".to_string(),
            icon: "window-new".to_string(),
        });
        browser.actions.push(DesktopAction {
            id: "beta".to_string(),
            name: "Beta Window".to_string(),
            exec: "browser --beta".to_string(),
            icon: "window-new".to_string(),
        });
        let apps = vec![browser];
        let now = 1_700_000_000_u64;
        let mut store = FrecencyStore::new();

        let initial = search_spotlight_with_frecency(&apps, &[], &[], &store, now, "window", 10);
        let initial_titles: Vec<&str> = initial.iter().map(SpotlightItem::title).collect();
        assert_eq!(
            initial_titles,
            vec!["Browser — Alpha Window", "Browser — Beta Window"]
        );

        let beta_key = initial[1].frecency_key();
        assert_eq!(beta_key, Some("browser.desktop::beta"));
        store.record_launch(beta_key.expect("beta action frecency key"), now);

        let reranked = search_spotlight_with_frecency(&apps, &[], &[], &store, now, "window", 10);
        let reranked_titles: Vec<&str> = reranked.iter().map(SpotlightItem::title).collect();
        assert_eq!(
            reranked_titles,
            vec!["Browser — Beta Window", "Browser — Alpha Window"]
        );
    }
}
