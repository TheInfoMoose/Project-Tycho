use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::desktop::{Category, DesktopEntry};
#[cfg(feature = "gtk4-ui")]
use crate::spotlight::FrecencyStore;
use crate::spotlight::SpotlightItem;
#[cfg(feature = "gtk4-ui")]
use crate::SlotCommand;
use crate::{
    build_desktop_launch_plan, CommandLauncher, LaunchPlan, LauncherConfig, LauncherError,
    LoadedSlots,
};

pub const APP_MENU_NAMESPACE: &str = "tycho-launcher";
pub const SPOTLIGHT_NAMESPACE: &str = "tycho-spotlight";
pub const DMENU_NAMESPACE: &str = "tycho-dmenu";
pub const MIN_MENU_WIDTH_PX: i32 = 600;
pub const MIN_MENU_HEIGHT_PX: i32 = 560;
pub const MIN_SPOTLIGHT_WIDTH_PX: i32 = 620;
pub const FOCUS_OUT_GRACE_MS: u64 = 200;

pub const LAUNCHER_CSS: &str = r#"
* {
    transition: none;
    animation: none;
}

window,
.launcher-frame,
.spotlight-frame {
    background-color: #181a1f;
    color: #e6e9ef;
    border: 1px solid #2e3440;
    border-radius: 6px;
}

.launcher-search {
    background-color: #20232b;
    color: #e6e9ef;
    border: 1px solid #353b48;
    border-radius: 4px;
    padding: 6px 10px;
}

.category-sidebar {
    background-color: #14161b;
    border-right: 1px solid #2a2f3a;
    padding: 6px;
}

.category-button {
    background-color: transparent;
    color: #c8cdd8;
    border-radius: 4px;
    padding: 6px 8px;
}

.category-button:hover,
.category-button.active {
    background-color: #2b313f;
    color: #ffffff;
}

.launcher-list {
    background-color: transparent;
}

.launcher-list row {
    padding: 6px 10px;
    border-radius: 4px;
}

.launcher-list row:selected {
    background-color: #2d3748;
    color: #ffffff;
}

.entry-title {
    font-weight: 600;
    color: #f0f3f8;
}

.entry-subtitle {
    font-size: 0.9em;
    color: #9aa3b2;
}

.spotlight-badge {
    background-color: #2c3342;
    color: #b7c4db;
    border-radius: 3px;
    padding: 2px 6px;
    font-size: 0.8em;
    font-weight: 600;
}

.launcher-footer {
    border-top: 1px solid #2a2f3a;
    padding: 6px 8px;
}

.footer-button {
    background-color: #222630;
    color: #dce1ea;
    border-radius: 4px;
    padding: 5px 10px;
}

.footer-button:hover {
    background-color: #303645;
}

.launcher-error {
    background-color: #3a1f24;
    color: #ffb4bc;
    border: 1px solid #6e2f39;
    border-radius: 4px;
    padding: 6px 10px;
    font-size: 0.9em;
}

.launcher-empty {
    color: #9aa3b2;
    padding: 16px 10px;
    font-style: italic;
}

.dmenu-prompt {
    color: #b7c4db;
    font-weight: 600;
    padding: 0 6px 0 2px;
}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherMode {
    AppMenu,
    Spotlight,
    Dmenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherKey {
    Escape,
    Return,
    Up,
    Down,
    CtrlF,
    Slash,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherDisposition {
    Close,
    ActivateSelected,
    MoveNext,
    MovePrev,
    FocusSearch,
    PassThrough,
}

/// Maps a logical key event into a launcher UI disposition.
pub fn handle_launcher_key(key: LauncherKey, search_focused: bool) -> LauncherDisposition {
    match key {
        LauncherKey::Escape => LauncherDisposition::Close,
        LauncherKey::Return => LauncherDisposition::ActivateSelected,
        LauncherKey::Up => LauncherDisposition::MovePrev,
        LauncherKey::Down => LauncherDisposition::MoveNext,
        LauncherKey::CtrlF => LauncherDisposition::FocusSearch,
        LauncherKey::Slash => {
            if search_focused {
                LauncherDisposition::PassThrough
            } else {
                LauncherDisposition::FocusSearch
            }
        }
        LauncherKey::Other => LauncherDisposition::PassThrough,
    }
}

/// Maps a logical key event into an App Menu disposition, passing `Up`, `Down`, and `Return`
/// through when a sidebar or footer button holds focus.
pub fn handle_app_menu_key(
    key: LauncherKey,
    search_focused: bool,
    button_focused: bool,
) -> LauncherDisposition {
    if button_focused
        && matches!(
            key,
            LauncherKey::Up | LauncherKey::Down | LauncherKey::Return
        )
    {
        return LauncherDisposition::PassThrough;
    }
    handle_launcher_key(key, search_focused)
}

/// Computes the vertical scroll adjustment value needed to keep a row visible.
pub fn compute_scroll_value_for_row(
    current_value: f64,
    page_size: f64,
    upper: f64,
    row_top: f64,
    row_height: f64,
) -> f64 {
    if page_size <= 0.0 || upper <= page_size {
        return 0.0;
    }
    let max_scroll = (upper - page_size).max(0.0);
    let row_bottom = row_top + row_height;
    if row_top >= current_value && row_bottom <= current_value + page_size {
        current_value.clamp(0.0, max_scroll)
    } else if row_top < current_value {
        row_top.clamp(0.0, max_scroll)
    } else {
        (row_bottom - page_size).clamp(0.0, max_scroll)
    }
}

/// Resolved source for a launcher icon entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconSource {
    FilePath(PathBuf),
    ThemeName(String),
}

/// Resolves an icon string into either an existing absolute file path or a theme icon name.
pub fn resolve_icon_source(icon: &str, fallback: &str) -> IconSource {
    let trimmed = icon.trim();
    if trimmed.is_empty() {
        return IconSource::ThemeName(fallback.to_owned());
    }
    let path = Path::new(trimmed);
    if path.is_absolute() && path.is_file() {
        IconSource::FilePath(PathBuf::from(trimmed))
    } else {
        IconSource::ThemeName(trimmed.to_owned())
    }
}

/// Returns `true` when focus loss should dismiss the launcher window (strictly past grace window).
pub fn should_close_on_focus_loss(elapsed: Duration) -> bool {
    elapsed > Duration::from_millis(FOCUS_OUT_GRACE_MS)
}

/// Toolkit-independent state model for the categorized App Menu.
#[derive(Debug, Clone)]
pub struct AppMenuState {
    entries: Vec<DesktopEntry>,
    category: Category,
    query: String,
    selected_index: usize,
}

impl AppMenuState {
    pub fn new(entries: Vec<DesktopEntry>) -> Self {
        Self {
            entries,
            category: Category::All,
            query: String::new(),
            selected_index: 0,
        }
    }

    pub fn category(&self) -> Category {
        self.category
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub fn set_category(&mut self, category: Category) {
        self.category = category;
        self.selected_index = 0;
    }

    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.selected_index = 0;
    }

    pub fn filtered_entries<'a>(&'a self, pinned_ids: &[String]) -> Vec<&'a DesktopEntry> {
        self.entries
            .iter()
            .filter(|entry| {
                entry.matches_category(self.category, pinned_ids)
                    && entry.matches_query(&self.query)
            })
            .collect()
    }

    pub fn set_selected_index(&mut self, index: usize, pinned_ids: &[String]) {
        let len = self.filtered_entries(pinned_ids).len();
        if len == 0 {
            self.selected_index = 0;
        } else {
            self.selected_index = index.min(len - 1);
        }
    }

    pub fn move_selection(&mut self, delta: isize, pinned_ids: &[String]) {
        let len = self.filtered_entries(pinned_ids).len();
        if len == 0 {
            self.selected_index = 0;
            return;
        }
        let current = self.selected_index.min(len - 1) as isize;
        self.selected_index = (current + delta).rem_euclid(len as isize) as usize;
    }

    pub fn selected_entry<'a>(&'a self, pinned_ids: &[String]) -> Option<&'a DesktopEntry> {
        let filtered = self.filtered_entries(pinned_ids);
        if filtered.is_empty() {
            return None;
        }
        filtered
            .get(self.selected_index)
            .copied()
            .or_else(|| filtered.first().copied())
    }
}

/// Sanitizes ASCII control characters and performs Unicode-safe truncation with `"..."`
/// when `max_chars >= 4`.
pub fn truncate_entry_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let cleaned: String = text.chars().filter(|ch| !ch.is_ascii_control()).collect();
    let count = cleaned.chars().count();
    if count <= max_chars {
        return cleaned;
    }
    if max_chars >= 4 {
        let mut out: String = cleaned.chars().take(max_chars - 3).collect();
        out.push_str("...");
        out
    } else {
        cleaned.chars().take(max_chars).collect()
    }
}

/// Returns the default single-instance toggle socket path for `mode`.
pub fn default_toggle_socket_path(mode: LauncherMode) -> PathBuf {
    let filename = match mode {
        LauncherMode::AppMenu => "tycho-launcher.sock",
        LauncherMode::Spotlight => "tycho-spotlight.sock",
        LauncherMode::Dmenu => "tycho-dmenu.sock",
    };
    let base = env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    base.join(filename)
}

/// Formats a deterministic dry-run summary for headless inspection and verification.
pub fn format_launcher_dry_run_summary(
    mode: LauncherMode,
    config: &LauncherConfig,
    slots: &LoadedSlots,
    toggle_socket: &Path,
    entries_count: usize,
) -> String {
    let (mode_name, namespace, geometry) = match mode {
        LauncherMode::AppMenu => {
            let width = config.menu_width_px.max(MIN_MENU_WIDTH_PX);
            let height = config.menu_height_px.max(MIN_MENU_HEIGHT_PX);
            (
                "app-menu",
                APP_MENU_NAMESPACE,
                format!("anchor=top|left margin=(4,4) size={width}x{height}px"),
            )
        }
        LauncherMode::Spotlight => {
            let width = config.spotlight_width_px.max(MIN_SPOTLIGHT_WIDTH_PX);
            let max_height = config.spotlight_max_height_px;
            (
                "spotlight",
                SPOTLIGHT_NAMESPACE,
                format!("anchor=top margin_top=96px width={width}px max_height={max_height}px"),
            )
        }
        LauncherMode::Dmenu => {
            let width = config.spotlight_width_px.max(MIN_SPOTLIGHT_WIDTH_PX);
            let max_height = config.spotlight_max_height_px;
            (
                "dmenu",
                DMENU_NAMESPACE,
                format!("anchor=top margin_top=96px width={width}px max_height={max_height}px"),
            )
        }
    };

    let terminal_cmd = slots
        .get("terminal")
        .map(|s| s.command.as_str())
        .unwrap_or("rio");
    let control_cmd = slots
        .get("control")
        .map(|s| s.command.as_str())
        .unwrap_or("tycho-control");
    let power_cmd = slots
        .get("power_menu")
        .map(|s| s.command.as_str())
        .unwrap_or("tycho-power-session");

    format!(
        "mode={mode_name}\n\
         namespace={namespace}\n\
         layer=overlay keyboard_mode=exclusive animations=false\n\
         {geometry}\n\
         toggle_socket={}\n\
         entries={entries_count}\n\
         pinned={}\n\
         slots=control:{control_cmd},terminal:{terminal_cmd},power_menu:{power_cmd}",
        toggle_socket.display(),
        config.pinned_ids.join(","),
    )
}

/// Executes a deferred `LaunchPlan` after window dismissal and `ToggleGuard` drop.
pub fn run_deferred_selection<L: CommandLauncher>(
    selected: Option<LaunchPlan>,
    launcher: &L,
) -> Result<(), LauncherError> {
    if let Some(plan) = selected {
        launcher.launch(&plan)?;
    }
    Ok(())
}

/// Builds a `LaunchPlan` from a `SpotlightItem` and resolved `LoadedSlots`.
pub fn build_spotlight_launch_plan(
    item: &SpotlightItem,
    slots: &LoadedSlots,
) -> Result<LaunchPlan, LauncherError> {
    match item {
        SpotlightItem::App(entry) => build_desktop_launch_plan(entry, slots),
        SpotlightItem::Action(action) => {
            if action.program.trim().is_empty() {
                return Err(LauncherError::EmptyCommand);
            }
            Ok(LaunchPlan {
                program: action.program.clone(),
                args: action.args.clone(),
                env: action.env.clone(),
                working_dir: None,
            })
        }
        SpotlightItem::ShellCmd(cmd) => {
            let trimmed = cmd.trim();
            if trimmed.is_empty() {
                return Err(LauncherError::EmptyCommand);
            }
            Ok(LaunchPlan {
                program: "/bin/sh".to_owned(),
                args: vec!["-c".to_owned(), trimmed.to_owned()],
                env: BTreeMap::new(),
                working_dir: None,
            })
        }
        SpotlightItem::RunHint(_) => Err(LauncherError::EmptyCommand),
    }
}

#[cfg(feature = "gtk4-ui")]
fn slot_launch_plan(
    slots: &LoadedSlots,
    slot_id: &str,
    fallback_cmd: &str,
    extra_args: &[&str],
) -> LaunchPlan {
    let spec = slots.get(slot_id).cloned().unwrap_or(SlotCommand {
        command: fallback_cmd.to_owned(),
        args: Vec::new(),
        env: BTreeMap::new(),
    });
    let mut args = spec.args;
    args.extend(extra_args.iter().map(|arg| (*arg).to_owned()));
    LaunchPlan {
        program: spec.command,
        args,
        env: spec.env,
        working_dir: None,
    }
}

#[cfg(feature = "gtk4-ui")]
struct DryRunCommandLauncher;

#[cfg(feature = "gtk4-ui")]
impl CommandLauncher for DryRunCommandLauncher {
    fn launch(&self, plan: &LaunchPlan) -> Result<(), LauncherError> {
        if plan.program.trim().is_empty() {
            return Err(LauncherError::EmptyCommand);
        }
        if plan.args.is_empty() {
            println!("[dry-run] launch: {}", plan.program);
        } else {
            println!("[dry-run] launch: {} {}", plan.program, plan.args.join(" "));
        }
        Ok(())
    }

    fn launch_shell(&self, cmd: &str) -> Result<(), LauncherError> {
        let trimmed = cmd.trim();
        if trimmed.is_empty() {
            return Err(LauncherError::EmptyCommand);
        }
        println!("[dry-run] launch_shell: /bin/sh -c {trimmed}");
        Ok(())
    }
}

#[cfg(feature = "gtk4-ui")]
fn map_gdk_key(key: gtk4::gdk::Key, modifier: gtk4::gdk::ModifierType) -> LauncherKey {
    use gtk4::gdk;
    if modifier.contains(gdk::ModifierType::CONTROL_MASK)
        && matches!(key, gdk::Key::f | gdk::Key::F)
    {
        return LauncherKey::CtrlF;
    }
    match key {
        gdk::Key::Escape => LauncherKey::Escape,
        gdk::Key::Return | gdk::Key::KP_Enter => LauncherKey::Return,
        gdk::Key::Up => LauncherKey::Up,
        gdk::Key::Down => LauncherKey::Down,
        gdk::Key::slash => LauncherKey::Slash,
        _ => LauncherKey::Other,
    }
}

#[cfg(feature = "gtk4-ui")]
fn search_has_focus(window: &gtk4::Window, search_entry: &gtk4::SearchEntry) -> bool {
    use gtk4::prelude::*;
    if search_entry.has_focus() {
        return true;
    }
    GtkWindowExt::focus(window).is_some_and(|focused| {
        focused == *search_entry.upcast_ref::<gtk4::Widget>() || focused.is_ancestor(search_entry)
    })
}

#[cfg(feature = "gtk4-ui")]
fn button_has_focus(window: &gtk4::Window) -> bool {
    use gtk4::prelude::*;
    let mut current = GtkWindowExt::focus(window);
    while let Some(widget) = current {
        if widget.is::<gtk4::Button>() {
            return true;
        }
        current = widget.parent();
    }
    false
}

#[cfg(feature = "gtk4-ui")]
fn update_icon_widget(image: &gtk4::Image, icon: &str, fallback: &str, pixel_size: i32) {
    match resolve_icon_source(icon, fallback) {
        IconSource::FilePath(path) => image.set_from_file(Some(path)),
        IconSource::ThemeName(name) => image.set_icon_name(Some(&name)),
    }
    image.set_pixel_size(pixel_size);
}

#[cfg(feature = "gtk4-ui")]
fn create_error_banner(max_width_chars: i32) -> gtk4::Label {
    use gtk4::pango;
    use gtk4::prelude::*;

    let label = gtk4::Label::new(None);
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(max_width_chars);
    label.add_css_class("launcher-error");
    label.set_visible(false);
    label
}

#[cfg(feature = "gtk4-ui")]
fn show_error_banner(label: &gtk4::Label, message: &str) {
    use gtk4::prelude::*;

    let sanitized = truncate_entry_text(message, 120);
    label.set_text(&sanitized);
    label.set_visible(true);
}

#[cfg(feature = "gtk4-ui")]
fn clear_error_banner(label: &gtk4::Label) {
    use gtk4::prelude::*;

    if label.is_visible() {
        label.set_text("");
        label.set_visible(false);
    }
}

#[cfg(feature = "gtk4-ui")]
fn create_empty_placeholder(message: &str) -> gtk4::Label {
    use gtk4::prelude::*;

    let label = gtk4::Label::new(Some(message));
    label.set_halign(gtk4::Align::Center);
    label.set_valign(gtk4::Align::Center);
    label.add_css_class("launcher-empty");
    label
}

#[cfg(feature = "gtk4-ui")]
struct PooledEntryRow {
    row: gtk4::ListBoxRow,
    icon: gtk4::Image,
    title: gtk4::Label,
    subtitle: gtk4::Label,
    badge: Option<gtk4::Label>,
}

#[cfg(feature = "gtk4-ui")]
fn create_pooled_entry_row(
    with_badge: bool,
    title_max_chars: i32,
    subtitle_max_chars: i32,
) -> PooledEntryRow {
    use gtk4::pango;
    use gtk4::prelude::*;

    let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let icon = gtk4::Image::new();

    let text_col = gtk4::Box::new(gtk4::Orientation::Vertical, 2);
    text_col.set_hexpand(true);

    let title = gtk4::Label::new(None);
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(pango::EllipsizeMode::End);
    title.set_max_width_chars(title_max_chars);
    title.add_css_class("entry-title");
    text_col.append(&title);

    let subtitle = gtk4::Label::new(None);
    subtitle.set_xalign(0.0);
    subtitle.set_hexpand(true);
    subtitle.set_ellipsize(pango::EllipsizeMode::End);
    subtitle.set_max_width_chars(subtitle_max_chars);
    subtitle.add_css_class("entry-subtitle");
    subtitle.set_visible(false);
    text_col.append(&subtitle);

    row_box.append(&icon);
    row_box.append(&text_col);

    let badge = if with_badge {
        let badge_label = gtk4::Label::new(None);
        badge_label.add_css_class("spotlight-badge");
        badge_label.set_valign(gtk4::Align::Center);
        row_box.append(&badge_label);
        Some(badge_label)
    } else {
        None
    };

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&row_box));

    PooledEntryRow {
        row,
        icon,
        title,
        subtitle,
        badge,
    }
}

#[cfg(feature = "gtk4-ui")]
struct DmenuPooledRow {
    row: gtk4::ListBoxRow,
    label: gtk4::Label,
}

#[cfg(feature = "gtk4-ui")]
fn create_dmenu_pooled_row() -> DmenuPooledRow {
    use gtk4::pango;
    use gtk4::prelude::*;

    let label = gtk4::Label::new(None);
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(56);
    label.add_css_class("entry-title");

    let row = gtk4::ListBoxRow::new();
    row.set_child(Some(&label));

    DmenuPooledRow { row, label }
}

#[cfg(feature = "gtk4-ui")]
fn current_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(feature = "gtk4-ui")]
fn spotlight_frecency_key(item: &SpotlightItem) -> Option<String> {
    match item {
        SpotlightItem::App(entry) => Some(entry.id.clone()),
        SpotlightItem::Action(action) => Some(action.name.clone()),
        SpotlightItem::ShellCmd(_) | SpotlightItem::RunHint(_) => None,
    }
}

#[cfg(feature = "gtk4-ui")]
fn scroll_row_into_view(
    scrolled: &gtk4::ScrolledWindow,
    list_box: &gtk4::ListBox,
    row: &gtk4::ListBoxRow,
    index: usize,
    total_rows: usize,
) {
    use gtk4::prelude::*;

    let vadj = scrolled.vadjustment();
    let current = vadj.value();
    let page_size = vadj.page_size();
    let upper = vadj.upper();
    let (row_top, row_height) = match row.compute_bounds(list_box) {
        Some(bounds) if bounds.height() > 0.0 => {
            (f64::from(bounds.y()), f64::from(bounds.height()))
        }
        _ if total_rows > 0 => {
            let estimated_height = upper / total_rows as f64;
            let estimated_top = (index as f64 / total_rows as f64) * upper;
            (estimated_top, estimated_height)
        }
        _ => (0.0, 0.0),
    };
    let target = compute_scroll_value_for_row(current, page_size, upper, row_top, row_height);
    if (target - current).abs() > f64::EPSILON {
        vadj.set_value(target);
    }
}

/// Runs the GTK 4 + `gtk4-layer-shell` categorized App Menu, deferring `.desktop` entry loading
/// until after single-instance toggle-socket acquisition succeeds.
#[cfg(feature = "gtk4-ui")]
pub fn run_app_menu_with_loader<F>(
    config: LauncherConfig,
    slots: LoadedSlots,
    load_entries: F,
    toggle_socket: PathBuf,
    dry_run: bool,
) -> Result<(), LauncherError>
where
    F: FnOnce() -> Vec<DesktopEntry>,
{
    use std::cell::RefCell;
    use std::io;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use gtk4::prelude::*;
    use gtk4::{gdk, glib, pango};
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

    use crate::{acquire_or_toggle, SystemCommandLauncher};

    thread_local! {
        static ACTIVE_MENU_WINDOW: RefCell<Option<glib::WeakRef<gtk4::Window>>> = const { RefCell::new(None) };
    }

    fn close_active_window() {
        ACTIVE_MENU_WINDOW.with(|slot| {
            if let Some(window) = slot.borrow().as_ref().and_then(glib::WeakRef::upgrade) {
                window.close();
            }
        });
    }

    fn clear_active_window() {
        ACTIVE_MENU_WINDOW.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }

    let toggle_requested = Arc::new(AtomicBool::new(false));
    let toggle_flag = Arc::clone(&toggle_requested);
    let Some(toggle_guard) = acquire_or_toggle(&toggle_socket, move || {
        toggle_flag.store(true, Ordering::SeqCst);
        glib::MainContext::default().invoke(close_active_window);
    })?
    else {
        return Ok(());
    };

    let entries = load_entries();

    gtk4::init().map_err(|err| LauncherError::Io(io::Error::other(err.to_string())))?;

    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }

    let provider = gtk4::CssProvider::new();
    provider.load_from_data(LAUNCHER_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let width = config.menu_width_px.max(MIN_MENU_WIDTH_PX);
    let height = config.menu_height_px.max(MIN_MENU_HEIGHT_PX);

    let window = gtk4::Window::builder()
        .title("Applications")
        .decorated(false)
        .resizable(false)
        .default_width(width)
        .default_height(height)
        .build();

    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some(APP_MENU_NAMESPACE));
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, true);
    window.set_margin(Edge::Top, 4);
    window.set_margin(Edge::Left, 4);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    // Top-down container tree:
    // Root Box(Vertical) -> Header (SearchEntry) -> Error Banner -> Separator -> Body Box(Horizontal) -> Footer Box(Horizontal)
    let root = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(0)
        .build();
    root.add_css_class("launcher-frame");

    let header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(8)
        .margin_end(8)
        .build();
    let search_entry = gtk4::SearchEntry::new();
    search_entry.set_hexpand(true);
    search_entry.set_placeholder_text(Some("Search applications..."));
    search_entry.add_css_class("launcher-search");
    header.append(&search_entry);

    let error_banner = create_error_banner(56);
    error_banner.set_margin_start(8);
    error_banner.set_margin_end(8);
    error_banner.set_margin_bottom(6);

    let body = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .vexpand(true)
        .build();

    let sidebar = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(3)
        .width_request(198)
        .build();
    sidebar.add_css_class("category-sidebar");

    let list_box = gtk4::ListBox::new();
    list_box.set_selection_mode(gtk4::SelectionMode::Single);
    list_box.add_css_class("launcher-list");
    let empty_placeholder = create_empty_placeholder("No matching applications");
    list_box.set_placeholder(Some(&empty_placeholder));

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .child(&list_box)
        .build();

    body.append(&sidebar);
    body.append(&scrolled);

    let footer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .build();
    footer.add_css_class("launcher-footer");

    root.append(&header);
    root.append(&error_banner);
    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    root.append(&body);
    root.append(&footer);
    window.set_child(Some(&root));

    let state = Rc::new(RefCell::new(AppMenuState::new(entries)));
    let pinned_ids = Rc::new(config.pinned_ids.clone());
    let slots_rc = Rc::new(slots);
    let selected_plan: Rc<RefCell<Option<LaunchPlan>>> = Rc::new(RefCell::new(None));
    let category_buttons: Rc<RefCell<Vec<(Category, gtk4::Button)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let row_pool: Rc<RefCell<Vec<PooledEntryRow>>> = Rc::new(RefCell::new(Vec::new()));

    let populate_list = {
        let state = Rc::clone(&state);
        let pinned_ids = Rc::clone(&pinned_ids);
        let list_box = list_box.clone();
        let category_buttons = Rc::clone(&category_buttons);
        let row_pool = Rc::clone(&row_pool);
        Rc::new(move || {
            let select_idx = {
                let st = state.borrow();
                for (cat, btn) in category_buttons.borrow().iter() {
                    if *cat == st.category() {
                        btn.add_css_class("active");
                    } else {
                        btn.remove_css_class("active");
                    }
                }
                let filtered = st.filtered_entries(&pinned_ids);
                let mut pool = row_pool.borrow_mut();
                for (idx, entry) in filtered.iter().enumerate() {
                    if idx == pool.len() {
                        let pooled = create_pooled_entry_row(false, 38, 46);
                        list_box.append(&pooled.row);
                        pool.push(pooled);
                    }
                    let pooled = &pool[idx];
                    update_icon_widget(&pooled.icon, &entry.icon, "application-x-executable", 24);
                    pooled.title.set_text(&truncate_entry_text(&entry.name, 42));
                    if entry.comment.is_empty() {
                        pooled.subtitle.set_text("");
                        pooled.subtitle.set_visible(false);
                    } else {
                        pooled
                            .subtitle
                            .set_text(&truncate_entry_text(&entry.comment, 52));
                        pooled.subtitle.set_visible(true);
                    }
                    pooled.row.set_visible(true);
                }
                for pooled in pool.iter().skip(filtered.len()) {
                    pooled.row.set_visible(false);
                }
                if filtered.is_empty() {
                    None
                } else {
                    Some(st.selected_index().min(filtered.len() - 1))
                }
            };
            if let Some(idx) = select_idx {
                let pool = row_pool.borrow();
                if let Some(pooled) = pool.get(idx) {
                    list_box.select_row(Some(&pooled.row));
                }
            } else {
                list_box.unselect_all();
            }
        })
    };

    for &category in Category::SIDEBAR_ORDER {
        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let icon = gtk4::Image::from_icon_name(category.icon_name());
        icon.set_pixel_size(16);
        let label = gtk4::Label::new(Some(category.label()));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_max_width_chars(18);
        row.append(&icon);
        row.append(&label);

        let button = gtk4::Button::builder().has_frame(false).build();
        button.add_css_class("category-button");
        button.set_child(Some(&row));

        let state_ref = Rc::clone(&state);
        let populate_ref = Rc::clone(&populate_list);
        let error_ref = error_banner.clone();
        button.connect_clicked(move |_| {
            clear_error_banner(&error_ref);
            state_ref.borrow_mut().set_category(category);
            populate_ref();
        });

        sidebar.append(&button);
        category_buttons.borrow_mut().push((category, button));
    }

    // Footer quick buttons: Settings (tycho-control gui), Terminal, Power Menu
    let footer_actions: [(&str, &str, LaunchPlan); 3] = [
        (
            "Settings",
            "preferences-system-symbolic",
            slot_launch_plan(&slots_rc, "control", "tycho-control", &["gui"]),
        ),
        (
            "Terminal",
            "utilities-terminal-symbolic",
            slot_launch_plan(&slots_rc, "terminal", "rio", &[]),
        ),
        (
            "Power",
            "system-shutdown-symbolic",
            slot_launch_plan(&slots_rc, "power_menu", "tycho-power-session", &[]),
        ),
    ];

    for (label_text, icon_name, plan) in footer_actions {
        let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        let icon = gtk4::Image::from_icon_name(icon_name);
        icon.set_pixel_size(14);
        let label = gtk4::Label::new(Some(label_text));
        content.append(&icon);
        content.append(&label);

        let button = gtk4::Button::builder().has_frame(false).build();
        button.add_css_class("footer-button");
        button.set_child(Some(&content));

        let selected_ref = Rc::clone(&selected_plan);
        let window_weak = window.downgrade();
        button.connect_clicked(move |_| {
            if selected_ref.borrow().is_none() {
                *selected_ref.borrow_mut() = Some(plan.clone());
            }
            if let Some(win) = window_weak.upgrade() {
                win.close();
            }
        });
        footer.append(&button);
    }

    {
        let state_ref = Rc::clone(&state);
        let populate_ref = Rc::clone(&populate_list);
        let error_ref = error_banner.clone();
        search_entry.connect_search_changed(move |entry| {
            clear_error_banner(&error_ref);
            state_ref.borrow_mut().set_query(entry.text().as_str());
            populate_ref();
        });
    }

    {
        let state_ref = Rc::clone(&state);
        let pinned_ref = Rc::clone(&pinned_ids);
        let slots_ref = Rc::clone(&slots_rc);
        let selected_ref = Rc::clone(&selected_plan);
        let error_ref = error_banner.clone();
        let window_weak = window.downgrade();
        list_box.connect_row_activated(move |_, row| {
            let idx = row.index();
            if idx < 0 {
                return;
            }
            let st = state_ref.borrow();
            let filtered = st.filtered_entries(&pinned_ref);
            if let Some(entry) = filtered.get(idx as usize) {
                match build_desktop_launch_plan(entry, &slots_ref) {
                    Ok(plan) => {
                        if selected_ref.borrow().is_none() {
                            *selected_ref.borrow_mut() = Some(plan);
                        }
                        if let Some(win) = window_weak.upgrade() {
                            win.close();
                        }
                    }
                    Err(err) => {
                        show_error_banner(
                            &error_ref,
                            &format!("Failed to launch {}: {err}", entry.name),
                        );
                    }
                }
            }
        });
    }

    {
        let state_ref = Rc::clone(&state);
        let pinned_ref = Rc::clone(&pinned_ids);
        let error_ref = error_banner.clone();
        list_box.connect_row_selected(move |_, row| {
            clear_error_banner(&error_ref);
            if let Some(row) = row {
                let idx = row.index();
                if idx >= 0 {
                    state_ref
                        .borrow_mut()
                        .set_selected_index(idx as usize, &pinned_ref);
                }
            }
        });
    }

    let key_controller = gtk4::EventControllerKey::new();
    key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let window_weak = window.downgrade();
        let search_ref = search_entry.clone();
        let list_ref = list_box.clone();
        let scrolled_ref = scrolled.clone();
        let state_ref = Rc::clone(&state);
        let pinned_ref = Rc::clone(&pinned_ids);
        let slots_ref = Rc::clone(&slots_rc);
        let selected_ref = Rc::clone(&selected_plan);
        let error_ref = error_banner.clone();
        key_controller.connect_key_pressed(move |_, key, _, modifier| {
            let Some(win) = window_weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let focused = search_has_focus(&win, &search_ref);
            let button_focused = button_has_focus(&win);
            let mapped = map_gdk_key(key, modifier);
            match handle_app_menu_key(mapped, focused, button_focused) {
                LauncherDisposition::Close => {
                    win.close();
                    glib::Propagation::Stop
                }
                LauncherDisposition::FocusSearch => {
                    search_ref.grab_focus();
                    glib::Propagation::Stop
                }
                LauncherDisposition::MoveNext => {
                    clear_error_banner(&error_ref);
                    state_ref.borrow_mut().move_selection(1, &pinned_ref);
                    let (idx, total_rows) = {
                        let st = state_ref.borrow();
                        (st.selected_index(), st.filtered_entries(&pinned_ref).len())
                    };
                    if total_rows > 0 {
                        if let Some(row) = list_ref.row_at_index(idx as i32) {
                            list_ref.select_row(Some(&row));
                            scroll_row_into_view(&scrolled_ref, &list_ref, &row, idx, total_rows);
                        }
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::MovePrev => {
                    clear_error_banner(&error_ref);
                    state_ref.borrow_mut().move_selection(-1, &pinned_ref);
                    let (idx, total_rows) = {
                        let st = state_ref.borrow();
                        (st.selected_index(), st.filtered_entries(&pinned_ref).len())
                    };
                    if total_rows > 0 {
                        if let Some(row) = list_ref.row_at_index(idx as i32) {
                            list_ref.select_row(Some(&row));
                            scroll_row_into_view(&scrolled_ref, &list_ref, &row, idx, total_rows);
                        }
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::ActivateSelected => {
                    let st = state_ref.borrow();
                    if let Some(entry) = st.selected_entry(&pinned_ref) {
                        match build_desktop_launch_plan(entry, &slots_ref) {
                            Ok(plan) => {
                                if selected_ref.borrow().is_none() {
                                    *selected_ref.borrow_mut() = Some(plan);
                                }
                                win.close();
                            }
                            Err(err) => {
                                show_error_banner(
                                    &error_ref,
                                    &format!("Failed to launch {}: {err}", entry.name),
                                );
                            }
                        }
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::PassThrough => glib::Propagation::Proceed,
            }
        });
    }
    window.add_controller(key_controller);

    let opened_at = Instant::now();
    window.connect_is_active_notify(move |win| {
        if !win.is_active() && should_close_on_focus_loss(opened_at.elapsed()) {
            win.close();
        }
    });

    let main_loop = glib::MainLoop::new(None, false);
    let loop_for_close = main_loop.clone();
    window.connect_close_request(move |_| {
        clear_active_window();
        if loop_for_close.is_running() {
            loop_for_close.quit();
        }
        glib::Propagation::Proceed
    });

    let loop_for_destroy = main_loop.clone();
    window.connect_destroy(move |_| {
        clear_active_window();
        if loop_for_destroy.is_running() {
            loop_for_destroy.quit();
        }
    });

    ACTIVE_MENU_WINDOW.with(|slot| {
        *slot.borrow_mut() = Some(window.downgrade());
    });

    populate_list();
    window.present();
    search_entry.grab_focus();

    if toggle_requested.load(Ordering::SeqCst) {
        window.close();
    } else {
        main_loop.run();
    }

    clear_active_window();
    drop(window);
    while glib::MainContext::default().iteration(false) {}
    if let Some(display) = gdk::Display::default() {
        display.sync();
    }
    drop(toggle_guard);

    let plan = selected_plan.borrow_mut().take();
    if dry_run {
        run_deferred_selection(plan, &DryRunCommandLauncher)
    } else {
        run_deferred_selection(plan, &SystemCommandLauncher)
    }
}

/// Stub when compiled without the `gtk4-ui` feature.
#[cfg(not(feature = "gtk4-ui"))]
pub fn run_app_menu_with_loader<F>(
    _config: LauncherConfig,
    _slots: LoadedSlots,
    _load_entries: F,
    _toggle_socket: PathBuf,
    _dry_run: bool,
) -> Result<(), LauncherError>
where
    F: FnOnce() -> Vec<DesktopEntry>,
{
    Err(LauncherError::Validation(
        "gtk4-ui feature is disabled".to_owned(),
    ))
}

/// Runs the GTK 4 + `gtk4-layer-shell` categorized App Menu.
pub fn run_app_menu(
    config: LauncherConfig,
    slots: LoadedSlots,
    entries: Vec<DesktopEntry>,
    toggle_socket: PathBuf,
    dry_run: bool,
) -> Result<(), LauncherError> {
    run_app_menu_with_loader(config, slots, move || entries, toggle_socket, dry_run)
}

/// Runs the GTK 4 + `gtk4-layer-shell` Spotlight launcher, deferring `.desktop` entry loading
/// until after single-instance toggle-socket acquisition succeeds.
#[cfg(feature = "gtk4-ui")]
pub fn run_spotlight_with_loader<F>(
    config: LauncherConfig,
    slots: LoadedSlots,
    load_entries: F,
    toggle_socket: PathBuf,
    dry_run: bool,
) -> Result<(), LauncherError>
where
    F: FnOnce() -> Vec<DesktopEntry>,
{
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use gtk4::prelude::*;
    use gtk4::{gdk, glib};
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

    use crate::spotlight::{builtin_actions, search_spotlight_with_frecency};
    use crate::{acquire_or_toggle, SystemCommandLauncher};

    thread_local! {
        static ACTIVE_SPOTLIGHT_WINDOW: RefCell<Option<glib::WeakRef<gtk4::Window>>> = const { RefCell::new(None) };
    }

    fn close_active_window() {
        ACTIVE_SPOTLIGHT_WINDOW.with(|slot| {
            if let Some(window) = slot.borrow().as_ref().and_then(glib::WeakRef::upgrade) {
                window.close();
            }
        });
    }

    fn clear_active_window() {
        ACTIVE_SPOTLIGHT_WINDOW.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }

    let toggle_requested = Arc::new(AtomicBool::new(false));
    let toggle_flag = Arc::clone(&toggle_requested);
    let Some(toggle_guard) = acquire_or_toggle(&toggle_socket, move || {
        toggle_flag.store(true, Ordering::SeqCst);
        glib::MainContext::default().invoke(close_active_window);
    })?
    else {
        return Ok(());
    };

    let entries = load_entries();
    let frecency_path = FrecencyStore::default_frecency_path();
    let frecency = Rc::new(RefCell::new(
        frecency_path
            .as_deref()
            .map(FrecencyStore::load_from_path)
            .unwrap_or_default(),
    ));

    gtk4::init().map_err(|err| LauncherError::Io(io::Error::other(err.to_string())))?;

    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }

    let provider = gtk4::CssProvider::new();
    provider.load_from_data(LAUNCHER_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let width = config.spotlight_width_px.max(MIN_SPOTLIGHT_WIDTH_PX);

    let window = gtk4::Window::builder()
        .title("Spotlight")
        .decorated(false)
        .resizable(false)
        .default_width(width)
        .build();

    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some(SPOTLIGHT_NAMESPACE));
    window.set_anchor(Edge::Top, true);
    window.set_margin(Edge::Top, 96);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    let root = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(6)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(10)
        .margin_end(10)
        .width_request(width)
        .build();
    root.add_css_class("spotlight-frame");

    let search_entry = gtk4::SearchEntry::new();
    search_entry.set_hexpand(true);
    search_entry.set_placeholder_text(Some("Search apps, actions, or `> command`..."));
    search_entry.add_css_class("launcher-search");

    let error_banner = create_error_banner(58);

    let list_box = gtk4::ListBox::new();
    list_box.set_selection_mode(gtk4::SelectionMode::Single);
    list_box.add_css_class("launcher-list");
    let empty_placeholder = create_empty_placeholder("No matching results");
    list_box.set_placeholder(Some(&empty_placeholder));

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .max_content_height(config.spotlight_max_height_px)
        .propagate_natural_height(true)
        .hexpand(true)
        .child(&list_box)
        .build();

    root.append(&search_entry);
    root.append(&error_banner);
    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    root.append(&scrolled);
    window.set_child(Some(&root));

    let apps_rc = Rc::new(entries);
    let slots_rc = Rc::new(slots);
    let actions_rc = Rc::new(builtin_actions(&slots_rc));
    let pinned_rc = Rc::new(config.pinned_ids.clone());
    let max_results = config.max_spotlight_results;
    let current_items: Rc<RefCell<Vec<SpotlightItem>>> = Rc::new(RefCell::new(Vec::new()));
    let selected_idx: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let selected_plan: Rc<RefCell<Option<LaunchPlan>>> = Rc::new(RefCell::new(None));
    let selected_frecency_key: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let row_pool: Rc<RefCell<Vec<PooledEntryRow>>> = Rc::new(RefCell::new(Vec::new()));

    let populate_results = {
        let apps_rc = Rc::clone(&apps_rc);
        let actions_rc = Rc::clone(&actions_rc);
        let pinned_rc = Rc::clone(&pinned_rc);
        let frecency_ref = Rc::clone(&frecency);
        let current_items = Rc::clone(&current_items);
        let selected_idx = Rc::clone(&selected_idx);
        let list_box = list_box.clone();
        let row_pool = Rc::clone(&row_pool);
        Rc::new(move |query: &str| {
            let results = search_spotlight_with_frecency(
                &apps_rc,
                &actions_rc,
                &pinned_rc,
                &frecency_ref.borrow(),
                current_epoch_secs(),
                query,
                max_results,
            );
            {
                let mut pool = row_pool.borrow_mut();
                for (idx, item) in results.iter().enumerate() {
                    if idx == pool.len() {
                        let pooled = create_pooled_entry_row(true, 40, 48);
                        list_box.append(&pooled.row);
                        pool.push(pooled);
                    }
                    let pooled = &pool[idx];
                    update_icon_widget(&pooled.icon, item.icon(), "application-x-executable", 22);
                    pooled
                        .title
                        .set_text(&truncate_entry_text(item.title(), 44));
                    if item.subtitle().is_empty() {
                        pooled.subtitle.set_text("");
                        pooled.subtitle.set_visible(false);
                    } else {
                        pooled
                            .subtitle
                            .set_text(&truncate_entry_text(item.subtitle(), 54));
                        pooled.subtitle.set_visible(true);
                    }
                    if let Some(ref badge) = pooled.badge {
                        badge.set_text(item.kind().badge());
                    }
                    pooled.row.set_visible(true);
                }
                for pooled in pool.iter().skip(results.len()) {
                    pooled.row.set_visible(false);
                }
            }
            let has_items = !results.is_empty();
            *current_items.borrow_mut() = results;
            selected_idx.set(0);
            if has_items {
                let pool = row_pool.borrow();
                if let Some(pooled) = pool.first() {
                    list_box.select_row(Some(&pooled.row));
                }
            } else {
                list_box.unselect_all();
            }
        })
    };

    {
        let populate_ref = Rc::clone(&populate_results);
        let error_ref = error_banner.clone();
        search_entry.connect_search_changed(move |entry| {
            clear_error_banner(&error_ref);
            populate_ref(entry.text().as_str());
        });
    }

    {
        let items_ref = Rc::clone(&current_items);
        let slots_ref = Rc::clone(&slots_rc);
        let selected_ref = Rc::clone(&selected_plan);
        let frecency_key_ref = Rc::clone(&selected_frecency_key);
        let error_ref = error_banner.clone();
        let window_weak = window.downgrade();
        list_box.connect_row_activated(move |_, row| {
            let idx = row.index();
            if idx < 0 {
                return;
            }
            if let Some(item) = items_ref.borrow().get(idx as usize) {
                if matches!(item, SpotlightItem::RunHint(_)) {
                    show_error_banner(&error_ref, item.subtitle());
                    return;
                }
                match build_spotlight_launch_plan(item, &slots_ref) {
                    Ok(plan) => {
                        if selected_ref.borrow().is_none() {
                            *selected_ref.borrow_mut() = Some(plan);
                            *frecency_key_ref.borrow_mut() = spotlight_frecency_key(item);
                        }
                        if let Some(win) = window_weak.upgrade() {
                            win.close();
                        }
                    }
                    Err(err) => {
                        show_error_banner(
                            &error_ref,
                            &format!("Failed to launch {}: {err}", item.title()),
                        );
                    }
                }
            }
        });
    }

    {
        let items_ref = Rc::clone(&current_items);
        let idx_ref = Rc::clone(&selected_idx);
        let error_ref = error_banner.clone();
        list_box.connect_row_selected(move |_, row| {
            clear_error_banner(&error_ref);
            if let Some(row) = row {
                let idx = row.index();
                if idx >= 0 {
                    let len = items_ref.borrow().len();
                    if len > 0 {
                        idx_ref.set((idx as usize).min(len - 1));
                    } else {
                        idx_ref.set(0);
                    }
                }
            }
        });
    }

    let key_controller = gtk4::EventControllerKey::new();
    key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let window_weak = window.downgrade();
        let search_ref = search_entry.clone();
        let list_ref = list_box.clone();
        let scrolled_ref = scrolled.clone();
        let items_ref = Rc::clone(&current_items);
        let idx_ref = Rc::clone(&selected_idx);
        let slots_ref = Rc::clone(&slots_rc);
        let selected_ref = Rc::clone(&selected_plan);
        let frecency_key_ref = Rc::clone(&selected_frecency_key);
        let error_ref = error_banner.clone();
        key_controller.connect_key_pressed(move |_, key, _, modifier| {
            let Some(win) = window_weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let focused = search_has_focus(&win, &search_ref);
            let mapped = map_gdk_key(key, modifier);
            match handle_launcher_key(mapped, focused) {
                LauncherDisposition::Close => {
                    win.close();
                    glib::Propagation::Stop
                }
                LauncherDisposition::FocusSearch => {
                    search_ref.grab_focus();
                    glib::Propagation::Stop
                }
                LauncherDisposition::MoveNext => {
                    clear_error_banner(&error_ref);
                    let len = items_ref.borrow().len();
                    if len > 0 {
                        let next = (idx_ref.get() + 1) % len;
                        idx_ref.set(next);
                        if let Some(row) = list_ref.row_at_index(next as i32) {
                            list_ref.select_row(Some(&row));
                            scroll_row_into_view(&scrolled_ref, &list_ref, &row, next, len);
                        }
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::MovePrev => {
                    clear_error_banner(&error_ref);
                    let len = items_ref.borrow().len();
                    if len > 0 {
                        let current = idx_ref.get().min(len - 1);
                        let prev = if current == 0 { len - 1 } else { current - 1 };
                        idx_ref.set(prev);
                        if let Some(row) = list_ref.row_at_index(prev as i32) {
                            list_ref.select_row(Some(&row));
                            scroll_row_into_view(&scrolled_ref, &list_ref, &row, prev, len);
                        }
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::ActivateSelected => {
                    let items = items_ref.borrow();
                    let idx = idx_ref.get();
                    if let Some(item) = items.get(idx).or_else(|| items.first()) {
                        if matches!(item, SpotlightItem::RunHint(_)) {
                            show_error_banner(&error_ref, item.subtitle());
                            return glib::Propagation::Stop;
                        }
                        match build_spotlight_launch_plan(item, &slots_ref) {
                            Ok(plan) => {
                                if selected_ref.borrow().is_none() {
                                    *selected_ref.borrow_mut() = Some(plan);
                                    *frecency_key_ref.borrow_mut() = spotlight_frecency_key(item);
                                }
                                win.close();
                            }
                            Err(err) => {
                                show_error_banner(
                                    &error_ref,
                                    &format!("Failed to launch {}: {err}", item.title()),
                                );
                            }
                        }
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::PassThrough => glib::Propagation::Proceed,
            }
        });
    }
    window.add_controller(key_controller);

    let opened_at = Instant::now();
    window.connect_is_active_notify(move |win| {
        if !win.is_active() && should_close_on_focus_loss(opened_at.elapsed()) {
            win.close();
        }
    });

    let main_loop = glib::MainLoop::new(None, false);
    let loop_for_close = main_loop.clone();
    window.connect_close_request(move |_| {
        clear_active_window();
        if loop_for_close.is_running() {
            loop_for_close.quit();
        }
        glib::Propagation::Proceed
    });

    let loop_for_destroy = main_loop.clone();
    window.connect_destroy(move |_| {
        clear_active_window();
        if loop_for_destroy.is_running() {
            loop_for_destroy.quit();
        }
    });

    ACTIVE_SPOTLIGHT_WINDOW.with(|slot| {
        *slot.borrow_mut() = Some(window.downgrade());
    });

    populate_results("");
    window.present();
    search_entry.grab_focus();

    if toggle_requested.load(Ordering::SeqCst) {
        window.close();
    } else {
        main_loop.run();
    }

    clear_active_window();
    drop(window);
    while glib::MainContext::default().iteration(false) {}
    if let Some(display) = gdk::Display::default() {
        display.sync();
    }
    drop(toggle_guard);

    let plan = selected_plan.borrow_mut().take();
    let launch_result = if dry_run {
        run_deferred_selection(plan, &DryRunCommandLauncher)
    } else {
        run_deferred_selection(plan, &SystemCommandLauncher)
    };
    if launch_result.is_ok() && !dry_run {
        if let Some(key) = selected_frecency_key.borrow_mut().take() {
            if let Some(path) = frecency_path.as_deref() {
                let mut store = frecency.borrow_mut();
                store.record_launch(&key, current_epoch_secs());
                let _ = store.save_atomic(path);
            }
        }
    }
    launch_result
}

/// Stub when compiled without the `gtk4-ui` feature.
#[cfg(not(feature = "gtk4-ui"))]
pub fn run_spotlight_with_loader<F>(
    _config: LauncherConfig,
    _slots: LoadedSlots,
    _load_entries: F,
    _toggle_socket: PathBuf,
    _dry_run: bool,
) -> Result<(), LauncherError>
where
    F: FnOnce() -> Vec<DesktopEntry>,
{
    Err(LauncherError::Validation(
        "gtk4-ui feature is disabled".to_owned(),
    ))
}

/// Runs the GTK 4 + `gtk4-layer-shell` Spotlight launcher.
pub fn run_spotlight(
    config: LauncherConfig,
    slots: LoadedSlots,
    entries: Vec<DesktopEntry>,
    toggle_socket: PathBuf,
    dry_run: bool,
) -> Result<(), LauncherError> {
    run_spotlight_with_loader(config, slots, move || entries, toggle_socket, dry_run)
}

/// Runs the GTK 4 + `gtk4-layer-shell` Dmenu stdin/stdout picker.
#[cfg(feature = "gtk4-ui")]
pub fn run_dmenu(
    config: LauncherConfig,
    items: Vec<String>,
    prompt: Option<String>,
    toggle_socket: PathBuf,
    _dry_run: bool,
) -> Result<Option<String>, LauncherError> {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use gtk4::prelude::*;
    use gtk4::{gdk, glib, pango};
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

    use crate::{acquire_or_toggle, filter_dmenu_items};

    thread_local! {
        static ACTIVE_DMENU_WINDOW: RefCell<Option<glib::WeakRef<gtk4::Window>>> = const { RefCell::new(None) };
    }

    fn close_active_window() {
        ACTIVE_DMENU_WINDOW.with(|slot| {
            if let Some(window) = slot.borrow().as_ref().and_then(glib::WeakRef::upgrade) {
                window.close();
            }
        });
    }

    fn clear_active_window() {
        ACTIVE_DMENU_WINDOW.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }

    let toggle_requested = Arc::new(AtomicBool::new(false));
    let toggle_flag = Arc::clone(&toggle_requested);
    let Some(toggle_guard) = acquire_or_toggle(&toggle_socket, move || {
        toggle_flag.store(true, Ordering::SeqCst);
        glib::MainContext::default().invoke(close_active_window);
    })?
    else {
        return Ok(None);
    };

    gtk4::init().map_err(|err| LauncherError::Io(io::Error::other(err.to_string())))?;

    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }

    let provider = gtk4::CssProvider::new();
    provider.load_from_data(LAUNCHER_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let width = config.spotlight_width_px.max(MIN_SPOTLIGHT_WIDTH_PX);

    let window = gtk4::Window::builder()
        .title("Select")
        .decorated(false)
        .resizable(false)
        .default_width(width)
        .build();

    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some(DMENU_NAMESPACE));
    window.set_anchor(Edge::Top, true);
    window.set_margin(Edge::Top, 96);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    let root = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(6)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(10)
        .margin_end(10)
        .width_request(width)
        .build();
    root.add_css_class("spotlight-frame");

    let header = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .build();

    if let Some(ref prompt_text) = prompt {
        let trimmed = prompt_text.trim();
        if !trimmed.is_empty() {
            let prompt_label = gtk4::Label::new(Some(&truncate_entry_text(trimmed, 24)));
            prompt_label.set_ellipsize(pango::EllipsizeMode::End);
            prompt_label.set_max_width_chars(24);
            prompt_label.add_css_class("dmenu-prompt");
            header.append(&prompt_label);
        }
    }

    let search_entry = gtk4::SearchEntry::new();
    search_entry.set_hexpand(true);
    let placeholder = prompt
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or("Filter items...");
    search_entry.set_placeholder_text(Some(placeholder));
    search_entry.add_css_class("launcher-search");
    header.append(&search_entry);

    let list_box = gtk4::ListBox::new();
    list_box.set_selection_mode(gtk4::SelectionMode::Single);
    list_box.add_css_class("launcher-list");
    let empty_placeholder = create_empty_placeholder("No matching items");
    list_box.set_placeholder(Some(&empty_placeholder));

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .max_content_height(config.spotlight_max_height_px)
        .propagate_natural_height(true)
        .hexpand(true)
        .child(&list_box)
        .build();

    root.append(&header);
    root.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
    root.append(&scrolled);
    window.set_child(Some(&root));

    let items_rc = Rc::new(items);
    let current_items: Rc<RefCell<Vec<(usize, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let selected_idx: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let selected_line: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let row_pool: Rc<RefCell<Vec<DmenuPooledRow>>> = Rc::new(RefCell::new(Vec::new()));

    let populate_results = {
        let items_rc = Rc::clone(&items_rc);
        let current_items = Rc::clone(&current_items);
        let selected_idx = Rc::clone(&selected_idx);
        let list_box = list_box.clone();
        let row_pool = Rc::clone(&row_pool);
        Rc::new(move |query: &str| {
            let results = filter_dmenu_items(&items_rc, query);
            {
                let mut pool = row_pool.borrow_mut();
                for (idx, (_, line)) in results.iter().enumerate() {
                    if idx == pool.len() {
                        let pooled = create_dmenu_pooled_row();
                        list_box.append(&pooled.row);
                        pool.push(pooled);
                    }
                    let pooled = &pool[idx];
                    pooled.label.set_text(&truncate_entry_text(line, 64));
                    pooled.row.set_visible(true);
                }
                for pooled in pool.iter().skip(results.len()) {
                    pooled.row.set_visible(false);
                }
            }
            let has_items = !results.is_empty();
            *current_items.borrow_mut() = results;
            selected_idx.set(0);
            if has_items {
                let pool = row_pool.borrow();
                if let Some(pooled) = pool.first() {
                    list_box.select_row(Some(&pooled.row));
                }
            } else {
                list_box.unselect_all();
            }
        })
    };

    {
        let populate_ref = Rc::clone(&populate_results);
        search_entry.connect_search_changed(move |entry| {
            populate_ref(entry.text().as_str());
        });
    }

    {
        let items_ref = Rc::clone(&current_items);
        let selected_ref = Rc::clone(&selected_line);
        let window_weak = window.downgrade();
        list_box.connect_row_activated(move |_, row| {
            let idx = row.index();
            if idx < 0 {
                return;
            }
            if let Some((_, line)) = items_ref.borrow().get(idx as usize) {
                if selected_ref.borrow().is_none() {
                    *selected_ref.borrow_mut() = Some(line.clone());
                }
                if let Some(win) = window_weak.upgrade() {
                    win.close();
                }
            }
        });
    }

    {
        let items_ref = Rc::clone(&current_items);
        let idx_ref = Rc::clone(&selected_idx);
        list_box.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                let idx = row.index();
                if idx >= 0 {
                    let len = items_ref.borrow().len();
                    if len > 0 {
                        idx_ref.set((idx as usize).min(len - 1));
                    } else {
                        idx_ref.set(0);
                    }
                }
            }
        });
    }

    let key_controller = gtk4::EventControllerKey::new();
    key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
    {
        let window_weak = window.downgrade();
        let search_ref = search_entry.clone();
        let list_ref = list_box.clone();
        let scrolled_ref = scrolled.clone();
        let items_ref = Rc::clone(&current_items);
        let idx_ref = Rc::clone(&selected_idx);
        let selected_ref = Rc::clone(&selected_line);
        key_controller.connect_key_pressed(move |_, key, _, modifier| {
            let Some(win) = window_weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let focused = search_has_focus(&win, &search_ref);
            let mapped = map_gdk_key(key, modifier);
            match handle_launcher_key(mapped, focused) {
                LauncherDisposition::Close => {
                    win.close();
                    glib::Propagation::Stop
                }
                LauncherDisposition::FocusSearch => {
                    search_ref.grab_focus();
                    glib::Propagation::Stop
                }
                LauncherDisposition::MoveNext => {
                    let len = items_ref.borrow().len();
                    if len > 0 {
                        let next = (idx_ref.get() + 1) % len;
                        idx_ref.set(next);
                        if let Some(row) = list_ref.row_at_index(next as i32) {
                            list_ref.select_row(Some(&row));
                            scroll_row_into_view(&scrolled_ref, &list_ref, &row, next, len);
                        }
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::MovePrev => {
                    let len = items_ref.borrow().len();
                    if len > 0 {
                        let current = idx_ref.get().min(len - 1);
                        let prev = if current == 0 { len - 1 } else { current - 1 };
                        idx_ref.set(prev);
                        if let Some(row) = list_ref.row_at_index(prev as i32) {
                            list_ref.select_row(Some(&row));
                            scroll_row_into_view(&scrolled_ref, &list_ref, &row, prev, len);
                        }
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::ActivateSelected => {
                    let items = items_ref.borrow();
                    let idx = idx_ref.get();
                    if let Some((_, line)) = items.get(idx).or_else(|| items.first()) {
                        if selected_ref.borrow().is_none() {
                            *selected_ref.borrow_mut() = Some(line.clone());
                        }
                        win.close();
                    }
                    glib::Propagation::Stop
                }
                LauncherDisposition::PassThrough => glib::Propagation::Proceed,
            }
        });
    }
    window.add_controller(key_controller);

    let opened_at = Instant::now();
    window.connect_is_active_notify(move |win| {
        if !win.is_active() && should_close_on_focus_loss(opened_at.elapsed()) {
            win.close();
        }
    });

    let main_loop = glib::MainLoop::new(None, false);
    let loop_for_close = main_loop.clone();
    window.connect_close_request(move |_| {
        clear_active_window();
        if loop_for_close.is_running() {
            loop_for_close.quit();
        }
        glib::Propagation::Proceed
    });

    let loop_for_destroy = main_loop.clone();
    window.connect_destroy(move |_| {
        clear_active_window();
        if loop_for_destroy.is_running() {
            loop_for_destroy.quit();
        }
    });

    ACTIVE_DMENU_WINDOW.with(|slot| {
        *slot.borrow_mut() = Some(window.downgrade());
    });

    populate_results("");
    window.present();
    search_entry.grab_focus();

    if toggle_requested.load(Ordering::SeqCst) {
        window.close();
    } else {
        main_loop.run();
    }

    clear_active_window();
    drop(window);
    while glib::MainContext::default().iteration(false) {}
    if let Some(display) = gdk::Display::default() {
        display.sync();
    }
    drop(toggle_guard);

    let result = selected_line.borrow_mut().take();
    Ok(result)
}

/// Stub when compiled without the `gtk4-ui` feature.
#[cfg(not(feature = "gtk4-ui"))]
pub fn run_dmenu(
    _config: LauncherConfig,
    _items: Vec<String>,
    _prompt: Option<String>,
    _toggle_socket: PathBuf,
    _dry_run: bool,
) -> Result<Option<String>, LauncherError> {
    Err(LauncherError::Validation(
        "gtk4-ui feature is disabled".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn sample_entry(id: &str, name: &str, comment: &str, categories: &[&str]) -> DesktopEntry {
        DesktopEntry {
            id: id.to_owned(),
            path: PathBuf::from(format!("/usr/share/applications/{id}")),
            name: name.to_owned(),
            comment: comment.to_owned(),
            icon: "application-x-executable".to_owned(),
            exec: format!("{id}-bin"),
            working_dir: None,
            terminal: false,
            categories: categories.iter().map(|c| (*c).to_owned()).collect(),
            keywords: Vec::new(),
            actions: Vec::new(),
        }
    }

    struct MockLauncher {
        launched: RefCell<Vec<LaunchPlan>>,
    }

    impl MockLauncher {
        fn new() -> Self {
            Self {
                launched: RefCell::new(Vec::new()),
            }
        }
    }

    impl CommandLauncher for MockLauncher {
        fn launch(&self, plan: &LaunchPlan) -> Result<(), LauncherError> {
            self.launched.borrow_mut().push(plan.clone());
            Ok(())
        }

        fn launch_shell(&self, _cmd: &str) -> Result<(), LauncherError> {
            Ok(())
        }
    }

    #[test]
    fn launcher_ui_key_dispatch_long_text_and_dry_run_summary() {
        // 1. Key dispatch (including Slash unfocused vs focused)
        assert_eq!(
            handle_launcher_key(LauncherKey::Escape, false),
            LauncherDisposition::Close
        );
        assert_eq!(
            handle_launcher_key(LauncherKey::Return, true),
            LauncherDisposition::ActivateSelected
        );
        assert_eq!(
            handle_launcher_key(LauncherKey::Up, true),
            LauncherDisposition::MovePrev
        );
        assert_eq!(
            handle_launcher_key(LauncherKey::Down, false),
            LauncherDisposition::MoveNext
        );
        assert_eq!(
            handle_launcher_key(LauncherKey::CtrlF, false),
            LauncherDisposition::FocusSearch
        );
        assert_eq!(
            handle_launcher_key(LauncherKey::Slash, false),
            LauncherDisposition::FocusSearch
        );
        assert_eq!(
            handle_launcher_key(LauncherKey::Slash, true),
            LauncherDisposition::PassThrough
        );
        assert_eq!(
            handle_launcher_key(LauncherKey::Other, false),
            LauncherDisposition::PassThrough
        );

        // 2. Focus-out grace boundary at 200ms
        assert!(!should_close_on_focus_loss(Duration::from_millis(199)));
        assert!(!should_close_on_focus_loss(Duration::from_millis(
            FOCUS_OUT_GRACE_MS
        )));
        assert!(should_close_on_focus_loss(Duration::from_millis(201)));

        // 3. CSS zero-animation and styling invariants
        assert!(LAUNCHER_CSS.contains("transition: none;"));
        assert!(LAUNCHER_CSS.contains("animation: none;"));
        assert!(LAUNCHER_CSS.contains("#181a1f"));
        assert!(LAUNCHER_CSS.contains(".category-sidebar"));
        assert!(LAUNCHER_CSS.contains(".spotlight-frame"));
        assert!(LAUNCHER_CSS.contains(".spotlight-badge"));
        let css_lower = LAUNCHER_CSS.to_lowercase();
        assert!(!css_lower.contains("sway"));
        assert!(!css_lower.contains("cosmic"));

        // 4. AppMenuState category/query filtering & wrapped selection bounds
        let entries = vec![
            sample_entry("chromium.desktop", "Chromium", "Web browser", &["Network"]),
            sample_entry("rio.desktop", "Rio", "Terminal emulator", &["System"]),
            sample_entry("zed.desktop", "Zed", "Code editor", &["Development", "IDE"]),
        ];
        let pinned = vec!["chromium.desktop".to_owned(), "rio.desktop".to_owned()];
        let mut state = AppMenuState::new(entries);
        assert_eq!(state.filtered_entries(&pinned).len(), 3);
        assert_eq!(
            state.selected_entry(&pinned).map(|e| e.id.as_str()),
            Some("chromium.desktop")
        );

        // Wrap backwards from 0 -> last (index 2)
        state.move_selection(-1, &pinned);
        assert_eq!(state.selected_index(), 2);
        assert_eq!(
            state.selected_entry(&pinned).map(|e| e.id.as_str()),
            Some("zed.desktop")
        );

        // Wrap forwards from last -> 0
        state.move_selection(1, &pinned);
        assert_eq!(state.selected_index(), 0);

        // Category filtering resets selection
        state.set_category(Category::Pinned);
        assert_eq!(state.filtered_entries(&pinned).len(), 2);
        assert_eq!(state.selected_index(), 0);

        // Query filtering narrows further
        state.set_query("rio");
        assert_eq!(state.filtered_entries(&pinned).len(), 1);
        assert_eq!(
            state.selected_entry(&pinned).map(|e| e.id.as_str()),
            Some("rio.desktop")
        );

        // Empty result set handles move_selection safely
        state.set_query("nonexistent-app-xyz");
        assert!(state.filtered_entries(&pinned).is_empty());
        state.move_selection(1, &pinned);
        assert_eq!(state.selected_index(), 0);
        assert!(state.selected_entry(&pinned).is_none());

        // 5. Long title/comment truncation at narrow 600px/620px widths (Unicode + control chars)
        let long_title =
            "Ultra-Long Application Name \u{2014} With \x07Control\nChars & Unicode \u{1f680} Suffix";
        let truncated = truncate_entry_text(long_title, 24);
        assert_eq!(truncated.chars().count(), 24);
        assert!(truncated.ends_with("..."));
        assert!(!truncated.chars().any(|c| c.is_ascii_control()));

        assert_eq!(truncate_entry_text("abcde", 3), "abc");
        assert_eq!(truncate_entry_text("abc", 0), "");

        // 6. Deferred selection execution via mock launcher
        let mock = MockLauncher::new();
        run_deferred_selection(None, &mock).expect("none selection succeeds");
        assert!(mock.launched.borrow().is_empty());

        let plan = LaunchPlan {
            program: "rio".to_owned(),
            args: vec!["-e".to_owned(), "btop".to_owned()],
            env: BTreeMap::new(),
            working_dir: None,
        };
        run_deferred_selection(Some(plan.clone()), &mock).expect("some selection launches");
        assert_eq!(mock.launched.borrow().as_slice(), &[plan]);

        // 7. Dry-run summary for both AppMenu and Spotlight (including clamping narrow dimensions)
        let mut cfg = LauncherConfig {
            menu_width_px: 320,
            menu_height_px: 300,
            spotlight_width_px: 400,
            ..LauncherConfig::default()
        };
        cfg.pinned_ids = vec!["rio.desktop".to_owned()];
        let slots = LoadedSlots::default();
        let menu_sock = PathBuf::from("/tmp/tycho-launcher-test.sock");
        let menu_summary =
            format_launcher_dry_run_summary(LauncherMode::AppMenu, &cfg, &slots, &menu_sock, 12);
        assert!(menu_summary.contains("mode=app-menu"));
        assert!(menu_summary.contains(APP_MENU_NAMESPACE));
        assert!(menu_summary.contains("size=600x560px"));
        assert!(menu_summary.contains("entries=12"));
        assert!(menu_summary.contains("animations=false"));

        let spot_sock = PathBuf::from("/tmp/tycho-spotlight-test.sock");
        let spot_summary =
            format_launcher_dry_run_summary(LauncherMode::Spotlight, &cfg, &slots, &spot_sock, 12);
        assert!(spot_summary.contains("mode=spotlight"));
        assert!(spot_summary.contains(SPOTLIGHT_NAMESPACE));
        assert!(spot_summary.contains("width=620px"));
        assert!(spot_summary.contains("margin_top=96px"));
        assert!(spot_summary.contains("entries=12"));
    }

    #[test]
    fn launcher_selection_sync_scroll_button_return_and_file_icons() {
        // 1. AppMenuState::set_selected_index sync, clamping, and empty list reset
        let entries = vec![
            sample_entry("chromium.desktop", "Chromium", "Web browser", &["Network"]),
            sample_entry("rio.desktop", "Rio", "Terminal emulator", &["System"]),
            sample_entry("zed.desktop", "Zed", "Code editor", &["Development"]),
        ];
        let pinned = vec!["chromium.desktop".to_owned()];
        let mut state = AppMenuState::new(entries);

        state.set_selected_index(1, &pinned);
        assert_eq!(state.selected_index(), 1);
        assert_eq!(
            state.selected_entry(&pinned).map(|e| e.id.as_str()),
            Some("rio.desktop")
        );

        state.set_selected_index(99, &pinned);
        assert_eq!(state.selected_index(), 2);
        assert_eq!(
            state.selected_entry(&pinned).map(|e| e.id.as_str()),
            Some("zed.desktop")
        );

        state.set_query("no-such-application");
        state.set_selected_index(2, &pinned);
        assert_eq!(state.selected_index(), 0);
        assert!(state.selected_entry(&pinned).is_none());

        // 2. handle_app_menu_key focused button Return pass-through vs activation
        assert_eq!(
            handle_app_menu_key(LauncherKey::Return, false, true),
            LauncherDisposition::PassThrough
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Return, false, false),
            LauncherDisposition::ActivateSelected
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Return, true, false),
            LauncherDisposition::ActivateSelected
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Escape, false, true),
            LauncherDisposition::Close
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::CtrlF, false, true),
            LauncherDisposition::FocusSearch
        );

        // 3. compute_scroll_value_for_row visibility, scroll down/up, and clamping
        assert_eq!(
            compute_scroll_value_for_row(100.0, 200.0, 1000.0, 150.0, 40.0),
            100.0
        );
        assert_eq!(
            compute_scroll_value_for_row(100.0, 200.0, 1000.0, 290.0, 40.0),
            130.0
        );
        assert_eq!(
            compute_scroll_value_for_row(200.0, 200.0, 1000.0, 120.0, 40.0),
            120.0
        );
        assert_eq!(
            compute_scroll_value_for_row(0.0, 200.0, 500.0, 480.0, 50.0),
            300.0
        );
        assert_eq!(
            compute_scroll_value_for_row(50.0, 200.0, 500.0, -20.0, 40.0),
            0.0
        );
        assert_eq!(
            compute_scroll_value_for_row(40.0, 200.0, 150.0, 20.0, 40.0),
            0.0
        );

        // 4. resolve_icon_source for existing absolute file, theme name, nonexistent path, and empty/whitespace
        let temp_icon = std::env::temp_dir().join(format!(
            "tycho-launcher-icon-test-{}.png",
            std::process::id()
        ));
        std::fs::write(&temp_icon, b"fake-png").expect("write temp icon");
        let temp_icon_str = temp_icon.to_string_lossy().into_owned();
        assert_eq!(
            resolve_icon_source(&temp_icon_str, "application-x-executable"),
            IconSource::FilePath(temp_icon.clone())
        );
        let _ = std::fs::remove_file(&temp_icon);

        assert_eq!(
            resolve_icon_source("firefox", "application-x-executable"),
            IconSource::ThemeName("firefox".to_owned())
        );
        assert_eq!(
            resolve_icon_source(
                "/nonexistent/path/to/missing-icon.svg",
                "application-x-executable"
            ),
            IconSource::ThemeName("/nonexistent/path/to/missing-icon.svg".to_owned())
        );
        assert_eq!(
            resolve_icon_source("   ", "application-x-executable"),
            IconSource::ThemeName("application-x-executable".to_owned())
        );
    }

    #[test]
    fn app_menu_key_passes_arrows_and_return_through_when_button_focused() {
        // When a sidebar or footer button has focus, Up/Down/Return pass through to GTK.
        assert_eq!(
            handle_app_menu_key(LauncherKey::Up, false, true),
            LauncherDisposition::PassThrough
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Down, false, true),
            LauncherDisposition::PassThrough
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Return, false, true),
            LauncherDisposition::PassThrough
        );

        // Escape and search focus shortcuts still operate when a button is focused.
        assert_eq!(
            handle_app_menu_key(LauncherKey::Escape, false, true),
            LauncherDisposition::Close
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::CtrlF, false, true),
            LauncherDisposition::FocusSearch
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Slash, false, true),
            LauncherDisposition::FocusSearch
        );

        // When no button has focus, Up/Down/Return control the application list.
        assert_eq!(
            handle_app_menu_key(LauncherKey::Up, true, false),
            LauncherDisposition::MovePrev
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Down, true, false),
            LauncherDisposition::MoveNext
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Return, true, false),
            LauncherDisposition::ActivateSelected
        );
        assert_eq!(
            handle_app_menu_key(LauncherKey::Escape, true, false),
            LauncherDisposition::Close
        );
    }

    #[test]
    fn launcher_dry_run_reports_overlay_layer_and_dmenu_mode() {
        let cfg = LauncherConfig {
            menu_width_px: 320,
            menu_height_px: 300,
            spotlight_width_px: 400,
            ..LauncherConfig::default()
        };
        let slots = LoadedSlots::default();

        let menu_sock = default_toggle_socket_path(LauncherMode::AppMenu);
        let menu_summary =
            format_launcher_dry_run_summary(LauncherMode::AppMenu, &cfg, &slots, &menu_sock, 8);
        assert!(menu_summary.contains("mode=app-menu"));
        assert!(menu_summary.contains("layer=overlay"));
        assert!(!menu_summary.contains("layer=top"));
        assert!(menu_summary.contains(&format!("size={MIN_MENU_WIDTH_PX}x{MIN_MENU_HEIGHT_PX}px")));

        let spot_sock = default_toggle_socket_path(LauncherMode::Spotlight);
        let spot_summary =
            format_launcher_dry_run_summary(LauncherMode::Spotlight, &cfg, &slots, &spot_sock, 8);
        assert!(spot_summary.contains("mode=spotlight"));
        assert!(spot_summary.contains("layer=overlay"));
        assert!(!spot_summary.contains("layer=top"));
        assert!(spot_summary.contains(&format!("width={MIN_SPOTLIGHT_WIDTH_PX}px")));

        let dmenu_sock = default_toggle_socket_path(LauncherMode::Dmenu);
        assert!(dmenu_sock.ends_with("tycho-dmenu.sock"));
        let dmenu_summary =
            format_launcher_dry_run_summary(LauncherMode::Dmenu, &cfg, &slots, &dmenu_sock, 5);
        assert!(dmenu_summary.contains("mode=dmenu"));
        assert!(dmenu_summary.contains(DMENU_NAMESPACE));
        assert!(dmenu_summary.contains("layer=overlay"));
        assert!(!dmenu_summary.contains("layer=top"));
        assert!(dmenu_summary.contains(&format!("width={MIN_SPOTLIGHT_WIDTH_PX}px")));
        assert!(dmenu_summary.contains("entries=5"));

        // Long dmenu/entry text truncates cleanly for narrow supported widths.
        let long_line =
            "clipboard-entry-with-very-long-payload-that-exceeds-narrow-width-bounds-0123456789";
        let truncated = truncate_entry_text(long_line, 64);
        assert_eq!(truncated.chars().count(), 64);
        assert!(truncated.ends_with("..."));
    }
}
