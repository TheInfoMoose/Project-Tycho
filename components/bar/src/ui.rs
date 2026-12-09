use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::{format_bar_summary, BarConfig, BarError, BarPosition, BarSnapshot, MIN_BAR_WIDTH_PX};

/// Wayland layer-shell namespace for the `tycho-bar` panel surface.
pub const BAR_NAMESPACE: &str = "tycho-bar";

/// Wide reference viewport width (in logical pixels) used in `--dry-run` layout summaries.
const WIDE_BAR_WIDTH_PX: u32 = 1920;

/// Zero-animation GTK 4 stylesheet for the status bar panel.
pub const BAR_CSS: &str = r#"
window,
.tycho-bar-root,
.bar-left,
.bar-workspaces,
.bar-focused-title,
.bar-clock,
.bar-right,
.bar-tray,
.bar-btn,
.workspace-btn,
.tray-btn,
.power-menu-btn,
.status-muted,
.status-alert,
button,
label {
    transition: none;
    animation: none;
}

window,
.tycho-bar-root {
    background-color: #181a1f;
    color: #e6e9ef;
    font-size: 13px;
}

.tycho-bar-root {
    border-bottom: 1px solid #2c313c;
    padding: 0 6px;
}

.bar-btn,
.workspace-btn,
.tray-btn,
.power-menu-btn {
    background-color: transparent;
    color: #e6e9ef;
    border: 1px solid transparent;
    border-radius: 4px;
    padding: 2px 8px;
    min-height: 22px;
}

.bar-btn:hover,
.workspace-btn:hover,
.tray-btn:hover,
.power-menu-btn:hover {
    background-color: #282d36;
}

.workspace-btn {
    min-width: 24px;
    padding: 2px 6px;
    color: #a6adc8;
}

.workspace-btn.active {
    background-color: #3b82f6;
    color: #ffffff;
    border-color: #60a5fa;
    font-weight: 600;
}

.bar-focused-title {
    color: #cbd5e1;
    padding: 0 6px;
}

.bar-clock {
    color: #f8fafc;
    font-weight: 600;
    padding: 0 8px;
}

.status-muted {
    color: #7f849c;
}

.status-alert {
    color: #f38ba8;
    border-color: #5c2a36;
}

.power-menu-btn {
    color: #f38ba8;
}

.power-menu-btn:hover {
    background-color: #3c222a;
    color: #ff9db8;
}
"#;

/// Computes the canonical edge name and layer-shell anchor summary for `position`.
#[must_use]
pub fn compute_bar_anchors(position: BarPosition) -> (&'static str, &'static str) {
    match position {
        BarPosition::Top => ("top", "left|right|top"),
        BarPosition::Bottom => ("bottom", "left|right|bottom"),
    }
}

/// Resolves the effective bar width in logical pixels from window allocation, monitor geometry, or wide fallback.
#[must_use]
pub fn resolve_effective_bar_width(allocated_width: i32, monitor_width: Option<i32>) -> u32 {
    if let Ok(width) = u32::try_from(allocated_width) {
        if width > 0 {
            return width;
        }
    }
    if let Some(width) = monitor_width.and_then(|w| u32::try_from(w).ok()) {
        if width > 0 {
            return width;
        }
    }
    WIDE_BAR_WIDTH_PX
}

/// Formats a deterministic multi-line dry-run layout and binding summary for `--dry-run`.
#[must_use]
pub fn format_bar_dry_run_summary(
    config: &BarConfig,
    snapshot: &BarSnapshot,
    compositor_socket: Option<&Path>,
) -> String {
    let (edge, anchors) = compute_bar_anchors(config.position);
    let narrow = format_bar_summary(snapshot, MIN_BAR_WIDTH_PX, config.max_title_chars);
    let wide = format_bar_summary(snapshot, WIDE_BAR_WIDTH_PX, config.max_title_chars);

    let mut out = String::new();
    let _ = writeln!(out, "namespace: {BAR_NAMESPACE}");
    let _ = writeln!(out, "layer: top");
    let _ = writeln!(out, "position: {edge}");
    let _ = writeln!(out, "anchors: {anchors}");
    let _ = writeln!(out, "exclusive_zone: auto");
    let _ = writeln!(out, "height_px: {}", config.height_px);
    let _ = writeln!(
        out,
        "compositor_socket: {}",
        compositor_socket
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "<unset>".to_owned())
    );
    let _ = writeln!(
        out,
        "sni_tray: enabled={} count={}",
        config.show_sni_tray,
        snapshot.tray_items.len()
    );
    let _ = writeln!(out, "labels (800px):");
    let _ = writeln!(out, "  workspaces: {}", narrow.workspaces_summary);
    let _ = writeln!(out, "  focused_title: {}", narrow.focused_title);
    let _ = writeln!(out, "  clock: {}", narrow.clock);
    let _ = writeln!(out, "  network: {}", narrow.network);
    let _ = writeln!(out, "  audio: {}", narrow.audio);
    let _ = writeln!(out, "  power: {}", narrow.power);
    let _ = writeln!(out, "  tray: {}", narrow.tray_summary);
    let _ = writeln!(out, "labels (1920px):");
    let _ = writeln!(out, "  workspaces: {}", wide.workspaces_summary);
    let _ = writeln!(out, "  focused_title: {}", wide.focused_title);
    let _ = writeln!(out, "  clock: {}", wide.clock);
    let _ = writeln!(out, "  network: {}", wide.network);
    let _ = writeln!(out, "  audio: {}", wide.audio);
    let _ = writeln!(out, "  power: {}", wide.power);
    let _ = writeln!(out, "  tray: {}", wide.tray_summary);
    let _ = writeln!(out, "quick_actions:");
    let _ = writeln!(out, "  - launcher: {} launcher", config.slot_launch_command);
    let _ = writeln!(out, "  - network-settings: {} gui", config.control_command);
    let _ = writeln!(
        out,
        "  - bluetooth-tui: {} --in-terminal bluetooth",
        config.slot_launch_command
    );
    let _ = writeln!(
        out,
        "  - audio-mixer: {} --in-terminal mixer",
        config.slot_launch_command
    );
    let _ = writeln!(
        out,
        "  - system-monitor: {} --in-terminal system_monitor",
        config.slot_launch_command
    );
    let _ = writeln!(
        out,
        "  - power-menu: {} --menu",
        config.power_session_command
    );

    out
}

/// Runs the GTK 4 + `gtk4-layer-shell` status bar UI.
#[cfg(feature = "gtk4-ui")]
pub fn run_bar_ui(config: BarConfig, compositor_socket: Option<PathBuf>) -> Result<(), BarError> {
    use std::cell::{Cell, RefCell};
    use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use gtk4::prelude::*;
    use gtk4::{gdk, gio, glib, pango};
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
    use serde::Deserialize;

    use crate::sni::{spawn_sni_watcher, SniState, SniStatus};
    use crate::{
        collect_bar_snapshot, format_bluetooth_label, format_clock_safe, truncate_label,
        BarBackend, QuickAction, SystemBarBackend, IPC_PROTOCOL_VERSION, IPC_SOCKET_ENV,
        MAX_IPC_LINE_BYTES,
    };

    #[derive(Debug, Deserialize)]
    enum WireIpcEvent {
        #[serde(rename = "WorkspaceChanged")]
        Workspace {},
        #[serde(rename = "FocusChanged")]
        Focus {},
        #[serde(rename = "OutputsChanged")]
        Outputs,
        #[serde(rename = "ModifiersChanged")]
        Modifiers {},
    }

    #[derive(Clone)]
    struct BarWidgets {
        workspaces_box: gtk4::Box,
        focused_label: gtk4::Label,
        clock_label: gtk4::Label,
        tray_box: gtk4::Box,
        network_btn: gtk4::Button,
        bluetooth_btn: gtk4::Button,
        audio_mute_btn: gtk4::Button,
        power_btn: gtk4::Button,
    }

    fn spawn_worker<T, F, C>(work: F, on_done: C)
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
        C: FnOnce(Option<T>) + 'static,
    {
        glib::MainContext::default().spawn_local(async move {
            let outcome = gio::spawn_blocking(work).await.ok();
            on_done(outcome);
        });
    }

    fn set_class(widget: &impl IsA<gtk4::Widget>, class: &str, enabled: bool) {
        if enabled {
            widget.add_css_class(class);
        } else {
            widget.remove_css_class(class);
        }
    }

    fn resolve_event_socket(override_path: Option<&Path>) -> Option<PathBuf> {
        if let Some(path) = override_path {
            return Some(path.to_path_buf());
        }
        std::env::var_os(IPC_SOCKET_ENV)
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
    }

    fn sleep_interruptible(stop: &AtomicBool, total: Duration) {
        let mut remaining = total;
        let step = Duration::from_millis(100);
        while !remaining.is_zero() && !stop.load(Ordering::Acquire) {
            let chunk = remaining.min(step);
            thread::sleep(chunk);
            remaining = remaining.saturating_sub(chunk);
        }
    }

    fn spawn_compositor_event_listener(
        compositor_socket: Option<PathBuf>,
        stop: Arc<AtomicBool>,
        on_event: impl Fn() + Send + Sync + 'static,
    ) {
        let on_event = Arc::new(on_event);
        if let Err(err) = thread::Builder::new()
            .name("tycho-bar-ipc-events".to_owned())
            .spawn(move || {
                let mut backoff = Duration::from_millis(250);
                let max_backoff = Duration::from_secs(5);
                let subscribe_payload = format!(
                    "{{\"version\":{IPC_PROTOCOL_VERSION},\"command\":\"SubscribeEvents\"}}\n"
                );

                while !stop.load(Ordering::Acquire) {
                    let Some(socket_path) = resolve_event_socket(compositor_socket.as_deref())
                    else {
                        sleep_interruptible(&stop, backoff);
                        backoff = (backoff * 2).min(max_backoff);
                        continue;
                    };

                    let Ok(mut stream) = UnixStream::connect(&socket_path) else {
                        sleep_interruptible(&stop, backoff);
                        backoff = (backoff * 2).min(max_backoff);
                        continue;
                    };

                    if stream
                        .set_write_timeout(Some(Duration::from_secs(2)))
                        .is_err()
                        || stream
                            .set_read_timeout(Some(Duration::from_millis(500)))
                            .is_err()
                    {
                        sleep_interruptible(&stop, backoff);
                        backoff = (backoff * 2).min(max_backoff);
                        continue;
                    }

                    if stream.write_all(subscribe_payload.as_bytes()).is_err()
                        || stream.flush().is_err()
                    {
                        sleep_interruptible(&stop, backoff);
                        backoff = (backoff * 2).min(max_backoff);
                        continue;
                    }

                    backoff = Duration::from_millis(250);
                    let mut reader = BufReader::new(stream);
                    while !stop.load(Ordering::Acquire) {
                        let mut line = String::new();
                        let read_result = {
                            let mut limited = (&mut reader).take((MAX_IPC_LINE_BYTES + 2) as u64);
                            limited.read_line(&mut line)
                        };
                        match read_result {
                            Ok(0) => break,
                            Ok(_) => {
                                if line.len() > MAX_IPC_LINE_BYTES + 1 {
                                    break;
                                }
                                if let Ok(
                                    WireIpcEvent::Workspace {}
                                    | WireIpcEvent::Focus {}
                                    | WireIpcEvent::Outputs,
                                ) = serde_json::from_str::<WireIpcEvent>(&line)
                                {
                                    on_event();
                                }
                            }
                            Err(err)
                                if err.kind() == ErrorKind::WouldBlock
                                    || err.kind() == ErrorKind::TimedOut =>
                            {
                                continue;
                            }
                            Err(_) => break,
                        }
                    }

                    if !stop.load(Ordering::Acquire) {
                        sleep_interruptible(&stop, backoff);
                        backoff = (backoff * 2).min(max_backoff);
                    }
                }
            })
        {
            eprintln!("warning: failed to spawn compositor event listener thread: {err}");
        }
    }

    config.validate()?;

    gtk4::init().map_err(|err| BarError::Io(io::Error::other(err.to_string())))?;

    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }

    let provider = gtk4::CssProvider::new();
    provider.load_from_data(BAR_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let window = gtk4::Window::builder()
        .title("Tycho Bar")
        .decorated(false)
        .resizable(false)
        .height_request(config.height_px)
        .build();

    window.init_layer_shell();
    window.set_layer(Layer::Top);
    window.set_namespace(Some(BAR_NAMESPACE));
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_anchor(Edge::Top, config.position == BarPosition::Top);
    window.set_anchor(Edge::Bottom, config.position == BarPosition::Bottom);
    window.auto_exclusive_zone_enable();
    window.set_keyboard_mode(KeyboardMode::None);

    let root = gtk4::CenterBox::new();
    root.add_css_class("tycho-bar-root");
    root.set_height_request(config.height_px);

    // Start region: Apps launcher, dynamic workspace pills, focused window/app label.
    let left_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    left_box.add_css_class("bar-left");

    let launcher_btn = gtk4::Button::with_label("Apps");
    launcher_btn.set_has_frame(false);
    launcher_btn.add_css_class("bar-btn");
    launcher_btn.set_tooltip_text(Some("Open Application Launcher"));
    left_box.append(&launcher_btn);

    let workspaces_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    workspaces_box.add_css_class("bar-workspaces");
    left_box.append(&workspaces_box);

    let max_title_chars_i32 = i32::try_from(config.max_title_chars).unwrap_or(48);
    let focused_label = gtk4::Label::new(None);
    focused_label.add_css_class("bar-focused-title");
    focused_label.set_xalign(0.0);
    focused_label.set_ellipsize(pango::EllipsizeMode::End);
    focused_label.set_max_width_chars(max_title_chars_i32);
    left_box.append(&focused_label);

    // Center region: live local clock.
    let initial_clock = format_clock_safe(&config.clock_format);
    let clock_label = gtk4::Label::new(Some(&initial_clock));
    clock_label.add_css_class("bar-clock");

    // End region: SNI tray + quick-access controls.
    let right_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    right_box.add_css_class("bar-right");

    let tray_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 4);
    tray_box.add_css_class("bar-tray");
    if config.show_sni_tray {
        right_box.append(&tray_box);
    }

    let network_btn = gtk4::Button::with_label("Net: --");
    network_btn.set_has_frame(false);
    network_btn.add_css_class("bar-btn");
    network_btn.set_tooltip_text(Some("Open Network Settings (tycho-control)"));
    right_box.append(&network_btn);

    let bluetooth_btn = gtk4::Button::with_label("BT");
    bluetooth_btn.set_has_frame(false);
    bluetooth_btn.add_css_class("bar-btn");
    bluetooth_btn.set_tooltip_text(Some("Open Bluetooth TUI (bluetui)"));
    right_box.append(&bluetooth_btn);

    let audio_mute_btn = gtk4::Button::with_label("Vol: --");
    audio_mute_btn.set_has_frame(false);
    audio_mute_btn.add_css_class("bar-btn");
    audio_mute_btn.set_tooltip_text(Some("Toggle Audio Mute"));
    right_box.append(&audio_mute_btn);

    let mixer_btn = gtk4::Button::with_label("Mixer");
    mixer_btn.set_has_frame(false);
    mixer_btn.add_css_class("bar-btn");
    mixer_btn.set_tooltip_text(Some("Open Audio Mixer"));
    right_box.append(&mixer_btn);

    let power_btn = gtk4::Button::with_label("Pwr: --");
    power_btn.set_has_frame(false);
    power_btn.add_css_class("bar-btn");
    power_btn.set_tooltip_text(Some("Cycle Power Profile"));
    right_box.append(&power_btn);

    let monitor_btn = gtk4::Button::with_label("Mon");
    monitor_btn.set_has_frame(false);
    monitor_btn.add_css_class("bar-btn");
    monitor_btn.set_tooltip_text(Some("Open System Monitor (btop)"));
    right_box.append(&monitor_btn);

    let power_menu_btn = gtk4::Button::with_label("Power");
    power_menu_btn.set_has_frame(false);
    power_menu_btn.add_css_class("power-menu-btn");
    power_menu_btn.set_tooltip_text(Some("Open Power Menu"));
    right_box.append(&power_menu_btn);

    root.set_start_widget(Some(&left_box));
    root.set_center_widget(Some(&clock_label));
    root.set_end_widget(Some(&right_box));
    window.set_child(Some(&root));

    let backend = Arc::new(SystemBarBackend::with_compositor_socket(
        config.clone(),
        compositor_socket.clone(),
    ));
    let sni_state = Arc::new(Mutex::new(SniState::new()));
    if config.show_sni_tray {
        if let Err(err) = spawn_sni_watcher(Arc::clone(&sni_state)) {
            eprintln!("warning: D-Bus SNI watcher unavailable (continuing without tray): {err}");
        }
    }

    let widgets = BarWidgets {
        workspaces_box,
        focused_label,
        clock_label,
        tray_box,
        network_btn: network_btn.clone(),
        bluetooth_btn: bluetooth_btn.clone(),
        audio_mute_btn: audio_mute_btn.clone(),
        power_btn: power_btn.clone(),
    };

    let config_rc = Rc::new(config.clone());
    let refresh_in_flight = Rc::new(Cell::new(false));
    let refresh_pending = Rc::new(Cell::new(false));

    type RefreshCallback = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let refresh_slot: RefreshCallback = Rc::new(RefCell::new(None));

    let apply_snapshot = {
        let widgets = widgets.clone();
        let window_for_apply = window.clone();
        let config_rc = Rc::clone(&config_rc);
        let backend = Arc::clone(&backend);
        let refresh_slot = Rc::clone(&refresh_slot);
        Rc::new(move |snapshot: BarSnapshot| {
            let monitor_width = window_for_apply.surface().and_then(|surface| {
                gdk::Display::default()
                    .and_then(|display| display.monitor_at_surface(&surface))
                    .map(|monitor| monitor.geometry().width())
            });
            let bar_width = resolve_effective_bar_width(window_for_apply.width(), monitor_width);
            let labels = format_bar_summary(&snapshot, bar_width, config_rc.max_title_chars);

            let title_cap = if bar_width <= MIN_BAR_WIDTH_PX {
                config_rc.max_title_chars.min(18)
            } else {
                config_rc.max_title_chars
            };
            widgets
                .focused_label
                .set_max_width_chars(i32::try_from(title_cap).unwrap_or(48));

            widgets.clock_label.set_text(&labels.clock);
            widgets.focused_label.set_text(&labels.focused_title);
            widgets
                .focused_label
                .set_visible(!labels.focused_title.is_empty());

            // Rebuild workspace pills.
            while let Some(child) = widgets.workspaces_box.first_child() {
                widgets.workspaces_box.remove(&child);
            }
            if snapshot.compositor_connected && !snapshot.workspaces.is_empty() {
                for ws in &snapshot.workspaces {
                    let ws_btn = gtk4::Button::with_label(&ws.index.to_string());
                    ws_btn.set_has_frame(false);
                    ws_btn.add_css_class("workspace-btn");
                    if ws.active {
                        ws_btn.add_css_class("active");
                    }
                    ws_btn.set_tooltip_text(Some(&format!(
                        "Workspace {} ({} windows)",
                        ws.index, ws.window_count
                    )));

                    let ws_index = ws.index;
                    let backend_job = Arc::clone(&backend);
                    let refresh_after = Rc::clone(&refresh_slot);
                    ws_btn.connect_clicked(move |_| {
                        let backend_inner = Arc::clone(&backend_job);
                        let refresh_inner = Rc::clone(&refresh_after);
                        spawn_worker(
                            move || backend_inner.switch_workspace(ws_index),
                            move |outcome| match outcome {
                                Some(Ok(())) => {
                                    if let Some(cb) = refresh_inner.borrow().as_ref() {
                                        cb();
                                    }
                                }
                                Some(Err(err)) => {
                                    eprintln!(
                                        "warning: failed to switch workspace to {ws_index}: {err}"
                                    );
                                }
                                None => {
                                    eprintln!("warning: workspace switch worker failed");
                                }
                            },
                        );
                    });

                    widgets.workspaces_box.append(&ws_btn);
                }
            } else {
                let offline_lbl = gtk4::Label::new(Some("WS --"));
                offline_lbl.add_css_class("status-muted");
                widgets.workspaces_box.append(&offline_lbl);
            }

            // Rebuild SNI tray icons.
            if config_rc.show_sni_tray {
                while let Some(child) = widgets.tray_box.first_child() {
                    widgets.tray_box.remove(&child);
                }
                for item in &snapshot.tray_items {
                    let btn = gtk4::Button::builder().has_frame(false).build();
                    btn.add_css_class("tray-btn");
                    if !item.icon_name.is_empty() {
                        let icon_path = Path::new(&item.icon_name);
                        let img = if icon_path.is_absolute() && icon_path.is_file() {
                            gtk4::Image::from_file(icon_path)
                        } else {
                            gtk4::Image::from_icon_name(&item.icon_name)
                        };
                        img.set_pixel_size(16);
                        btn.set_child(Some(&img));
                    } else {
                        let fallback = truncate_label(&item.title, 10);
                        btn.set_label(&fallback);
                    }
                    let tip = if item.title.is_empty() {
                        item.id.as_str()
                    } else {
                        item.title.as_str()
                    };
                    btn.set_tooltip_text(Some(tip));
                    set_class(
                        &btn,
                        "status-alert",
                        item.status == SniStatus::NeedsAttention,
                    );
                    set_class(&btn, "status-muted", item.status == SniStatus::Passive);

                    let service = item.service.clone();
                    let object_path = item.object_path.clone();
                    btn.connect_clicked(move |_| {
                        let service_job = service.clone();
                        let object_path_job = object_path.clone();
                        let service_log = service.clone();
                        let object_path_log = object_path.clone();
                        spawn_worker(
                            move || {
                                crate::sni::activate_sni_item(&service_job, &object_path_job, 0, 0)
                            },
                            move |outcome| match outcome {
                                Some(Ok(())) => {}
                                Some(Err(err)) => {
                                    eprintln!(
                                        "warning: failed to activate SNI item `{service_log}{object_path_log}`: {err}"
                                    );
                                }
                                None => {
                                    eprintln!(
                                        "warning: SNI item activation worker failed for `{service_log}{object_path_log}`"
                                    );
                                }
                            },
                        );
                    });

                    widgets.tray_box.append(&btn);
                }
            }

            // Network & Bluetooth indicators.
            widgets.network_btn.set_label(&labels.network);
            let net_offline = snapshot
                .network
                .as_ref()
                .map(|net| !net.connected)
                .unwrap_or(true);
            set_class(&widgets.network_btn, "status-muted", net_offline);

            widgets
                .bluetooth_btn
                .set_label(format_bluetooth_label(snapshot.network.as_ref()));
            let bt_muted = !snapshot
                .network
                .as_ref()
                .is_some_and(|net| net.bluetooth_powered);
            set_class(&widgets.bluetooth_btn, "status-muted", bt_muted);

            // Audio indicator.
            widgets.audio_mute_btn.set_label(&labels.audio);
            let audio_muted = snapshot.audio.as_ref().map(|a| a.muted).unwrap_or(true);
            set_class(&widgets.audio_mute_btn, "status-muted", audio_muted);

            // Power profile indicator.
            widgets.power_btn.set_label(&labels.power);
            set_class(&widgets.power_btn, "status-muted", snapshot.power.is_none());
        })
    };

    let trigger_refresh: Rc<dyn Fn()> = {
        let backend = Arc::clone(&backend);
        let sni_state = Arc::clone(&sni_state);
        let config_rc = Rc::clone(&config_rc);
        let refresh_in_flight = Rc::clone(&refresh_in_flight);
        let refresh_pending = Rc::clone(&refresh_pending);
        let apply_snapshot = Rc::clone(&apply_snapshot);
        let refresh_slot_self = Rc::clone(&refresh_slot);

        Rc::new(move || {
            if refresh_in_flight.get() {
                refresh_pending.set(true);
                return;
            }
            refresh_in_flight.set(true);

            let backend_job = Arc::clone(&backend);
            let sni_job = Arc::clone(&sni_state);
            let config_job = (*config_rc).clone();
            let in_flight_done = Rc::clone(&refresh_in_flight);
            let pending_done = Rc::clone(&refresh_pending);
            let apply_done = Rc::clone(&apply_snapshot);
            let slot_done = Rc::clone(&refresh_slot_self);

            spawn_worker(
                move || {
                    let tray_items = match sni_job.lock() {
                        Ok(guard) => guard.snapshot_items(),
                        Err(poisoned) => {
                            eprintln!(
                                "warning: SNI tray state mutex poisoned; recovering snapshot"
                            );
                            poisoned.into_inner().snapshot_items()
                        }
                    };
                    let clock = format_clock_safe(&config_job.clock_format);
                    collect_bar_snapshot(backend_job.as_ref(), &config_job, tray_items, clock)
                },
                move |outcome| {
                    in_flight_done.set(false);
                    if let Some(snapshot) = outcome {
                        apply_done(snapshot);
                    }
                    if pending_done.replace(false) {
                        if let Some(cb) = slot_done.borrow().as_ref() {
                            cb();
                        }
                    }
                },
            );
        })
    };
    *refresh_slot.borrow_mut() = Some(Rc::clone(&trigger_refresh));

    // Wire quick-action launcher buttons off the GTK main thread.
    let wire_quick_action = |button: &gtk4::Button, action: QuickAction| {
        let backend_job = Arc::clone(&backend);
        button.connect_clicked(move |_| {
            let backend_inner = Arc::clone(&backend_job);
            spawn_worker(
                move || backend_inner.launch_quick_action(action),
                move |outcome| match outcome {
                    Some(Ok(())) => {}
                    Some(Err(err)) => {
                        eprintln!("warning: quick action {action:?} failed: {err}");
                    }
                    None => {
                        eprintln!("warning: quick action {action:?} worker failed");
                    }
                },
            );
        });
    };

    wire_quick_action(&launcher_btn, QuickAction::Launcher);
    wire_quick_action(&network_btn, QuickAction::NetworkSettings);
    wire_quick_action(&bluetooth_btn, QuickAction::BluetoothTui);
    wire_quick_action(&mixer_btn, QuickAction::AudioMixer);
    wire_quick_action(&monitor_btn, QuickAction::SystemMonitor);
    wire_quick_action(&power_menu_btn, QuickAction::PowerMenu);

    // Audio mute toggle with in-flight guard and JoinError/Err recovery.
    let audio_in_flight = Rc::new(Cell::new(false));
    {
        let backend_job = Arc::clone(&backend);
        let in_flight = Rc::clone(&audio_in_flight);
        audio_mute_btn.connect_clicked(move |btn| {
            if in_flight.get() {
                return;
            }
            in_flight.set(true);
            btn.set_sensitive(false);

            let btn_done = btn.clone();
            let in_flight_done = Rc::clone(&in_flight);
            let backend_inner = Arc::clone(&backend_job);
            spawn_worker(
                move || backend_inner.toggle_audio_mute(),
                move |outcome| {
                    in_flight_done.set(false);
                    btn_done.set_sensitive(true);
                    match outcome {
                        Some(Ok(ind)) => {
                            let label = if ind.muted {
                                "Vol: Mute".to_owned()
                            } else {
                                format!("Vol: {}%", ind.volume_pct)
                            };
                            btn_done.set_label(&label);
                            set_class(&btn_done, "status-muted", ind.muted);
                        }
                        Some(Err(err)) => {
                            eprintln!("warning: failed to toggle audio mute: {err}");
                        }
                        None => {
                            eprintln!("warning: audio mute toggle worker failed");
                        }
                    }
                },
            );
        });
    }

    // Power profile cycle with in-flight guard and JoinError/Err recovery.
    let power_in_flight = Rc::new(Cell::new(false));
    {
        let backend_job = Arc::clone(&backend);
        let in_flight = Rc::clone(&power_in_flight);
        let refresh_after = Rc::clone(&trigger_refresh);
        power_btn.connect_clicked(move |btn| {
            if in_flight.get() {
                return;
            }
            in_flight.set(true);
            btn.set_sensitive(false);

            let btn_done = btn.clone();
            let in_flight_done = Rc::clone(&in_flight);
            let backend_inner = Arc::clone(&backend_job);
            let refresh_done = Rc::clone(&refresh_after);
            spawn_worker(
                move || backend_inner.cycle_power_profile(),
                move |outcome| {
                    in_flight_done.set(false);
                    btn_done.set_sensitive(true);
                    match outcome {
                        Some(Ok(ind)) => {
                            btn_done.set_label(&ind.profile);
                            set_class(&btn_done, "status-muted", false);
                            refresh_done();
                        }
                        Some(Err(err)) => {
                            eprintln!("warning: failed to cycle power profile: {err}");
                        }
                        None => {
                            eprintln!("warning: power profile cycle worker failed");
                        }
                    }
                },
            );
        });
    }

    // Background compositor SubscribeEvents listener that schedules refreshes on state changes.
    let stop_events = Arc::new(AtomicBool::new(false));
    let refresh_event_flag = Arc::new(AtomicBool::new(false));
    {
        let event_flag = Arc::clone(&refresh_event_flag);
        spawn_compositor_event_listener(compositor_socket, Arc::clone(&stop_events), move || {
            event_flag.store(true, Ordering::Release);
        });
    }

    // Poll the lightweight atomic event flag on the GTK main loop so background threads
    // never capture non-Send GTK widgets.
    {
        let event_flag = Arc::clone(&refresh_event_flag);
        let refresh_cb = Rc::clone(&trigger_refresh);
        glib::timeout_add_local(Duration::from_millis(100), move || {
            if event_flag.swap(false, Ordering::AcqRel) {
                refresh_cb();
            }
            glib::ControlFlow::Continue
        });
    }

    // Periodic non-blocking telemetry refresh.
    {
        let refresh_cb = Rc::clone(&trigger_refresh);
        glib::timeout_add_local(
            Duration::from_millis(config.refresh_interval_ms),
            move || {
                refresh_cb();
                glib::ControlFlow::Continue
            },
        );
    }

    // Periodic 1-second local clock update (zero subprocesses).
    {
        let clock_label = widgets.clock_label.clone();
        let clock_fmt = config.clock_format.clone();
        glib::timeout_add_seconds_local(1, move || {
            clock_label.set_text(&format_clock_safe(&clock_fmt));
            glib::ControlFlow::Continue
        });
    }

    let main_loop = glib::MainLoop::new(None, false);
    let loop_for_close = main_loop.clone();
    let stop_for_close = Arc::clone(&stop_events);
    window.connect_close_request(move |_| {
        stop_for_close.store(true, Ordering::Release);
        if loop_for_close.is_running() {
            loop_for_close.quit();
        }
        glib::Propagation::Proceed
    });

    let loop_for_destroy = main_loop.clone();
    let stop_for_destroy = Arc::clone(&stop_events);
    window.connect_destroy(move |_| {
        stop_for_destroy.store(true, Ordering::Release);
        if loop_for_destroy.is_running() {
            loop_for_destroy.quit();
        }
    });

    trigger_refresh();
    window.present();
    main_loop.run();

    stop_events.store(true, Ordering::Release);
    Ok(())
}

/// Stub when compiled without the `gtk4-ui` feature.
#[cfg(not(feature = "gtk4-ui"))]
pub fn run_bar_ui(_config: BarConfig, _compositor_socket: Option<PathBuf>) -> Result<(), BarError> {
    Err(BarError::Validation(
        "gtk4-ui feature is disabled".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sni::{SniItemSummary, SniStatus};
    use crate::{
        AudioIndicator, NetworkIndicator, PowerIndicator, WorkspaceItem, BAR_CONTRACT_VERSION,
    };

    #[test]
    fn bar_ui_layout_css_and_dry_run_summary() {
        let css_lower = BAR_CSS.to_ascii_lowercase();
        assert!(css_lower.contains("transition: none"));
        assert!(css_lower.contains("animation: none"));
        assert!(css_lower.contains("#181a1f"));
        assert!(css_lower.contains(".workspace-btn.active"));
        assert!(css_lower.contains(".status-muted"));
        assert!(css_lower.contains(".status-alert"));
        assert!(!css_lower.contains("sway"));
        assert!(!css_lower.contains("cosmic"));

        assert_eq!(BAR_NAMESPACE, "tycho-bar");
        assert_eq!(
            compute_bar_anchors(BarPosition::Top),
            ("top", "left|right|top")
        );
        assert_eq!(
            compute_bar_anchors(BarPosition::Bottom),
            ("bottom", "left|right|bottom")
        );

        let config = BarConfig::default();
        let long_title =
            "org.example.VeryLongApplicationWindowTitleExceedingNarrowPanelBudgetForTruncation";
        let snapshot = BarSnapshot {
            version: BAR_CONTRACT_VERSION,
            workspaces: vec![
                WorkspaceItem {
                    index: 1,
                    active: true,
                    window_count: 2,
                },
                WorkspaceItem {
                    index: 2,
                    active: false,
                    window_count: 1,
                },
            ],
            active_workspace: 1,
            focused_app_id: Some(long_title.to_owned()),
            clock_text: "Tue Dec 08  22:30".to_owned(),
            audio: Some(AudioIndicator {
                volume_pct: 65,
                muted: false,
                node_description: Some("Speakers".to_owned()),
            }),
            network: Some(NetworkIndicator {
                connected: true,
                wifi_ssid: Some("ExampleOfficeWiFi".to_owned()),
                link_summary: "ExampleOfficeWiFi".to_owned(),
                bluetooth_powered: true,
            }),
            power: Some(PowerIndicator {
                profile: "performance".to_owned(),
            }),
            tray_items: vec![SniItemSummary {
                service: "org.example.Tray".to_owned(),
                object_path: "/StatusNotifierItem".to_owned(),
                id: "example-tray".to_owned(),
                title: "Example Tray".to_owned(),
                icon_name: "application-x-executable".to_owned(),
                status: SniStatus::Active,
            }],
            compositor_connected: true,
        };

        let summary = format_bar_dry_run_summary(
            &config,
            &snapshot,
            Some(Path::new("/tmp/tycho-compositor.sock")),
        );

        assert!(summary.contains("namespace: tycho-bar"));
        assert!(summary.contains("layer: top"));
        assert!(summary.contains("anchors: left|right|top"));
        assert!(summary.contains("exclusive_zone: auto"));
        assert!(summary.contains("height_px: 30"));
        assert!(summary.contains("compositor_socket: /tmp/tycho-compositor.sock"));
        assert!(summary.contains("sni_tray: enabled=true count=1"));

        let narrow_expected =
            format_bar_summary(&snapshot, MIN_BAR_WIDTH_PX, config.max_title_chars);
        assert!(narrow_expected.focused_title.ends_with("..."));
        assert!(narrow_expected.focused_title.chars().count() <= 18);
        assert!(summary.contains(&format!(
            "  focused_title: {}",
            narrow_expected.focused_title
        )));

        let wide_expected =
            format_bar_summary(&snapshot, WIDE_BAR_WIDTH_PX, config.max_title_chars);
        assert!(summary.contains(&format!("  focused_title: {}", wide_expected.focused_title)));

        // Verify all 6 quick-action bindings are reported.
        assert!(summary.contains("launcher: tycho-slot-launch launcher"));
        assert!(summary.contains("network-settings: tycho-control gui"));
        assert!(summary.contains("bluetooth-tui: tycho-slot-launch --in-terminal bluetooth"));
        assert!(summary.contains("audio-mixer: tycho-slot-launch --in-terminal mixer"));
        assert!(summary.contains("system-monitor: tycho-slot-launch --in-terminal system_monitor"));
        assert!(summary.contains("power-menu: tycho-power-session --menu"));
    }

    #[test]
    fn bar_dynamic_width_and_non_duplicate_network_label() {
        assert_eq!(resolve_effective_bar_width(800, Some(2560)), 800);
        assert_eq!(resolve_effective_bar_width(0, Some(800)), 800);
        assert_eq!(resolve_effective_bar_width(-10, Some(1280)), 1280);
        assert_eq!(resolve_effective_bar_width(0, Some(0)), WIDE_BAR_WIDTH_PX);
        assert_eq!(resolve_effective_bar_width(0, Some(-1)), WIDE_BAR_WIDTH_PX);
        assert_eq!(resolve_effective_bar_width(0, None), WIDE_BAR_WIDTH_PX);

        let connected_bt_on = NetworkIndicator {
            connected: true,
            wifi_ssid: Some("HomeWiFi".to_owned()),
            link_summary: "HomeWiFi".to_owned(),
            bluetooth_powered: true,
        };
        let disconnected_bt_on = NetworkIndicator {
            connected: false,
            wifi_ssid: None,
            link_summary: "offline".to_owned(),
            bluetooth_powered: true,
        };
        let bt_off = NetworkIndicator {
            connected: true,
            wifi_ssid: Some("HomeWiFi".to_owned()),
            link_summary: "HomeWiFi".to_owned(),
            bluetooth_powered: false,
        };

        assert_eq!(
            crate::format_bluetooth_label(Some(&connected_bt_on)),
            "BT On"
        );
        assert_eq!(crate::format_bluetooth_label(Some(&bt_off)), "BT Off");
        assert_eq!(crate::format_bluetooth_label(None), "BT");

        let make_snapshot = |network: Option<NetworkIndicator>| BarSnapshot {
            version: BAR_CONTRACT_VERSION,
            workspaces: vec![WorkspaceItem {
                index: 1,
                active: true,
                window_count: 1,
            }],
            active_workspace: 1,
            focused_app_id: Some("rio".to_owned()),
            clock_text: "12:00".to_owned(),
            audio: None,
            network,
            power: None,
            tray_items: Vec::new(),
            compositor_connected: true,
        };

        let narrow_connected =
            format_bar_summary(&make_snapshot(Some(connected_bt_on.clone())), 800, 48);
        let wide_connected = format_bar_summary(&make_snapshot(Some(connected_bt_on)), 1920, 48);
        assert_eq!(narrow_connected.network, "Net: HomeWiFi");
        assert_eq!(wide_connected.network, "Net: HomeWiFi");
        assert!(!narrow_connected.network.contains(" BT"));
        assert!(!wide_connected.network.contains(" BT"));

        let narrow_disconnected =
            format_bar_summary(&make_snapshot(Some(disconnected_bt_on.clone())), 800, 48);
        let wide_disconnected =
            format_bar_summary(&make_snapshot(Some(disconnected_bt_on)), 1920, 48);
        assert_eq!(narrow_disconnected.network, "Net: Off");
        assert_eq!(wide_disconnected.network, "Net: Off");
        assert!(!narrow_disconnected.network.contains(" BT"));
        assert!(!wide_disconnected.network.contains(" BT"));
    }
}
