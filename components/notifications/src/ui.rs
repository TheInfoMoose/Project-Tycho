use std::env;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::{
    NotificationError, NotificationImageData, NotificationRecord, NotificationsConfig, Urgency,
    DBUS_BUS_NAME, DBUS_OBJECT_PATH, MIN_CARD_WIDTH_PX,
};

/// Wayland layer-shell namespace for the notification stack surface.
pub const NOTIFICATIONS_NAMESPACE: &str = "tycho-notifications";

/// Wayland layer-shell namespace for the notification history drawer surface.
pub const HISTORY_DRAWER_NAMESPACE: &str = "tycho-notifications-history";

/// Zero-animation GTK 4 stylesheet for `tycho-notifications`.
pub const NOTIFICATIONS_CSS: &str = r#"
window,
.tycho-notifications-stack,
.tycho-notifications-history,
.history-header,
.history-header-btn,
.history-scroll,
.history-list,
.history-empty,
scrolledwindow,
.notification-card,
.notification-card.urgency-low,
.notification-card.urgency-normal,
.notification-card.urgency-critical,
.notification-actions,
flowbox,
flowboxchild,
.notification-action-btn,
.notification-dismiss-btn {
    transition: none;
    animation: none;
}

window {
    background-color: transparent;
}

.tycho-notifications-stack {
    background-color: transparent;
    padding: 0;
}

.tycho-notifications-history {
    background-color: #14161b;
    color: #e6e9ef;
    border: 1px solid #353b45;
    border-radius: 6px;
    padding: 10px 12px;
}

.history-header {
    padding-bottom: 6px;
    border-bottom: 1px solid #2b303a;
}

.history-title {
    color: #f5f7fb;
    font-size: 13px;
    font-weight: 700;
}

.history-header-btn {
    background-color: #282d36;
    color: #e6e9ef;
    border: 1px solid #3c4351;
    border-radius: 4px;
    padding: 3px 8px;
    font-size: 11px;
}

.history-header-btn:hover {
    background-color: #363d49;
}

.history-header-btn.dnd-active {
    background-color: #4a2430;
    border-color: #f38ba8;
    color: #f5e0dc;
}

.history-empty {
    color: #a6adc8;
    font-size: 12px;
    padding: 16px 8px;
}

.notification-card {
    background-color: #181a1f;
    color: #e6e9ef;
    border: 1px solid #353b45;
    border-radius: 6px;
    padding: 10px 12px;
}

.notification-card.urgency-low {
    border-left: 3px solid #6c7086;
}

.notification-card.urgency-normal {
    border-left: 3px solid #89b4fa;
}

.notification-card.urgency-critical {
    border: 1px solid #f38ba8;
    border-left: 4px solid #f38ba8;
    background-color: #24181d;
}

.notification-app {
    color: #a6adc8;
    font-size: 11px;
    font-weight: 600;
}

.notification-summary {
    color: #f5f7fb;
    font-size: 13px;
    font-weight: 700;
}

.notification-body {
    color: #cdd6f4;
    font-size: 12px;
}

.notification-action-btn,
.notification-dismiss-btn {
    background-color: #282d36;
    color: #e6e9ef;
    border: 1px solid #3c4351;
    border-radius: 4px;
    padding: 4px 8px;
}

.notification-action-btn:hover,
.notification-dismiss-btn:hover {
    background-color: #363d49;
}
"#;

/// Resolved icon source for a notification card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationIconSource {
    RgbaImage(NotificationImageData),
    FilePath(PathBuf),
    ThemeName(String),
}

/// Resolves an `app_icon` string into either an existing absolute file path or a theme icon name.
#[must_use]
pub fn resolve_notification_icon(app_icon: &str) -> Option<NotificationIconSource> {
    let trimmed = app_icon.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = Path::new(trimmed);
    if path.is_absolute() && path.is_file() {
        Some(NotificationIconSource::FilePath(path.to_path_buf()))
    } else {
        Some(NotificationIconSource::ThemeName(trimmed.to_owned()))
    }
}

fn sanitize_icon_hint(raw: &str) -> String {
    raw.chars().filter(|ch| !ch.is_control()).collect()
}

/// Resolves the icon for a [`NotificationRecord`] using Freedesktop 1.2 precedence:
/// `image-data` > `image-path` (stripping an optional `file://` prefix) > `app_icon`.
#[must_use]
pub fn resolve_notification_icon_for_record(
    record: &NotificationRecord,
) -> Option<NotificationIconSource> {
    if let Some(img) = &record.image_data {
        let valid_rgba_len = usize::try_from(img.width)
            .ok()
            .and_then(|w| {
                usize::try_from(img.height)
                    .ok()
                    .and_then(|h| w.checked_mul(h))
            })
            .and_then(|pixels| pixels.checked_mul(4));
        if img.width > 0 && img.height > 0 && valid_rgba_len == Some(img.rgba.len()) {
            return Some(NotificationIconSource::RgbaImage(img.clone()));
        }
    }

    if let Some(image_path) = record.image_path.as_deref() {
        let sanitized = sanitize_icon_hint(image_path);
        let trimmed = sanitized.trim();
        let candidate = trimmed.strip_prefix("file://").unwrap_or(trimmed);
        if let Some(source) = resolve_notification_icon(candidate) {
            return Some(source);
        }
    }

    let sanitized_app_icon = sanitize_icon_hint(&record.app_icon);
    resolve_notification_icon(&sanitized_app_icon)
}

/// Computes the one-shot delay in milliseconds until the next active notification expires.
/// Returns `None` when no active notification has an expiry deadline (0 Hz idle).
#[must_use]
pub fn next_expiry_delay_ms(next_expiry_ms: Option<u64>, now_ms: u64) -> Option<u64> {
    next_expiry_ms.map(|deadline| deadline.saturating_sub(now_ms).max(1))
}

/// Returns the maximum number of action buttons placed on a single row for `width_px`.
#[must_use]
pub fn max_actions_per_row(width_px: i32) -> u32 {
    if width_px.max(MIN_CARD_WIDTH_PX) <= 360 {
        2
    } else {
        3
    }
}

/// Toolkit-independent formatted notification card ready for narrow-width rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedCard {
    pub id: u32,
    pub app_icon: Option<String>,
    pub icon: Option<NotificationIconSource>,
    pub app_label: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<(String, String)>,
    pub urgency_class: &'static str,
}

fn sanitize_single_line(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = false;
    for ch in input.chars() {
        let mapped = match ch {
            '\n' | '\r' | '\t' => ' ',
            c if c.is_ascii_control() => continue,
            c => c,
        };
        if mapped.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = input.chars().count();
    if count <= max_chars {
        return input.to_owned();
    }
    if max_chars <= 3 {
        return input.chars().take(max_chars).collect();
    }
    let mut out: String = input.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

/// Formats a [`NotificationRecord`] for safe, bounded rendering at `width_px`.
#[must_use]
pub fn format_notification_card(record: &NotificationRecord, width_px: i32) -> FormattedCard {
    let effective_width = width_px.max(MIN_CARD_WIDTH_PX) as usize;
    let approx_line_chars = (effective_width / 8).max(32);

    let app_limit = (approx_line_chars / 2).max(16);
    let summary_limit = approx_line_chars;
    let body_limit = approx_line_chars * 3;
    let action_limit = (approx_line_chars / 2).clamp(12, 24);

    let raw_app = if record.app_name.trim().is_empty() {
        "Notification"
    } else {
        record.app_name.as_str()
    };

    let sanitized_icon: String = record
        .app_icon
        .chars()
        .filter(|ch| !ch.is_control())
        .collect();
    let trimmed_icon = sanitized_icon.trim();
    let app_icon = (!trimmed_icon.is_empty()).then(|| trimmed_icon.to_owned());

    let app_label = truncate_chars(&sanitize_single_line(raw_app), app_limit);
    let summary = truncate_chars(&sanitize_single_line(&record.summary), summary_limit);
    let body = truncate_chars(&sanitize_single_line(&record.body), body_limit);

    let actions = record
        .actions
        .iter()
        .map(|action| {
            let label = truncate_chars(&sanitize_single_line(&action.label), action_limit);
            (action.key.clone(), label)
        })
        .collect();

    let urgency_class = match record.urgency {
        Urgency::Low => "urgency-low",
        Urgency::Normal => "urgency-normal",
        Urgency::Critical => "urgency-critical",
    };

    let icon = resolve_notification_icon_for_record(record);

    FormattedCard {
        id: record.id,
        app_icon,
        icon,
        app_label,
        summary,
        body,
        actions,
        urgency_class,
    }
}

/// Formats bounded notification history newest-first for narrow-width safe rendering.
#[must_use]
pub fn format_history_drawer_cards(
    history: &[NotificationRecord],
    width_px: i32,
) -> Vec<FormattedCard> {
    let effective_width = width_px.max(MIN_CARD_WIDTH_PX);
    history
        .iter()
        .rev()
        .map(|rec| format_notification_card(rec, effective_width))
        .collect()
}

/// Resolves the default hardened control Unix socket path (`$XDG_RUNTIME_DIR/tycho-notifications.sock`).
#[must_use]
pub fn default_control_socket_path() -> PathBuf {
    if let Some(runtime_dir) = env::var_os("XDG_RUNTIME_DIR").filter(|val| !val.is_empty()) {
        return PathBuf::from(runtime_dir).join("tycho-notifications.sock");
    }

    let uid_or_pid = env::var("UID")
        .ok()
        .filter(|val| !val.trim().is_empty())
        .unwrap_or_else(|| std::process::id().to_string());

    env::temp_dir().join(format!("tycho-notifications-{uid_or_pid}.sock"))
}

/// Formats a deterministic multi-line dry-run summary for `tycho-notifications --dry-run`.
#[must_use]
pub fn format_daemon_dry_run_summary(
    config: &NotificationsConfig,
    control_socket: &Path,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "namespace: {NOTIFICATIONS_NAMESPACE}");
    let _ = writeln!(out, "layer: overlay");
    let _ = writeln!(out, "anchors: top|right");
    let _ = writeln!(out, "keyboard_mode: none");
    let _ = writeln!(
        out,
        "margins: top={}px right={}px",
        config.margin_top_px, config.margin_right_px
    );
    let _ = writeln!(out, "card_width_px: {}", config.card_width_px);
    let _ = writeln!(out, "max_visible: {}", config.max_visible);
    let _ = writeln!(out, "max_history: {}", config.max_history);
    let _ = writeln!(
        out,
        "timeouts_ms: low={} default={} critical={}",
        config.low_timeout_ms,
        config.default_timeout_ms,
        config
            .critical_timeout_ms
            .map(|ms| ms.to_string())
            .unwrap_or_else(|| "never".to_owned())
    );
    let _ = writeln!(
        out,
        "dnd_suppress_non_critical: {}",
        config.dnd_suppress_non_critical
    );
    let _ = writeln!(out, "dbus: {DBUS_BUS_NAME} ({DBUS_OBJECT_PATH})");
    let _ = writeln!(out, "control_socket: {}", control_socket.display());
    out
}

#[cfg(feature = "gtk4-ui")]
fn build_notification_icon_widget(source: &NotificationIconSource) -> gtk4::Image {
    use gtk4::prelude::*;
    use gtk4::{gdk, glib};

    let icon = match source {
        NotificationIconSource::RgbaImage(img) => {
            let bytes = glib::Bytes::from(&img.rgba);
            let stride = (img.width as usize) * 4;
            let texture = gdk::MemoryTexture::new(
                img.width,
                img.height,
                gdk::MemoryFormat::R8g8b8a8,
                &bytes,
                stride,
            );
            gtk4::Image::from_paintable(Some(&texture))
        }
        NotificationIconSource::FilePath(path) => gtk4::Image::from_file(path),
        NotificationIconSource::ThemeName(name) => gtk4::Image::from_icon_name(name),
    };
    icon.set_pixel_size(20);
    icon.set_valign(gtk4::Align::Center);
    icon
}

/// Runs the GTK 4 + `gtk4-layer-shell` notification daemon.
#[cfg(feature = "gtk4-ui")]
pub fn run_notifications_daemon(
    config: NotificationsConfig,
    control_socket: PathBuf,
) -> Result<(), NotificationError> {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use gtk4::prelude::*;
    use gtk4::{gdk, glib, pango};
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

    use crate::{
        now_epoch_ms, spawn_notifications_dbus, CloseReason, ControlSocketServer,
        DbusSignalCommand, NotificationStore,
    };

    const HISTORY_DRAWER_MAX_HEIGHT_PX: i32 = 480;
    const HISTORY_SCROLL_MAX_HEIGHT_PX: i32 = 420;

    config.validate()?;

    gtk4::init().map_err(|err| NotificationError::Io(io::Error::other(err.to_string())))?;

    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }

    let provider = gtk4::CssProvider::new();
    provider.load_from_data(NOTIFICATIONS_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let card_width_px = config.card_width_px.max(MIN_CARD_WIDTH_PX);
    let margin_top_px = config.margin_top_px;
    let margin_right_px = config.margin_right_px;

    let store = Arc::new(Mutex::new(NotificationStore::new(config)));

    let window = gtk4::Window::new();
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_default_width(card_width_px);
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Right, true);
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_namespace(Some(NOTIFICATIONS_NAMESPACE));
    window.set_margin(Edge::Top, margin_top_px);
    window.set_margin(Edge::Right, margin_right_px);

    let stack_box = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    stack_box.add_css_class("tycho-notifications-stack");
    stack_box.set_width_request(card_width_px);
    window.set_child(Some(&stack_box));
    window.set_visible(false);

    let history_window = gtk4::Window::new();
    history_window.set_decorated(false);
    history_window.set_resizable(false);
    history_window.set_default_width(card_width_px);
    history_window.set_default_height(HISTORY_DRAWER_MAX_HEIGHT_PX);
    history_window.init_layer_shell();
    history_window.set_layer(Layer::Overlay);
    history_window.set_anchor(Edge::Top, true);
    history_window.set_anchor(Edge::Right, true);
    history_window.set_keyboard_mode(KeyboardMode::Exclusive);
    history_window.set_namespace(Some(HISTORY_DRAWER_NAMESPACE));
    history_window.set_margin(Edge::Top, margin_top_px);
    history_window.set_margin(Edge::Right, margin_right_px);

    let history_root = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    history_root.add_css_class("tycho-notifications-history");
    history_root.set_width_request(card_width_px);

    let history_header = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    history_header.add_css_class("history-header");

    let history_title = gtk4::Label::new(Some("Notification History"));
    history_title.add_css_class("history-title");
    history_title.set_halign(gtk4::Align::Start);
    history_title.set_hexpand(true);
    history_title.set_ellipsize(pango::EllipsizeMode::End);
    history_header.append(&history_title);

    let history_dnd_btn = gtk4::Button::with_label("DND");
    history_dnd_btn.add_css_class("history-header-btn");
    history_header.append(&history_dnd_btn);

    let history_clear_btn = gtk4::Button::with_label("Clear");
    history_clear_btn.add_css_class("history-header-btn");
    history_header.append(&history_clear_btn);

    let history_close_btn = gtk4::Button::with_label("Close");
    history_close_btn.add_css_class("history-header-btn");
    history_header.append(&history_close_btn);

    history_root.append(&history_header);

    let history_list = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    history_list.add_css_class("history-list");

    let history_scroll = gtk4::ScrolledWindow::new();
    history_scroll.add_css_class("history-scroll");
    history_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    history_scroll.set_propagate_natural_height(true);
    history_scroll.set_max_content_height(HISTORY_SCROLL_MAX_HEIGHT_PX);
    history_scroll.set_vexpand(true);
    history_scroll.set_child(Some(&history_list));
    history_root.append(&history_scroll);

    history_window.set_child(Some(&history_root));
    history_window.set_visible(false);

    type RebuildCallback = Rc<dyn Fn()>;
    type RebuildSlot = Rc<RefCell<Option<RebuildCallback>>>;

    let rebuild_slot: RebuildSlot = Rc::new(RefCell::new(None));
    let expiry_timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let last_rendered_cards: Rc<RefCell<Vec<FormattedCard>>> = Rc::new(RefCell::new(Vec::new()));
    let popup_visible: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    let last_history_cards: Rc<RefCell<Option<Vec<FormattedCard>>>> = Rc::new(RefCell::new(None));
    let history_visible: Rc<Cell<bool>> = Rc::new(Cell::new(false));

    {
        let store = Arc::clone(&store);
        let rebuild_slot_btn = Rc::clone(&rebuild_slot);
        history_dnd_btn.connect_clicked(move |_| {
            if let Ok(mut guard) = store.lock() {
                guard.toggle_dnd();
            }
            if let Some(cb) = rebuild_slot_btn.borrow().as_ref() {
                cb();
            }
        });
    }

    {
        let store = Arc::clone(&store);
        let rebuild_slot_btn = Rc::clone(&rebuild_slot);
        history_clear_btn.connect_clicked(move |_| {
            if let Ok(mut guard) = store.lock() {
                guard.clear_history();
            }
            if let Some(cb) = rebuild_slot_btn.borrow().as_ref() {
                cb();
            }
        });
    }

    {
        let store = Arc::clone(&store);
        let rebuild_slot_btn = Rc::clone(&rebuild_slot);
        history_close_btn.connect_clicked(move |_| {
            if let Ok(mut guard) = store.lock() {
                guard.set_history_drawer_open(false);
            }
            if let Some(cb) = rebuild_slot_btn.borrow().as_ref() {
                cb();
            }
        });
    }

    {
        let store = Arc::clone(&store);
        let rebuild_slot_key = Rc::clone(&rebuild_slot);
        let key_controller = gtk4::EventControllerKey::new();
        key_controller.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Ok(mut guard) = store.lock() {
                    guard.set_history_drawer_open(false);
                }
                if let Some(cb) = rebuild_slot_key.borrow().as_ref() {
                    cb();
                }
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        history_window.add_controller(key_controller);
    }

    {
        let store = Arc::clone(&store);
        let rebuild_slot_close = Rc::clone(&rebuild_slot);
        history_window.connect_close_request(move |_| {
            if let Ok(mut guard) = store.lock() {
                guard.set_history_drawer_open(false);
            }
            if let Some(cb) = rebuild_slot_close.borrow().as_ref() {
                cb();
            }
            glib::Propagation::Stop
        });
    }

    let trigger_refresh_from_bg = || {
        glib::MainContext::default().invoke(|| {
            REBUILD_CALLBACK.with(|cell| {
                if let Some(cb) = cell.borrow().as_ref() {
                    cb();
                }
            });
        });
    };

    thread_local! {
        static REBUILD_CALLBACK: RefCell<Option<RebuildCallback>> = const { RefCell::new(None) };
    }

    let dbus_handle = spawn_notifications_dbus(Arc::clone(&store), trigger_refresh_from_bg)?;
    let signal_tx = dbus_handle.signal_sender();
    let signal_tx_control = signal_tx.clone();

    let _control_server = ControlSocketServer::bind(
        &control_socket,
        Arc::clone(&store),
        trigger_refresh_from_bg,
        move |id, reason| {
            let _ = signal_tx_control.send(DbusSignalCommand::NotificationClosed { id, reason });
        },
    )?;

    let rebuild_fn: Rc<dyn Fn()> = {
        let store = Arc::clone(&store);
        let stack_box = stack_box.clone();
        let window = window.clone();
        let history_window = history_window.clone();
        let history_list = history_list.clone();
        let history_dnd_btn = history_dnd_btn.clone();
        let signal_tx = signal_tx.clone();
        let rebuild_slot_inner = Rc::clone(&rebuild_slot);
        let expiry_timer = Rc::clone(&expiry_timer);
        let last_rendered_cards = Rc::clone(&last_rendered_cards);
        let popup_visible = Rc::clone(&popup_visible);
        let last_history_cards = Rc::clone(&last_history_cards);
        let history_visible = Rc::clone(&history_visible);

        Rc::new(move || {
            let now_ms = now_epoch_ms();
            let (expired, cards, drawer_open, dnd_active, history_cards, next_expiry) =
                match store.lock() {
                    Ok(mut guard) => {
                        let expired = guard.expire_due(now_ms);
                        let cards: Vec<FormattedCard> = guard
                            .visible_notifications()
                            .into_iter()
                            .map(|rec| format_notification_card(rec, card_width_px))
                            .collect();
                        let drawer_open = guard.is_history_drawer_open();
                        let dnd_active = guard.is_dnd();
                        let history_cards = if drawer_open {
                            Some(format_history_drawer_cards(guard.history(), card_width_px))
                        } else {
                            None
                        };
                        let next_expiry = guard.next_expiry_ms();
                        (
                            expired,
                            cards,
                            drawer_open,
                            dnd_active,
                            history_cards,
                            next_expiry,
                        )
                    }
                    Err(_) => (Vec::new(), Vec::new(), false, false, None, None),
                };

            for (id, reason) in expired {
                let _ = signal_tx.send(DbusSignalCommand::NotificationClosed { id, reason });
            }

            if let Some(source_id) = expiry_timer.borrow_mut().take() {
                source_id.remove();
            }

            let was_visible = popup_visible.get();
            if cards.is_empty() {
                if was_visible || !last_rendered_cards.borrow().is_empty() {
                    while let Some(child) = stack_box.first_child() {
                        stack_box.remove(&child);
                    }
                    last_rendered_cards.borrow_mut().clear();
                    window.set_visible(false);
                    popup_visible.set(false);
                }
            } else {
                let cards_changed = *last_rendered_cards.borrow() != cards;
                if cards_changed {
                    while let Some(child) = stack_box.first_child() {
                        stack_box.remove(&child);
                    }

                    for card in &cards {
                        let card_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
                        card_box.add_css_class("notification-card");
                        card_box.add_css_class(card.urgency_class);
                        card_box.set_width_request(card_width_px);

                        let header = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                        if let Some(source) = card.icon.as_ref() {
                            let icon = build_notification_icon_widget(source);
                            header.append(&icon);
                        }
                        let app_label = gtk4::Label::new(Some(&card.app_label));
                        app_label.add_css_class("notification-app");
                        app_label.set_halign(gtk4::Align::Start);
                        app_label.set_hexpand(true);
                        app_label.set_ellipsize(pango::EllipsizeMode::End);
                        header.append(&app_label);

                        let dismiss_btn = gtk4::Button::with_label("x");
                        dismiss_btn.add_css_class("notification-dismiss-btn");
                        {
                            let store = Arc::clone(&store);
                            let signal_tx = signal_tx.clone();
                            let rebuild_slot_btn = Rc::clone(&rebuild_slot_inner);
                            let card_id = card.id;
                            dismiss_btn.connect_clicked(move |_| {
                                let closed = store.lock().ok().and_then(|mut guard| {
                                    guard.close(card_id, CloseReason::DismissedByUser)
                                });
                                if let Some((id, reason)) = closed {
                                    let _ = signal_tx
                                        .send(DbusSignalCommand::NotificationClosed { id, reason });
                                    if let Some(cb) = rebuild_slot_btn.borrow().as_ref() {
                                        cb();
                                    }
                                }
                            });
                        }
                        header.append(&dismiss_btn);
                        card_box.append(&header);

                        let summary_label = gtk4::Label::new(Some(&card.summary));
                        summary_label.add_css_class("notification-summary");
                        summary_label.set_halign(gtk4::Align::Start);
                        summary_label.set_xalign(0.0);
                        summary_label.set_wrap(true);
                        summary_label.set_wrap_mode(pango::WrapMode::WordChar);
                        card_box.append(&summary_label);

                        if !card.body.is_empty() {
                            let body_label = gtk4::Label::new(Some(&card.body));
                            body_label.add_css_class("notification-body");
                            body_label.set_halign(gtk4::Align::Start);
                            body_label.set_xalign(0.0);
                            body_label.set_wrap(true);
                            body_label.set_wrap_mode(pango::WrapMode::WordChar);
                            card_box.append(&body_label);
                        }

                        if !card.actions.is_empty() {
                            let actions_per_row = max_actions_per_row(card_width_px);
                            let action_max_chars =
                                (card_width_px / (actions_per_row as i32 * 10)).clamp(10, 18);
                            let actions_flow = gtk4::FlowBox::new();
                            actions_flow.add_css_class("notification-actions");
                            actions_flow.set_selection_mode(gtk4::SelectionMode::None);
                            actions_flow.set_homogeneous(false);
                            actions_flow.set_row_spacing(4);
                            actions_flow.set_column_spacing(6);
                            actions_flow.set_min_children_per_line(1);
                            actions_flow.set_max_children_per_line(actions_per_row);
                            for (action_key, action_label) in &card.actions {
                                let btn = gtk4::Button::new();
                                let btn_label = gtk4::Label::new(Some(action_label));
                                btn_label.set_ellipsize(pango::EllipsizeMode::End);
                                btn_label.set_max_width_chars(action_max_chars);
                                btn_label.set_single_line_mode(true);
                                btn.set_child(Some(&btn_label));
                                btn.add_css_class("notification-action-btn");
                                let store = Arc::clone(&store);
                                let signal_tx = signal_tx.clone();
                                let rebuild_slot_btn = Rc::clone(&rebuild_slot_inner);
                                let card_id = card.id;
                                let action_key = action_key.clone();
                                btn.connect_clicked(move |_| {
                                    let _ = signal_tx.send(DbusSignalCommand::ActionInvoked {
                                        id: card_id,
                                        action_key: action_key.clone(),
                                    });
                                    let closed = store.lock().ok().and_then(|mut guard| {
                                        guard.close(card_id, CloseReason::DismissedByUser)
                                    });
                                    if let Some((id, reason)) = closed {
                                        let _ =
                                            signal_tx.send(DbusSignalCommand::NotificationClosed {
                                                id,
                                                reason,
                                            });
                                    }
                                    if let Some(cb) = rebuild_slot_btn.borrow().as_ref() {
                                        cb();
                                    }
                                });
                                actions_flow.insert(&btn, -1);
                            }
                            card_box.append(&actions_flow);
                        }

                        let click = gtk4::GestureClick::new();
                        {
                            let store = Arc::clone(&store);
                            let signal_tx = signal_tx.clone();
                            let rebuild_slot_click = Rc::clone(&rebuild_slot_inner);
                            let card_id = card.id;
                            click.connect_released(move |_, _, _, _| {
                                let closed = store.lock().ok().and_then(|mut guard| {
                                    guard.close(card_id, CloseReason::DismissedByUser)
                                });
                                if let Some((id, reason)) = closed {
                                    let _ = signal_tx
                                        .send(DbusSignalCommand::NotificationClosed { id, reason });
                                    if let Some(cb) = rebuild_slot_click.borrow().as_ref() {
                                        cb();
                                    }
                                }
                            });
                        }
                        card_box.add_controller(click);

                        stack_box.append(&card_box);
                    }

                    *last_rendered_cards.borrow_mut() = cards;
                }

                if !was_visible {
                    window.set_visible(true);
                    window.present();
                    popup_visible.set(true);
                }
            }

            if dnd_active {
                history_dnd_btn.add_css_class("dnd-active");
            } else {
                history_dnd_btn.remove_css_class("dnd-active");
            }

            if drawer_open {
                let history_cards = history_cards.unwrap_or_default();
                let history_changed = last_history_cards.borrow().as_ref() != Some(&history_cards);
                if history_changed {
                    while let Some(child) = history_list.first_child() {
                        history_list.remove(&child);
                    }

                    if history_cards.is_empty() {
                        let empty_label = gtk4::Label::new(Some("No notifications in history"));
                        empty_label.add_css_class("history-empty");
                        empty_label.set_halign(gtk4::Align::Center);
                        history_list.append(&empty_label);
                    } else {
                        for card in &history_cards {
                            let card_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
                            card_box.add_css_class("notification-card");
                            card_box.add_css_class(card.urgency_class);

                            let header = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                            if let Some(source) = card.icon.as_ref() {
                                let icon = build_notification_icon_widget(source);
                                header.append(&icon);
                            }
                            let app_label = gtk4::Label::new(Some(&card.app_label));
                            app_label.add_css_class("notification-app");
                            app_label.set_halign(gtk4::Align::Start);
                            app_label.set_hexpand(true);
                            app_label.set_ellipsize(pango::EllipsizeMode::End);
                            header.append(&app_label);
                            card_box.append(&header);

                            let summary_label = gtk4::Label::new(Some(&card.summary));
                            summary_label.add_css_class("notification-summary");
                            summary_label.set_halign(gtk4::Align::Start);
                            summary_label.set_xalign(0.0);
                            summary_label.set_wrap(true);
                            summary_label.set_wrap_mode(pango::WrapMode::WordChar);
                            card_box.append(&summary_label);

                            if !card.body.is_empty() {
                                let body_label = gtk4::Label::new(Some(&card.body));
                                body_label.add_css_class("notification-body");
                                body_label.set_halign(gtk4::Align::Start);
                                body_label.set_xalign(0.0);
                                body_label.set_wrap(true);
                                body_label.set_wrap_mode(pango::WrapMode::WordChar);
                                card_box.append(&body_label);
                            }

                            history_list.append(&card_box);
                        }
                    }

                    *last_history_cards.borrow_mut() = Some(history_cards);
                }

                if !history_visible.get() {
                    history_window.set_visible(true);
                    history_window.present();
                    history_visible.set(true);
                }
            } else if history_visible.get() {
                history_window.set_visible(false);
                history_visible.set(false);
            }

            if let Some(delay_ms) = next_expiry_delay_ms(next_expiry, now_epoch_ms()) {
                let timer_slot = Rc::clone(&expiry_timer);
                let rebuild_slot_timer = Rc::clone(&rebuild_slot_inner);
                let source_id =
                    glib::timeout_add_local_once(Duration::from_millis(delay_ms), move || {
                        let _ = timer_slot.borrow_mut().take();
                        if let Some(cb) = rebuild_slot_timer.borrow().as_ref() {
                            cb();
                        }
                    });
                *expiry_timer.borrow_mut() = Some(source_id);
            }
        })
    };

    *rebuild_slot.borrow_mut() = Some(Rc::clone(&rebuild_fn));
    REBUILD_CALLBACK.with(|cell| {
        *cell.borrow_mut() = Some(Rc::clone(&rebuild_fn));
    });

    let main_loop = glib::MainLoop::new(None, false);
    let loop_on_close = main_loop.clone();
    window.connect_close_request(move |_| {
        if loop_on_close.is_running() {
            loop_on_close.quit();
        }
        glib::Propagation::Proceed
    });

    let loop_on_destroy = main_loop.clone();
    window.connect_destroy(move |_| {
        if loop_on_destroy.is_running() {
            loop_on_destroy.quit();
        }
    });

    main_loop.run();

    if let Some(source_id) = expiry_timer.borrow_mut().take() {
        source_id.remove();
    }
    REBUILD_CALLBACK.with(|cell| {
        *cell.borrow_mut() = None;
    });
    *rebuild_slot.borrow_mut() = None;
    drop(dbus_handle);
    Ok(())
}

/// Fallback when compiled without the `gtk4-ui` feature.
#[cfg(not(feature = "gtk4-ui"))]
pub fn run_notifications_daemon(
    _config: NotificationsConfig,
    _control_socket: PathBuf,
) -> Result<(), NotificationError> {
    Err(NotificationError::Validation(
        "gtk4-ui feature is disabled".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::{
        send_control_request, ControlRequest, ControlSocketServer, NotificationAction,
        NotificationStore, NotifyRequest,
    };

    fn unique_temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = env::temp_dir().join(format!("{prefix}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn notification_card_narrow_width_long_text_and_control_socket() {
        // 1. Narrow-width (320px) long-text formatting checks.
        let long_summary = format!("{}\n\t{}", "S".repeat(120), "T".repeat(80));
        let long_body = format!("{}\r\n\x07{}", "B".repeat(250), "C".repeat(250));
        let actions = (1..=4)
            .map(|i| NotificationAction {
                key: format!("act-{i}"),
                label: format!("ActionButtonLabelNumber{i}_{}", "X".repeat(30)),
            })
            .collect();

        let record = NotificationRecord {
            id: 42,
            app_name: "VeryLongApplicationDisplayNameForTesting".to_owned(),
            app_icon: String::new(),
            image_path: None,
            image_data: None,
            summary: long_summary,
            body: long_body,
            actions,
            urgency: Urgency::Critical,
            expire_timeout_ms: None,
            created_at_ms: 1_000,
            expires_at_ms: None,
        };

        let formatted = format_notification_card(&record, MIN_CARD_WIDTH_PX);
        assert_eq!(formatted.id, 42);
        assert_eq!(formatted.urgency_class, "urgency-critical");
        assert!(formatted.app_label.chars().count() <= 24);
        assert!(formatted.app_label.ends_with("..."));
        assert!(formatted.summary.chars().count() <= 40);
        assert!(formatted.summary.ends_with("..."));
        assert!(!formatted.summary.chars().any(|c| c.is_ascii_control()));
        assert!(formatted.body.chars().count() <= 120);
        assert!(formatted.body.ends_with("..."));
        assert!(!formatted.body.chars().any(|c| c.is_ascii_control()));
        assert_eq!(formatted.actions.len(), 4);
        for (_, label) in &formatted.actions {
            assert!(label.chars().count() <= 24);
            assert!(label.ends_with("..."));
        }

        // 2. Zero-animation CSS and brand hygiene assertions.
        assert!(NOTIFICATIONS_CSS.contains("transition: none;"));
        assert!(NOTIFICATIONS_CSS.contains("animation: none;"));
        assert!(NOTIFICATIONS_CSS.contains(".urgency-low"));
        assert!(NOTIFICATIONS_CSS.contains(".urgency-normal"));
        assert!(NOTIFICATIONS_CSS.contains(".urgency-critical"));
        let css_lower = NOTIFICATIONS_CSS.to_ascii_lowercase();
        assert!(!css_lower.contains("sway"));
        assert!(!css_lower.contains("cosmic"));

        // 3. Hardened 0o600 ControlSocketServer round-trip and NotASocket guards.
        let temp_dir = unique_temp_dir("tycho-notifications-test");
        let regular_file = temp_dir.join("regular.sock");
        fs::write(&regular_file, b"not a socket").expect("write regular file");
        let symlink_path = temp_dir.join("link.sock");
        symlink(&regular_file, &symlink_path).expect("create symlink");

        let store = Arc::new(Mutex::new(NotificationStore::new(
            NotificationsConfig::default(),
        )));
        store.lock().expect("lock store").notify(
            NotifyRequest {
                app_name: "Demo".to_owned(),
                replaces_id: 0,
                app_icon: String::new(),
                image_path: None,
                image_data: None,
                summary: "Hello".to_owned(),
                body: "World".to_owned(),
                actions: Vec::new(),
                urgency: Urgency::Normal,
                expire_timeout_ms: -1,
            },
            1_000,
        );

        let err_regular =
            ControlSocketServer::bind(&regular_file, Arc::clone(&store), || {}, |_, _| {});
        assert!(matches!(err_regular, Err(NotificationError::NotASocket(_))));
        assert!(regular_file.exists(), "regular file must never be unlinked");

        let err_symlink =
            ControlSocketServer::bind(&symlink_path, Arc::clone(&store), || {}, |_, _| {});
        assert!(matches!(err_symlink, Err(NotificationError::NotASocket(_))));
        assert!(
            fs::symlink_metadata(&symlink_path).is_ok(),
            "symlink must never be unlinked"
        );

        let socket_path = temp_dir.join("control.sock");
        let closed_log = Arc::new(Mutex::new(Vec::new()));
        let closed_log_cb = Arc::clone(&closed_log);
        let server = ControlSocketServer::bind(
            &socket_path,
            Arc::clone(&store),
            || {},
            move |id, reason| {
                closed_log_cb.lock().expect("lock log").push((id, reason));
            },
        )
        .expect("bind hardened control socket");

        let mode = fs::symlink_metadata(&socket_path)
            .expect("stat socket")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        let dnd_resp =
            send_control_request(&socket_path, &ControlRequest::SetDnd { enabled: true })
                .expect("SetDnd round-trip");
        assert!(dnd_resp.ok);
        assert!(dnd_resp.dnd);
        assert_eq!(dnd_resp.visible_count, 1);

        let status_resp =
            send_control_request(&socket_path, &ControlRequest::Status).expect("Status round-trip");
        assert!(status_resp.ok);
        assert!(status_resp.dnd);
        assert_eq!(status_resp.visible_count, 1);
        assert_eq!(status_resp.history_count, 1);

        let dismiss_resp = send_control_request(&socket_path, &ControlRequest::DismissAll)
            .expect("DismissAll round-trip");
        assert!(dismiss_resp.ok);
        assert_eq!(dismiss_resp.visible_count, 0);
        assert_eq!(dismiss_resp.dismissed_ids, vec![1]);
        assert_eq!(closed_log.lock().expect("lock log").len(), 1);

        drop(server);
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn notification_card_icon_and_action_wrapping_limits() {
        let temp_dir = unique_temp_dir("tycho-notifications-icon-test");
        let icon_file = temp_dir.join("icon.png");
        fs::write(&icon_file, b"png").expect("write dummy icon file");

        let mut record = NotificationRecord {
            id: 7,
            app_name: "IconApp".to_owned(),
            app_icon: "  dialog-information\x07\n ".to_owned(),
            image_path: None,
            image_data: None,
            summary: "Summary".to_owned(),
            body: "Body".to_owned(),
            actions: Vec::new(),
            urgency: Urgency::Normal,
            expire_timeout_ms: None,
            created_at_ms: 1_000,
            expires_at_ms: None,
        };

        let card_with_icon = format_notification_card(&record, MIN_CARD_WIDTH_PX);
        assert_eq!(
            card_with_icon.app_icon.as_deref(),
            Some("dialog-information")
        );

        record.app_icon = " \t\r\n\x07 ".to_owned();
        let card_without_icon = format_notification_card(&record, MIN_CARD_WIDTH_PX);
        assert_eq!(card_without_icon.app_icon, None);

        assert_eq!(resolve_notification_icon("   "), None);
        assert_eq!(
            resolve_notification_icon("dialog-warning"),
            Some(NotificationIconSource::ThemeName(
                "dialog-warning".to_owned()
            ))
        );
        assert_eq!(
            resolve_notification_icon(icon_file.to_str().expect("utf8 path")),
            Some(NotificationIconSource::FilePath(icon_file.clone()))
        );
        let missing_abs = temp_dir.join("does-not-exist.png");
        assert_eq!(
            resolve_notification_icon(missing_abs.to_str().expect("utf8 path")),
            Some(NotificationIconSource::ThemeName(
                missing_abs.to_string_lossy().into_owned()
            ))
        );

        assert_eq!(max_actions_per_row(320), 2);
        assert_eq!(max_actions_per_row(360), 2);
        assert_eq!(max_actions_per_row(420), 3);

        assert!(NOTIFICATIONS_CSS.contains(".notification-actions"));
        assert!(NOTIFICATIONS_CSS.contains("flowbox"));
        assert!(NOTIFICATIONS_CSS.contains("flowboxchild"));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn notification_icon_precedence_expiry_delay_and_history_drawer_formatting() {
        let temp_dir = unique_temp_dir("tycho-notifications-5as-test");
        let icon_file = temp_dir.join("hint-icon.png");
        fs::write(&icon_file, b"png").expect("write dummy hint icon");
        let file_uri = format!("file://{}", icon_file.display());

        let rgba_img = NotificationImageData {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        };

        // 1. Freedesktop 1.2 icon precedence: image_data > image_path > app_icon.
        let mut record = NotificationRecord {
            id: 10,
            app_name: "PrecedenceApp".to_owned(),
            app_icon: "dialog-information".to_owned(),
            image_path: Some(file_uri),
            image_data: Some(rgba_img.clone()),
            summary: "Icon test".to_owned(),
            body: "Body".to_owned(),
            actions: Vec::new(),
            urgency: Urgency::Normal,
            expire_timeout_ms: None,
            created_at_ms: 1_000,
            expires_at_ms: None,
        };
        assert_eq!(
            resolve_notification_icon_for_record(&record),
            Some(NotificationIconSource::RgbaImage(rgba_img.clone()))
        );
        let formatted_rgba = format_notification_card(&record, MIN_CARD_WIDTH_PX);
        assert_eq!(
            formatted_rgba.icon,
            Some(NotificationIconSource::RgbaImage(rgba_img))
        );

        // Drop image_data -> image_path with file:// URI wins over app_icon.
        record.image_data = None;
        assert_eq!(
            resolve_notification_icon_for_record(&record),
            Some(NotificationIconSource::FilePath(icon_file.clone()))
        );

        // Drop image_path -> app_icon fallback.
        record.image_path = None;
        assert_eq!(
            resolve_notification_icon_for_record(&record),
            Some(NotificationIconSource::ThemeName(
                "dialog-information".to_owned()
            ))
        );

        // Empty app_icon -> None.
        record.app_icon.clear();
        assert_eq!(resolve_notification_icon_for_record(&record), None);

        // 2. One-shot expiry delay calculation (0 Hz when idle).
        assert_eq!(next_expiry_delay_ms(None, 5_000), None);
        assert_eq!(next_expiry_delay_ms(Some(4_500), 5_000), Some(1));
        assert_eq!(next_expiry_delay_ms(Some(5_000), 5_000), Some(1));
        assert_eq!(next_expiry_delay_ms(Some(8_750), 5_000), Some(3_750));

        // 3. History drawer formatting: newest-first and narrow-width bounded truncation.
        assert!(format_history_drawer_cards(&[], MIN_CARD_WIDTH_PX).is_empty());

        let older = NotificationRecord {
            id: 1,
            app_name: "OlderApp".to_owned(),
            app_icon: "mail-unread".to_owned(),
            image_path: None,
            image_data: None,
            summary: "Older summary".to_owned(),
            body: "Older body".to_owned(),
            actions: Vec::new(),
            urgency: Urgency::Low,
            expire_timeout_ms: Some(3_000),
            created_at_ms: 1_000,
            expires_at_ms: Some(4_000),
        };
        let newer = NotificationRecord {
            id: 2,
            app_name: "VeryLongNewestApplicationNameForHistoryDrawer".to_owned(),
            app_icon: String::new(),
            image_path: Some(icon_file.to_string_lossy().into_owned()),
            image_data: None,
            summary: format!("{}\n\t{}", "N".repeat(100), "M".repeat(60)),
            body: format!("{}\r\n\x07{}", "D".repeat(200), "E".repeat(200)),
            actions: Vec::new(),
            urgency: Urgency::Critical,
            expire_timeout_ms: None,
            created_at_ms: 2_000,
            expires_at_ms: None,
        };

        let drawer_cards = format_history_drawer_cards(&[older, newer], MIN_CARD_WIDTH_PX);
        assert_eq!(drawer_cards.len(), 2);
        assert_eq!(drawer_cards[0].id, 2);
        assert_eq!(drawer_cards[1].id, 1);
        assert_eq!(drawer_cards[0].urgency_class, "urgency-critical");
        assert_eq!(
            drawer_cards[0].icon,
            Some(NotificationIconSource::FilePath(icon_file))
        );
        assert!(drawer_cards[0].summary.chars().count() <= 40);
        assert!(drawer_cards[0].summary.ends_with("..."));
        assert!(!drawer_cards[0]
            .summary
            .chars()
            .any(|c| c.is_ascii_control()));
        assert!(drawer_cards[0].body.chars().count() <= 120);
        assert!(drawer_cards[0].body.ends_with("..."));
        assert!(!drawer_cards[0].body.chars().any(|c| c.is_ascii_control()));

        assert!(NOTIFICATIONS_CSS.contains(".tycho-notifications-history"));
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
