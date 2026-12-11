use std::env;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{
    ActionRunner, PowerAction, PowerActionDescriptor, PowerDispatcher, PowerError,
    PowerSessionConfig,
};

/// Wayland layer-shell namespace for the power popup surface.
pub const MENU_NAMESPACE: &str = "tycho-power-session";

/// Minimum popup width in logical pixels.
pub const MIN_MENU_WIDTH_PX: i32 = 230;

/// Maximum popup width in logical pixels.
pub const MAX_MENU_WIDTH_PX: i32 = 360;

/// Top margin from the output edge in logical pixels.
pub const MENU_MARGIN_TOP_PX: i32 = 4;

/// Right margin from the output edge in logical pixels.
pub const MENU_MARGIN_RIGHT_PX: i32 = 6;

/// Grace period in milliseconds before focus loss dismisses the popup.
pub const FOCUS_OUT_GRACE_MS: u64 = 200;

/// Zero-animation GTK 4 stylesheet for the power popup surface.
pub const POWER_MENU_CSS: &str = r#"
window,
.tycho-power-frame,
.power-item,
.power-item.danger,
.power-confirm-box,
.power-confirm-label,
separator {
    transition: none;
    animation: none;
}

window {
    background-color: transparent;
}

.tycho-power-frame {
    background-color: #181a1f;
    color: #e6e9ef;
    border: 1px solid #353b45;
    border-radius: 6px;
}

.power-item {
    background-color: transparent;
    color: #e6e9ef;
    border: none;
    border-radius: 4px;
    padding: 8px 12px;
}

.power-item:hover,
.power-item:focus {
    background-color: #282d36;
}

.power-item.danger {
    color: #f38ba8;
}

.power-item.danger:hover,
.power-item.danger:focus {
    background-color: #3c222a;
    color: #ff9db8;
}

.power-confirm-label {
    color: #e6e9ef;
    padding: 4px 6px;
}

separator {
    background-color: #2c313c;
    min-height: 1px;
    margin: 2px 4px;
}
"#;

/// Ordered entry rendered inside the power popup menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    Action(PowerActionDescriptor),
    Separator,
}

/// Builds the canonical ordered menu entries for the given configuration.
pub fn build_menu_items(config: &PowerSessionConfig) -> Vec<MenuEntry> {
    let mut entries = vec![
        MenuEntry::Action(PowerAction::Lock.descriptor()),
        MenuEntry::Action(PowerAction::Suspend.descriptor()),
        MenuEntry::Action(PowerAction::Logout.descriptor()),
        MenuEntry::Separator,
        MenuEntry::Action(PowerAction::Reboot.descriptor()),
        MenuEntry::Action(PowerAction::Shutdown.descriptor()),
    ];

    if config.full_power_menu_command.is_some() {
        entries.push(MenuEntry::Separator);
        entries.push(MenuEntry::Action(PowerAction::FullPowerMenu.descriptor()));
    }

    entries
}

/// Resolves the default single-instance toggle Unix socket path.
pub fn default_toggle_socket_path() -> PathBuf {
    if let Some(runtime_dir) = env::var_os("XDG_RUNTIME_DIR").filter(|val| !val.is_empty()) {
        return PathBuf::from(runtime_dir).join("tycho-power-session.sock");
    }

    let uid_or_pid = env::var("UID")
        .ok()
        .filter(|val| !val.trim().is_empty())
        .unwrap_or_else(|| std::process::id().to_string());

    env::temp_dir().join(format!("tycho-power-session-{uid_or_pid}.sock"))
}

/// Toolkit-independent key classification for menu keyboard handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    Escape,
    Return,
    Space,
    Up,
    Down,
    Other,
}

/// Action to take in response to a [`MenuKey`] press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuDisposition {
    Close,
    ActivateFocused,
    NavigateNext,
    NavigatePrev,
    Ignore,
}

/// Active view rendered inside the power popup menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuViewState {
    List,
    Confirm(PowerAction),
}

/// Decision made when activating a power menu action item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuActivationResult {
    Execute(PowerAction),
    PromptConfirm(PowerAction),
}

/// Decides whether activating `action` executes immediately or prompts for in-popup confirmation.
pub const fn decide_menu_activation(
    action: PowerAction,
    confirm_destructive: bool,
) -> MenuActivationResult {
    if confirm_destructive && action.requires_confirmation() {
        MenuActivationResult::PromptConfirm(action)
    } else {
        MenuActivationResult::Execute(action)
    }
}

/// Formats the in-popup confirmation prompt text for a destructive action.
pub fn confirmation_prompt_text(action: PowerAction) -> String {
    format!("Confirm {}?", action.descriptor().label)
}

/// Performs wrapping cyclic stepping over `0..len`, returning `None` when `len == 0`.
pub fn step_focus_index(current: Option<usize>, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }

    let len_i128 = len as i128;
    let next = match current {
        Some(idx) => ((idx % len) as i128 + delta as i128).rem_euclid(len_i128) as usize,
        None => {
            if delta < 0 {
                (delta as i128).rem_euclid(len_i128) as usize
            } else {
                0
            }
        }
    };
    Some(next)
}

/// Maps a pressed [`MenuKey`] to its menu disposition.
pub fn handle_menu_key(key: MenuKey) -> MenuDisposition {
    match key {
        MenuKey::Escape => MenuDisposition::Close,
        MenuKey::Return | MenuKey::Space => MenuDisposition::ActivateFocused,
        MenuKey::Down => MenuDisposition::NavigateNext,
        MenuKey::Up => MenuDisposition::NavigatePrev,
        MenuKey::Other => MenuDisposition::Ignore,
    }
}

/// Returns `true` when focus loss should dismiss the popup (strictly after `FOCUS_OUT_GRACE_MS`).
pub fn should_close_on_focus_loss(elapsed: Duration) -> bool {
    elapsed > Duration::from_millis(FOCUS_OUT_GRACE_MS)
}

/// Formats a deterministic multi-line dry-run summary for `--menu --dry-run`.
pub fn format_menu_dry_run_summary(
    config: &PowerSessionConfig,
    toggle_socket: &Path,
    compositor_socket: Option<&Path>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "namespace: {MENU_NAMESPACE}");
    let _ = writeln!(out, "layer: top");
    let _ = writeln!(out, "anchors: top|right");
    let _ = writeln!(
        out,
        "margins: top={MENU_MARGIN_TOP_PX}px right={MENU_MARGIN_RIGHT_PX}px"
    );
    let _ = writeln!(out, "width: {MIN_MENU_WIDTH_PX}..{MAX_MENU_WIDTH_PX}");
    let _ = writeln!(out, "toggle_socket: {}", toggle_socket.display());
    let _ = writeln!(
        out,
        "compositor_socket: {}",
        compositor_socket
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<unset>".to_owned())
    );
    let _ = writeln!(out, "entries:");

    for entry in build_menu_items(config) {
        match entry {
            MenuEntry::Action(desc) => {
                let _ = writeln!(out, "  - {} ({})", desc.id, desc.label);
            }
            MenuEntry::Separator => {
                let _ = writeln!(out, "  - ---");
            }
        }
    }

    out
}

/// Executes a menu action deferred until after the popup window and toggle socket have closed.
pub fn run_deferred_menu_action<R: ActionRunner>(
    selected: Option<PowerAction>,
    dispatcher: &mut PowerDispatcher<R>,
    compositor_socket: Option<&Path>,
) -> Result<(), PowerError> {
    match selected {
        Some(action) => dispatcher.execute_action(action, compositor_socket),
        None => Ok(()),
    }
}

/// Runs the GTK 4 + `gtk4-layer-shell` power popup menu.
#[cfg(feature = "gtk4-ui")]
pub fn run_power_menu(
    config: PowerSessionConfig,
    compositor_socket: Option<PathBuf>,
    toggle_socket: PathBuf,
    dry_run: bool,
) -> Result<(), PowerError> {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::rc::Rc;
    use std::str::FromStr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use gtk4::prelude::*;
    use gtk4::{gdk, glib, pango};
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

    use crate::{acquire_or_toggle, SystemActionRunner};

    thread_local! {
        static ACTIVE_WINDOW: RefCell<Option<glib::WeakRef<gtk4::Window>>> = const { RefCell::new(None) };
    }

    fn close_active_window() {
        ACTIVE_WINDOW.with(|slot| {
            if let Some(window) = slot.borrow().as_ref().and_then(glib::WeakRef::upgrade) {
                window.close();
            }
        });
    }

    fn clear_active_window() {
        ACTIVE_WINDOW.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }

    struct MenuDryRunRunner {
        platform_profile_choices_sysfs_path: PathBuf,
    }

    impl ActionRunner for MenuDryRunRunner {
        fn run_output(&mut self, program: &str, args: &[&str]) -> Result<String, PowerError> {
            eprintln!("[dry-run] run: {program} {}", args.join(" "));
            Ok(String::new())
        }

        fn spawn_detached(&mut self, program: &str, args: &[&str]) -> Result<(), PowerError> {
            eprintln!("[dry-run] spawn: {program} {}", args.join(" "));
            Ok(())
        }

        fn exit_compositor(&mut self, socket_path: &Path) -> Result<(), PowerError> {
            eprintln!(
                "[dry-run] ipc ExitSession -> {}",
                socket_path.to_string_lossy()
            );
            Ok(())
        }

        fn read_file(&mut self, path: &Path) -> Result<String, PowerError> {
            eprintln!("[dry-run] read: {}", path.display());
            if path == self.platform_profile_choices_sysfs_path
                || path.ends_with("platform_profile_choices")
            {
                Ok("performance balanced low-power\n".to_owned())
            } else {
                Ok("balanced\n".to_owned())
            }
        }

        fn write_file(&mut self, path: &Path, content: &str) -> Result<(), PowerError> {
            eprintln!("[dry-run] write: {} <- {}", path.display(), content.trim());
            Ok(())
        }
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

    gtk4::init().map_err(|err| PowerError::Io(io::Error::other(err.to_string())))?;

    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }

    let provider = gtk4::CssProvider::new();
    provider.load_from_data(POWER_MENU_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let window = gtk4::Window::builder()
        .title("Power")
        .decorated(false)
        .resizable(false)
        .build();

    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_namespace(Some(MENU_NAMESPACE));
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Right, true);
    window.set_margin(Edge::Top, MENU_MARGIN_TOP_PX);
    window.set_margin(Edge::Right, MENU_MARGIN_RIGHT_PX);
    window.set_keyboard_mode(KeyboardMode::Exclusive);

    let root = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(4)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .width_request(MIN_MENU_WIDTH_PX)
        .hexpand(false)
        .build();
    root.add_css_class("tycho-power-frame");

    let inner = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(3)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();

    let selected_action: Rc<Cell<Option<PowerAction>>> = Rc::new(Cell::new(None));
    let view_state: Rc<Cell<MenuViewState>> = Rc::new(Cell::new(MenuViewState::List));
    let last_list_focus: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let confirm_destructive = config.confirm_destructive_actions;

    let confirm_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(8)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .visible(false)
        .build();
    confirm_box.add_css_class("power-confirm-box");

    let confirm_label = gtk4::Label::new(None);
    confirm_label.add_css_class("power-confirm-label");
    confirm_label.set_xalign(0.0);
    confirm_label.set_wrap(true);
    confirm_label.set_wrap_mode(pango::WrapMode::WordChar);
    confirm_label.set_max_width_chars(24);

    let confirm_actions = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .homogeneous(true)
        .build();

    let cancel_btn = gtk4::Button::builder()
        .label("Cancel")
        .has_frame(false)
        .hexpand(true)
        .build();
    cancel_btn.add_css_class("power-item");

    let confirm_btn = gtk4::Button::builder()
        .label("Confirm")
        .has_frame(false)
        .hexpand(true)
        .build();
    confirm_btn.add_css_class("power-item");
    confirm_btn.add_css_class("danger");

    confirm_actions.append(&cancel_btn);
    confirm_actions.append(&confirm_btn);
    confirm_box.append(&confirm_label);
    confirm_box.append(&confirm_actions);

    let mut list_buttons: Vec<gtk4::Button> = Vec::new();
    let entries = build_menu_items(&config);
    for entry in entries {
        match entry {
            MenuEntry::Separator => {
                inner.append(&gtk4::Separator::new(gtk4::Orientation::Horizontal));
            }
            MenuEntry::Action(desc) => {
                let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
                let icon = gtk4::Image::from_icon_name(desc.icon_name);
                icon.set_pixel_size(16);

                let label = gtk4::Label::new(Some(desc.label));
                label.set_xalign(0.0);
                label.set_hexpand(true);
                label.set_ellipsize(pango::EllipsizeMode::End);
                label.set_max_width_chars(28);

                row.append(&icon);
                row.append(&label);

                let button = gtk4::Button::builder().has_frame(false).build();
                button.add_css_class("power-item");
                if desc.danger {
                    button.add_css_class("danger");
                }
                button.set_child(Some(&row));

                let button_idx = list_buttons.len();
                let action_id = desc.id;
                let selected_slot = Rc::clone(&selected_action);
                let view_slot = Rc::clone(&view_state);
                let focus_slot = Rc::clone(&last_list_focus);
                let inner_ref = inner.clone();
                let confirm_box_ref = confirm_box.clone();
                let confirm_label_ref = confirm_label.clone();
                let cancel_btn_ref = cancel_btn.clone();
                let window_weak = window.downgrade();

                button.connect_clicked(move |_| {
                    focus_slot.set(button_idx);
                    match PowerAction::from_str(action_id) {
                        Ok(action) => match decide_menu_activation(action, confirm_destructive) {
                            MenuActivationResult::Execute(action) => {
                                if selected_slot.get().is_none() {
                                    selected_slot.set(Some(action));
                                }
                                if let Some(win) = window_weak.upgrade() {
                                    win.close();
                                }
                            }
                            MenuActivationResult::PromptConfirm(action) => {
                                inner_ref.set_visible(false);
                                confirm_label_ref.set_text(&confirmation_prompt_text(action));
                                confirm_box_ref.set_visible(true);
                                view_slot.set(MenuViewState::Confirm(action));
                                cancel_btn_ref.grab_focus();
                            }
                        },
                        Err(_) => {
                            eprintln!("error: unknown power action `{action_id}`");
                            if let Some(win) = window_weak.upgrade() {
                                win.close();
                            }
                        }
                    }
                });

                list_buttons.push(button.clone());
                inner.append(&button);
            }
        }
    }

    {
        let inner_ref = inner.clone();
        let confirm_box_ref = confirm_box.clone();
        let view_slot = Rc::clone(&view_state);
        let focus_slot = Rc::clone(&last_list_focus);
        let list_buttons_ref = list_buttons.clone();
        cancel_btn.connect_clicked(move |_| {
            confirm_box_ref.set_visible(false);
            inner_ref.set_visible(true);
            view_slot.set(MenuViewState::List);
            if let Some(btn) = list_buttons_ref
                .get(focus_slot.get())
                .or_else(|| list_buttons_ref.first())
            {
                btn.grab_focus();
            }
        });
    }

    {
        let selected_slot = Rc::clone(&selected_action);
        let view_slot = Rc::clone(&view_state);
        let window_weak = window.downgrade();
        confirm_btn.connect_clicked(move |_| {
            if let MenuViewState::Confirm(action) = view_slot.get() {
                if selected_slot.get().is_none() {
                    selected_slot.set(Some(action));
                }
            }
            if let Some(win) = window_weak.upgrade() {
                win.close();
            }
        });
    }

    root.append(&inner);
    root.append(&confirm_box);
    window.set_child(Some(&root));

    let key_controller = gtk4::EventControllerKey::new();
    let window_for_key = window.downgrade();
    let view_for_key = Rc::clone(&view_state);
    let focus_for_key = Rc::clone(&last_list_focus);
    let inner_for_key = inner.clone();
    let confirm_box_for_key = confirm_box.clone();
    let list_buttons_for_key = list_buttons.clone();
    let confirm_buttons_for_key = vec![cancel_btn.clone(), confirm_btn.clone()];
    key_controller.connect_key_pressed(move |_, key, _, _| {
        let mapped = match key {
            gdk::Key::Escape => MenuKey::Escape,
            gdk::Key::Return | gdk::Key::KP_Enter => MenuKey::Return,
            gdk::Key::space => MenuKey::Space,
            gdk::Key::Up => MenuKey::Up,
            gdk::Key::Down => MenuKey::Down,
            _ => MenuKey::Other,
        };
        let active_buttons: &[gtk4::Button] = match view_for_key.get() {
            MenuViewState::List => &list_buttons_for_key,
            MenuViewState::Confirm(_) => &confirm_buttons_for_key,
        };
        match handle_menu_key(mapped) {
            MenuDisposition::Close => {
                match view_for_key.get() {
                    MenuViewState::Confirm(_) => {
                        confirm_box_for_key.set_visible(false);
                        inner_for_key.set_visible(true);
                        view_for_key.set(MenuViewState::List);
                        if let Some(btn) = list_buttons_for_key
                            .get(focus_for_key.get())
                            .or_else(|| list_buttons_for_key.first())
                        {
                            btn.grab_focus();
                        }
                    }
                    MenuViewState::List => {
                        if let Some(win) = window_for_key.upgrade() {
                            win.close();
                        }
                    }
                }
                glib::Propagation::Stop
            }
            MenuDisposition::NavigateNext => {
                let current = active_buttons.iter().position(|btn| btn.has_focus());
                if let Some(next_idx) = step_focus_index(current, active_buttons.len(), 1) {
                    active_buttons[next_idx].grab_focus();
                }
                glib::Propagation::Stop
            }
            MenuDisposition::NavigatePrev => {
                let current = active_buttons.iter().position(|btn| btn.has_focus());
                if let Some(prev_idx) = step_focus_index(current, active_buttons.len(), -1) {
                    active_buttons[prev_idx].grab_focus();
                }
                glib::Propagation::Stop
            }
            MenuDisposition::ActivateFocused => {
                if let Some(btn) = active_buttons.iter().find(|btn| btn.has_focus()) {
                    btn.emit_clicked();
                }
                glib::Propagation::Stop
            }
            MenuDisposition::Ignore => glib::Propagation::Proceed,
        }
    });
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

    ACTIVE_WINDOW.with(|slot| {
        *slot.borrow_mut() = Some(window.downgrade());
    });

    window.present();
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

    let selected = selected_action.get();
    if dry_run {
        let runner = MenuDryRunRunner {
            platform_profile_choices_sysfs_path: config.platform_profile_choices_sysfs_path.clone(),
        };
        let mut dispatcher = PowerDispatcher::new(config, runner);
        run_deferred_menu_action(selected, &mut dispatcher, compositor_socket.as_deref())
    } else {
        let mut dispatcher = PowerDispatcher::new(config, SystemActionRunner);
        run_deferred_menu_action(selected, &mut dispatcher, compositor_socket.as_deref())
    }
}

/// Stub when compiled without the `gtk4-ui` feature.
#[cfg(not(feature = "gtk4-ui"))]
pub fn run_power_menu(
    _config: PowerSessionConfig,
    _compositor_socket: Option<PathBuf>,
    _toggle_socket: PathBuf,
    _dry_run: bool,
) -> Result<(), PowerError> {
    Err(PowerError::SlotUnconfigured("gtk4-ui"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_layout_and_key_disposition_tests() {
        let default_cfg = PowerSessionConfig::default();
        let default_entries = build_menu_items(&default_cfg);
        let default_actions: Vec<&str> = default_entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Action(desc) => Some(desc.id),
                MenuEntry::Separator => None,
            })
            .collect();
        let default_separators = default_entries
            .iter()
            .filter(|entry| matches!(entry, MenuEntry::Separator))
            .count();
        assert_eq!(
            default_actions,
            vec!["lock", "suspend", "logout", "reboot", "shutdown"]
        );
        assert_eq!(default_separators, 1);

        let full_cfg = PowerSessionConfig {
            full_power_menu_command: Some(vec!["wlogout".to_owned()]),
            ..PowerSessionConfig::default()
        };
        let full_entries = build_menu_items(&full_cfg);
        let full_actions: Vec<&str> = full_entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Action(desc) => Some(desc.id),
                MenuEntry::Separator => None,
            })
            .collect();
        let full_separators = full_entries
            .iter()
            .filter(|entry| matches!(entry, MenuEntry::Separator))
            .count();
        assert_eq!(
            full_actions,
            vec![
                "lock",
                "suspend",
                "logout",
                "reboot",
                "shutdown",
                "full-power-menu",
            ]
        );
        assert_eq!(full_separators, 2);

        assert_eq!(MIN_MENU_WIDTH_PX, 230);
        assert_eq!(MAX_MENU_WIDTH_PX, 360);
        assert_eq!(MENU_NAMESPACE, "tycho-power-session");
        assert_eq!(MENU_MARGIN_TOP_PX, 4);
        assert_eq!(MENU_MARGIN_RIGHT_PX, 6);
        assert_eq!(FOCUS_OUT_GRACE_MS, 200);

        let css_lower = POWER_MENU_CSS.to_ascii_lowercase();
        assert!(css_lower.contains("transition: none"));
        assert!(css_lower.contains("animation: none"));
        assert!(!css_lower.contains("sway"));
        assert!(!css_lower.contains("cosmic"));

        assert_eq!(handle_menu_key(MenuKey::Escape), MenuDisposition::Close);
        assert_eq!(
            handle_menu_key(MenuKey::Return),
            MenuDisposition::ActivateFocused
        );
        assert_eq!(
            handle_menu_key(MenuKey::Space),
            MenuDisposition::ActivateFocused
        );
        assert_eq!(
            handle_menu_key(MenuKey::Down),
            MenuDisposition::NavigateNext
        );
        assert_eq!(handle_menu_key(MenuKey::Up), MenuDisposition::NavigatePrev);
        assert_eq!(handle_menu_key(MenuKey::Other), MenuDisposition::Ignore);

        assert!(!should_close_on_focus_loss(Duration::from_millis(0)));
        assert!(!should_close_on_focus_loss(Duration::from_millis(
            FOCUS_OUT_GRACE_MS
        )));
        assert!(should_close_on_focus_loss(Duration::from_millis(
            FOCUS_OUT_GRACE_MS + 1
        )));

        let long_toggle_socket = PathBuf::from(
            "/tmp/tycho-very-long-runtime-directory-name-for-layout-check/nested/tycho-power-session.sock",
        );
        let summary = format_menu_dry_run_summary(
            &full_cfg,
            &long_toggle_socket,
            Some(Path::new("/tmp/tycho-compositor.sock")),
        );
        assert!(summary.contains("layer: top"));
        assert!(summary.contains("anchors: top|right"));
        assert!(summary.contains("width: 230..360"));
        assert!(summary.contains(&long_toggle_socket.display().to_string()));
        assert!(summary.contains("/tmp/tycho-compositor.sock"));
        assert!(summary.contains("lock (Lock Screen)"));
        assert!(summary.contains("full-power-menu (Full Power Screen)"));
    }

    #[derive(Debug, Default)]
    struct MockRunner {
        calls: Vec<(String, String, Vec<String>)>,
    }

    impl ActionRunner for MockRunner {
        fn run_output(&mut self, program: &str, args: &[&str]) -> Result<String, PowerError> {
            self.calls.push((
                "run_output".to_owned(),
                program.to_owned(),
                args.iter().map(|s| (*s).to_owned()).collect(),
            ));
            Ok(String::new())
        }

        fn spawn_detached(&mut self, program: &str, args: &[&str]) -> Result<(), PowerError> {
            self.calls.push((
                "spawn_detached".to_owned(),
                program.to_owned(),
                args.iter().map(|s| (*s).to_owned()).collect(),
            ));
            Ok(())
        }

        fn exit_compositor(&mut self, socket_path: &Path) -> Result<(), PowerError> {
            self.calls.push((
                "exit_compositor".to_owned(),
                socket_path.display().to_string(),
                Vec::new(),
            ));
            Ok(())
        }
    }

    #[test]
    fn deferred_menu_action_executes_only_when_selected() {
        let mut dispatcher =
            PowerDispatcher::new(PowerSessionConfig::default(), MockRunner::default());
        run_deferred_menu_action(None, &mut dispatcher, None).expect("None is a no-op");
        assert!(dispatcher.runner().calls.is_empty());

        run_deferred_menu_action(Some(PowerAction::Suspend), &mut dispatcher, None)
            .expect("Suspend executes systemctl suspend");
        assert_eq!(
            dispatcher.runner().calls,
            vec![(
                "run_output".to_owned(),
                "systemctl".to_owned(),
                vec!["suspend".to_owned()],
            )]
        );

        let sock = Path::new("/tmp/tycho-compositor-test.sock");
        run_deferred_menu_action(Some(PowerAction::Logout), &mut dispatcher, Some(sock))
            .expect("Logout executes exit_compositor");
        assert_eq!(
            dispatcher.runner().calls,
            vec![
                (
                    "run_output".to_owned(),
                    "systemctl".to_owned(),
                    vec!["suspend".to_owned()],
                ),
                (
                    "exit_compositor".to_owned(),
                    sock.display().to_string(),
                    Vec::new(),
                ),
            ]
        );
    }

    #[test]
    fn menu_confirmation_flow_and_wrap_focus_navigation() {
        for destructive in [
            PowerAction::Suspend,
            PowerAction::Reboot,
            PowerAction::Shutdown,
        ] {
            assert_eq!(
                decide_menu_activation(destructive, true),
                MenuActivationResult::PromptConfirm(destructive)
            );
            assert_eq!(
                decide_menu_activation(destructive, false),
                MenuActivationResult::Execute(destructive)
            );
        }

        for non_destructive in [
            PowerAction::Lock,
            PowerAction::Logout,
            PowerAction::FullPowerMenu,
        ] {
            assert_eq!(
                decide_menu_activation(non_destructive, true),
                MenuActivationResult::Execute(non_destructive)
            );
            assert_eq!(
                decide_menu_activation(non_destructive, false),
                MenuActivationResult::Execute(non_destructive)
            );
        }

        assert_eq!(
            confirmation_prompt_text(PowerAction::Suspend),
            "Confirm Suspend?"
        );
        assert_eq!(
            confirmation_prompt_text(PowerAction::Reboot),
            "Confirm Reboot?"
        );
        assert_eq!(
            confirmation_prompt_text(PowerAction::Shutdown),
            "Confirm Shut Down?"
        );

        assert_eq!(step_focus_index(None, 0, 1), None);
        assert_eq!(step_focus_index(Some(0), 0, -1), None);

        assert_eq!(step_focus_index(None, 5, 1), Some(0));
        assert_eq!(step_focus_index(None, 5, -1), Some(4));

        assert_eq!(step_focus_index(Some(0), 5, 1), Some(1));
        assert_eq!(step_focus_index(Some(4), 5, 1), Some(0));
        assert_eq!(step_focus_index(Some(0), 5, -1), Some(4));
        assert_eq!(step_focus_index(Some(2), 5, -1), Some(1));

        assert_eq!(step_focus_index(Some(0), 2, 1), Some(1));
        assert_eq!(step_focus_index(Some(1), 2, 1), Some(0));
        assert_eq!(step_focus_index(Some(0), 2, -1), Some(1));
        assert_eq!(step_focus_index(Some(1), 2, -1), Some(0));

        assert_eq!(step_focus_index(Some(0), 1, 1), Some(0));
        assert_eq!(step_focus_index(Some(0), 1, -1), Some(0));
    }
}
