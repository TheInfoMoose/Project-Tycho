use std::collections::{BTreeMap, HashSet};
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::DEFAULT_DESKTOP_NAME;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    All,
    Pinned,
    Development,
    Internet,
    Media,
    Games,
    Office,
    System,
    Other,
}

impl Category {
    pub const SIDEBAR_ORDER: &'static [Category] = &[
        Category::All,
        Category::Pinned,
        Category::Development,
        Category::Internet,
        Category::Media,
        Category::Games,
        Category::Office,
        Category::System,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::All => "All",
            Category::Pinned => "Pinned",
            Category::Development => "Development",
            Category::Internet => "Internet",
            Category::Media => "Media",
            Category::Games => "Games",
            Category::Office => "Office",
            Category::System => "System",
            Category::Other => "Other",
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            Category::All => "view-app-grid-symbolic",
            Category::Pinned => "starred-symbolic",
            Category::Development => "applications-development-symbolic",
            Category::Internet => "applications-internet-symbolic",
            Category::Media => "applications-multimedia-symbolic",
            Category::Games => "applications-games-symbolic",
            Category::Office => "applications-office-symbolic",
            Category::System => "applications-system-symbolic",
            Category::Other => "applications-other-symbolic",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopAction {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopEntry {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub comment: String,
    pub icon: String,
    pub exec: String,
    pub working_dir: Option<PathBuf>,
    pub terminal: bool,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    #[serde(default)]
    pub actions: Vec<DesktopAction>,
}

impl DesktopEntry {
    fn has_any_category(&self, candidates: &[&str]) -> bool {
        self.categories
            .iter()
            .any(|cat| candidates.iter().any(|c| cat.eq_ignore_ascii_case(c)))
    }

    pub fn matches_category(&self, cat: Category, pinned_ids: &[String]) -> bool {
        match cat {
            Category::All => true,
            Category::Pinned => pinned_ids
                .iter()
                .any(|pinned| pinned.eq_ignore_ascii_case(&self.id)),
            Category::Development => self.has_any_category(&[
                "Development",
                "IDE",
                "RevisionControl",
                "Debugger",
                "Building",
                "WebDevelopment",
                "Programming",
            ]),
            Category::Internet => self.has_any_category(&[
                "Network",
                "WebBrowser",
                "Email",
                "Chat",
                "InstantMessaging",
                "FileTransfer",
                "P2P",
                "RemoteAccess",
            ]),
            Category::Media => self.has_any_category(&[
                "AudioVideo",
                "Audio",
                "Video",
                "Graphics",
                "Music",
                "Player",
                "Recorder",
                "Photography",
                "TV",
            ]),
            Category::Games => self.has_any_category(&[
                "Game",
                "Games",
                "Emulator",
                "ArcadeGame",
                "BoardGame",
                "CardGame",
                "RolePlaying",
                "Simulation",
                "SportsGame",
                "StrategyGame",
            ]),
            Category::Office => self.has_any_category(&[
                "Office",
                "WordProcessor",
                "Spreadsheet",
                "Presentation",
                "Calendar",
                "ContactManagement",
                "Publishing",
                "Viewer",
                "Finance",
            ]),
            Category::System => self.has_any_category(&[
                "System",
                "Settings",
                "Utility",
                "TerminalEmulator",
                "FileManager",
                "Monitor",
                "PackageManager",
                "HardwareSettings",
                "DesktopSettings",
                "Security",
            ]),
            Category::Other => {
                !self.matches_category(Category::Development, pinned_ids)
                    && !self.matches_category(Category::Internet, pinned_ids)
                    && !self.matches_category(Category::Media, pinned_ids)
                    && !self.matches_category(Category::Games, pinned_ids)
                    && !self.matches_category(Category::Office, pinned_ids)
                    && !self.matches_category(Category::System, pinned_ids)
            }
        }
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        self.name.to_lowercase().contains(&q)
            || self.comment.to_lowercase().contains(&q)
            || self.id.to_lowercase().contains(&q)
            || self
                .keywords
                .iter()
                .any(|kw| kw.to_lowercase().contains(&q))
    }
}

/// Splits an `XDG_CURRENT_DESKTOP` value on `':'`, trimming non-empty desktop names.
/// Defaults to `vec!["Tycho"]` when unset or empty.
pub fn current_desktop_names(raw: Option<&str>) -> Vec<String> {
    let names: Vec<String> = raw
        .unwrap_or_default()
        .split(':')
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if names.is_empty() {
        vec![DEFAULT_DESKTOP_NAME.to_owned()]
    } else {
        names
    }
}

fn split_semicolon_list(raw: &str) -> Vec<String> {
    raw.split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn matches_any_desktop(list: &[String], active_desktops: &[String]) -> bool {
    list.iter().any(|entry| {
        active_desktops
            .iter()
            .any(|active| entry.eq_ignore_ascii_case(active))
    })
}

fn unescape_desktop_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('s') => out.push(' '),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_executable_regular_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
}

fn try_exec_available(try_exec: &str, search_path: Option<&OsStr>) -> bool {
    let trimmed = try_exec.trim();
    if trimmed.is_empty() {
        return true;
    }
    let candidate = Path::new(trimmed);
    if candidate.is_absolute() || trimmed.contains('/') {
        return is_executable_regular_file(candidate);
    }
    let Some(paths) = search_path else {
        return false;
    };
    env::split_paths(paths).any(|dir| is_executable_regular_file(&dir.join(trimmed)))
}

enum DesktopSection {
    Other,
    DesktopEntry,
    DesktopAction(String),
}

#[derive(Default)]
struct RawDesktopAction {
    name: Option<String>,
    exec: Option<String>,
    icon: String,
}

/// Parses a single `.desktop` file's contents, filtering `OnlyShowIn` / `NotShowIn`
/// case-insensitively against `active_desktops` and verifying `TryExec=` against `search_path`.
pub fn parse_desktop_str_with_path(
    content: &str,
    id: String,
    path: PathBuf,
    active_desktops: &[String],
    search_path: Option<&OsStr>,
) -> Option<DesktopEntry> {
    let mut section = DesktopSection::Other;
    let mut entry_type: Option<String> = None;
    let mut name: Option<String> = None;
    let mut comment: Option<String> = None;
    let mut generic_name: Option<String> = None;
    let mut icon = String::new();
    let mut exec: Option<String> = None;
    let mut try_exec: Option<String> = None;
    let mut working_dir: Option<PathBuf> = None;
    let mut terminal = false;
    let mut no_display = false;
    let mut hidden = false;
    let mut only_show_in: Vec<String> = Vec::new();
    let mut not_show_in: Vec<String> = Vec::new();
    let mut categories: Vec<String> = Vec::new();
    let mut keywords: Vec<String> = Vec::new();
    let mut action_ids: Vec<String> = Vec::new();
    let mut raw_actions: BTreeMap<String, RawDesktopAction> = BTreeMap::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if line == "[Desktop Entry]" {
                section = DesktopSection::DesktopEntry;
            } else if let Some(action_id) = line
                .strip_prefix("[Desktop Action ")
                .and_then(|rest| rest.strip_suffix(']'))
                .map(str::trim)
                .filter(|id| !id.is_empty())
            {
                section = DesktopSection::DesktopAction(action_id.to_owned());
            } else {
                section = DesktopSection::Other;
            }
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();

        match &section {
            DesktopSection::DesktopEntry => match key {
                "Type" => entry_type = Some(value.to_string()),
                "Name" => name = Some(unescape_desktop_string(value)),
                "Comment" => comment = Some(unescape_desktop_string(value)),
                "GenericName" => generic_name = Some(unescape_desktop_string(value)),
                "Icon" => icon = value.to_string(),
                "Exec" => exec = Some(value.to_string()),
                "TryExec" => try_exec = Some(value.to_string()),
                "Path" => {
                    if !value.is_empty() {
                        working_dir = Some(PathBuf::from(value));
                    }
                }
                "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
                "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
                "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
                "OnlyShowIn" => only_show_in = split_semicolon_list(value),
                "NotShowIn" => not_show_in = split_semicolon_list(value),
                "Categories" => categories = split_semicolon_list(value),
                "Keywords" => {
                    keywords = split_semicolon_list(value)
                        .into_iter()
                        .map(|kw| unescape_desktop_string(&kw))
                        .collect();
                }
                "Actions" => action_ids = split_semicolon_list(value),
                _ => {}
            },
            DesktopSection::DesktopAction(action_id) => {
                let entry = raw_actions.entry(action_id.clone()).or_default();
                match key {
                    "Name" => entry.name = Some(unescape_desktop_string(value)),
                    "Exec" => entry.exec = Some(value.to_string()),
                    "Icon" => entry.icon = value.to_string(),
                    _ => {}
                }
            }
            DesktopSection::Other => {}
        }
    }

    if entry_type.as_deref() != Some("Application") {
        return None;
    }
    if no_display || hidden {
        return None;
    }
    if let Some(ref try_exec_val) = try_exec {
        if !try_exec_val.is_empty() && !try_exec_available(try_exec_val, search_path) {
            return None;
        }
    }
    if !only_show_in.is_empty() && !matches_any_desktop(&only_show_in, active_desktops) {
        return None;
    }
    if !not_show_in.is_empty() && matches_any_desktop(&not_show_in, active_desktops) {
        return None;
    }

    let name = name.filter(|s| !s.is_empty())?;
    let exec = exec.filter(|s| !s.is_empty())?;
    let resolved_comment = comment
        .filter(|s| !s.is_empty())
        .or_else(|| generic_name.filter(|s| !s.is_empty()))
        .unwrap_or_default();

    let mut actions = Vec::new();
    for action_id in action_ids {
        let Some(raw) = raw_actions.remove(&action_id) else {
            continue;
        };
        let Some(action_name) = raw.name.filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(action_exec) = raw.exec.filter(|s| !s.is_empty()) else {
            continue;
        };
        actions.push(DesktopAction {
            id: action_id,
            name: action_name,
            exec: action_exec,
            icon: raw.icon,
        });
    }

    Some(DesktopEntry {
        id,
        path,
        name,
        comment: resolved_comment,
        icon,
        exec,
        working_dir,
        terminal,
        categories,
        keywords,
        actions,
    })
}

/// Parses a single `.desktop` file's contents, filtering `OnlyShowIn` / `NotShowIn`
/// case-insensitively against `active_desktops`.
pub fn parse_desktop_str(
    content: &str,
    id: String,
    path: PathBuf,
    active_desktops: &[String],
) -> Option<DesktopEntry> {
    let search_path = env::var_os("PATH");
    parse_desktop_str_with_path(content, id, path, active_desktops, search_path.as_deref())
}

/// Reads and parses a `.desktop` file from disk.
pub fn parse_desktop_file(path: &Path, active_desktops: &[String]) -> Option<DesktopEntry> {
    let id = path.file_name()?.to_str()?.to_string();
    let content = fs::read_to_string(path).ok()?;
    parse_desktop_str(&content, id, path.to_path_buf(), active_desktops)
}

fn push_unique(dirs: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !dirs.contains(&candidate) {
        dirs.push(candidate);
    }
}

/// Returns XDG `.desktop` application directories in descending priority order,
/// honoring `XDG_DATA_HOME`, `XDG_DATA_DIRS`, and standard Flatpak export fallbacks.
pub fn desktop_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    let data_home = env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| PathBuf::from(home).join(".local/share"))
        });

    if let Some(ref home_share) = data_home {
        push_unique(&mut dirs, home_share.join("applications"));
    }

    let data_dirs_raw = env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());

    for segment in data_dirs_raw.split(':') {
        let trimmed = segment.trim();
        if !trimmed.is_empty() {
            push_unique(&mut dirs, PathBuf::from(trimmed).join("applications"));
        }
    }

    if let Some(home_share) = data_home {
        push_unique(
            &mut dirs,
            home_share.join("flatpak/exports/share/applications"),
        );
    }
    push_unique(
        &mut dirs,
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    );

    dirs
}

/// Loads `.desktop` entries across `dirs` in priority order. Higher-priority directories
/// shadow lower-priority entries with the same filename `id` — including when the higher-priority
/// file sets `Hidden=true` or `NoDisplay=true`. Results are sorted case-insensitively by `name`
/// then `id`.
pub fn load_desktop_entries_from_dirs(
    dirs: &[PathBuf],
    active_desktops: &[String],
) -> Vec<DesktopEntry> {
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut entries = Vec::new();

    for dir in dirs {
        let Ok(read_dir) = fs::read_dir(dir) else {
            continue;
        };

        let mut dir_paths: Vec<PathBuf> = read_dir
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("desktop"))
            .collect();
        dir_paths.sort();

        for path in dir_paths {
            let Some(id) = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(ToOwned::to_owned)
            else {
                continue;
            };

            if !seen_ids.insert(id) {
                continue;
            }

            if let Some(entry) = parse_desktop_file(&path, active_desktops) {
                entries.push(entry);
            }
        }
    }

    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });

    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{build_desktop_launch_plan, parse_exec_tokens, LoadedSlots, SlotCommand};
    use std::collections::BTreeMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after UNIX_EPOCH")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tycho-launcher-desktop-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn desktop_parser_honors_xdg_current_desktop_and_shadowing() {
        assert_eq!(current_desktop_names(None), vec!["Tycho"]);
        assert_eq!(current_desktop_names(Some("  :  ")), vec!["Tycho"]);
        assert_eq!(
            current_desktop_names(Some("Tycho:wlroots")),
            vec!["Tycho", "wlroots"]
        );

        let root = unique_temp_dir("xdg-shadow");
        let high_dir = root.join("high");
        let low_dir = root.join("low");
        fs::create_dir_all(&high_dir).expect("create high dir");
        fs::create_dir_all(&low_dir).expect("create low dir");

        // OnlyShowIn=Tycho (included)
        fs::write(
            low_dir.join("tycho-only.desktop"),
            r#"
[Desktop Entry]
Type=Application
Name=Tycho Tool
Comment=Native tool
Exec=tycho-tool --percent %% --open %U
Icon=utilities-terminal
OnlyShowIn=Tycho;
Categories=System;
"#,
        )
        .expect("write tycho-only.desktop");

        // NotShowIn=Tycho (excluded)
        fs::write(
            low_dir.join("not-tycho.desktop"),
            r#"
[Desktop Entry]
Type=Application
Name=Excluded On Tycho
Exec=excluded-app
NotShowIn=Tycho;
"#,
        )
        .expect("write not-tycho.desktop");

        // OnlyShowIn=GNOME (excluded)
        fs::write(
            low_dir.join("gnome-only.desktop"),
            r#"
[Desktop Entry]
Type=Application
Name=GNOME Only
Exec=gnome-only
OnlyShowIn=GNOME;
"#,
        )
        .expect("write gnome-only.desktop");

        // Lower-priority visible entry shadowed by higher-priority NoDisplay=true
        fs::write(
            low_dir.join("shadowed.desktop"),
            r#"
[Desktop Entry]
Type=Application
Name=Shadowed App
Exec=shadowed-app
"#,
        )
        .expect("write low shadowed.desktop");

        fs::write(
            high_dir.join("shadowed.desktop"),
            r#"
[Desktop Entry]
Type=Application
Name=Shadowed App
Exec=shadowed-app
NoDisplay=true
"#,
        )
        .expect("write high shadowed.desktop");

        // Terminal=true entry to verify slot wrapping
        fs::write(
            high_dir.join("htop.desktop"),
            r#"
[Desktop Entry]
Type=Application
Name=Btop Monitor
Exec=btop --utf-force %F
Terminal=true
Categories=System;Monitor;
"#,
        )
        .expect("write htop.desktop");

        let desktops = current_desktop_names(Some("Tycho"));
        let entries = load_desktop_entries_from_dirs(&[high_dir, low_dir], &desktops);
        let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["htop.desktop", "tycho-only.desktop"]);

        // Verify XDG Exec field-code stripping (%U, %%)
        let tycho_tool = entries
            .iter()
            .find(|e| e.id == "tycho-only.desktop")
            .expect("tycho-only entry");
        let tokens = parse_exec_tokens(&tycho_tool.exec);
        assert_eq!(tokens, vec!["tycho-tool", "--percent", "%", "--open"]);

        // Verify Terminal=true wrapping with configured terminal slot
        let mut slots = LoadedSlots::default();
        let mut term_env = BTreeMap::new();
        term_env.insert("TERM_PROFILE".to_string(), "gaming".to_string());
        slots.insert(
            "terminal",
            SlotCommand {
                command: "rio".to_string(),
                args: vec!["--title".to_string(), "tycho".to_string()],
                env: term_env,
            },
        );
        let btop_entry = entries
            .iter()
            .find(|e| e.id == "htop.desktop")
            .expect("btop entry");
        let plan = build_desktop_launch_plan(btop_entry, &slots).expect("build terminal plan");
        assert_eq!(plan.program, "rio");
        assert_eq!(
            plan.args,
            vec!["--title", "tycho", "-e", "btop", "--utf-force"]
        );
        assert_eq!(
            plan.env.get("TERM_PROFILE").map(String::as_str),
            Some("gaming")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_parser_honors_try_exec_escapes_and_desktop_actions() {
        let root = unique_temp_dir("try-exec-actions");
        let bin_dir = root.join("bin");
        fs::create_dir_all(&bin_dir).expect("create temp bin dir");

        let exec_bin = bin_dir.join("tycho-sample-bin");
        fs::write(&exec_bin, "#!/bin/sh\nexit 0\n").expect("write executable");
        fs::set_permissions(&exec_bin, fs::Permissions::from_mode(0o755))
            .expect("set executable mode");

        let non_exec_bin = bin_dir.join("non-exec-bin");
        fs::write(&non_exec_bin, "not executable").expect("write non-executable");
        fs::set_permissions(&non_exec_bin, fs::Permissions::from_mode(0o644))
            .expect("set non-exec mode");

        let desktops = current_desktop_names(Some("Tycho"));
        let search_path = bin_dir.as_os_str();

        // Missing TryExec binary -> None
        let missing_try_exec = r#"
[Desktop Entry]
Type=Application
Name=Missing Tool
TryExec=definitely-missing-tool
Exec=definitely-missing-tool
"#;
        assert!(parse_desktop_str_with_path(
            missing_try_exec,
            "missing.desktop".to_string(),
            root.join("missing.desktop"),
            &desktops,
            Some(search_path),
        )
        .is_none());

        // Non-executable TryExec binary -> None
        let non_exec_desktop = format!(
            "[Desktop Entry]\nType=Application\nName=NonExec\nTryExec={}\nExec=non-exec-bin\n",
            non_exec_bin.display()
        );
        assert!(parse_desktop_str_with_path(
            &non_exec_desktop,
            "non-exec.desktop".to_string(),
            root.join("non-exec.desktop"),
            &desktops,
            Some(search_path),
        )
        .is_none());

        // Executable TryExec in search_path + Freedesktop escapes + Desktop Actions
        let valid_desktop = r#"
[Desktop Entry]
Type=Application
Name=Tycho\sBrowser\\Next
Comment=Fast\sweb\nbrowser\twith\r\nlines\\escaped
Keywords=web\sbrowser;fast\\net;
TryExec=tycho-sample-bin
Exec=tycho-sample-bin --flag "hello\ world" %U
Icon=web-browser
Actions=new-window;missing-exec;private-window;

[Desktop Action new-window]
Name=New\sWindow
Exec=tycho-sample-bin --new-window
Icon=window-new

[Desktop Action missing-exec]
Name=Incomplete Action

[Desktop Action private-window]
Name=Private\sWindow
Exec=tycho-sample-bin --incognito
"#;
        let entry = parse_desktop_str_with_path(
            valid_desktop,
            "tycho-browser.desktop".to_string(),
            root.join("tycho-browser.desktop"),
            &desktops,
            Some(search_path),
        )
        .expect("executable TryExec should parse");

        assert_eq!(entry.name, "Tycho Browser\\Next");
        assert_eq!(entry.comment, "Fast web\nbrowser\twith\r\nlines\\escaped");
        assert_eq!(entry.keywords, vec!["web browser", "fast\\net"]);
        // Exec escapes are preserved for parse_exec_tokens rather than unescaped here.
        assert_eq!(entry.exec, r#"tycho-sample-bin --flag "hello\ world" %U"#);

        assert_eq!(entry.actions.len(), 2);
        assert_eq!(
            entry.actions[0],
            DesktopAction {
                id: "new-window".to_string(),
                name: "New Window".to_string(),
                exec: "tycho-sample-bin --new-window".to_string(),
                icon: "window-new".to_string(),
            }
        );
        assert_eq!(
            entry.actions[1],
            DesktopAction {
                id: "private-window".to_string(),
                name: "Private Window".to_string(),
                exec: "tycho-sample-bin --incognito".to_string(),
                icon: String::new(),
            }
        );

        let _ = fs::remove_dir_all(&root);
    }
}
