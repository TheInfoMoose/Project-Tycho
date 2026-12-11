use std::env;
use std::fmt::Write as _;
use std::io::{BufReader, ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use crate::{
    read_bounded_line, ModifierLockTracker, OsdConfig, OsdError, OsdEvent, IPC_PROTOCOL_VERSION,
    MAX_OSD_LINE_BYTES, MIN_OSD_WIDTH_PX,
};

/// Wayland layer-shell namespace for the transient OSD overlay surface.
pub const OSD_NAMESPACE: &str = "tycho-osd";

/// Initial reconnect backoff (in milliseconds) for the `TYCHO_COMPOSITOR_SOCK` subscriber loop.
pub const IPC_RECONNECT_INITIAL_MS: u64 = 250;

/// Maximum reconnect backoff (in milliseconds) for the `TYCHO_COMPOSITOR_SOCK` subscriber loop.
pub const IPC_RECONNECT_MAX_MS: u64 = 2_000;

/// Computes the next reconnect backoff delay in milliseconds.
///
/// Resets to [`IPC_RECONNECT_INITIAL_MS`] only if at least one valid JSON frame was received
/// during the session; otherwise doubles up to [`IPC_RECONNECT_MAX_MS`].
#[must_use]
pub fn next_reconnect_backoff_ms(current_ms: u64, received_valid_frame: bool) -> u64 {
    if received_valid_frame {
        IPC_RECONNECT_INITIAL_MS
    } else {
        current_ms
            .max(IPC_RECONNECT_INITIAL_MS)
            .saturating_mul(2)
            .min(IPC_RECONNECT_MAX_MS)
    }
}

fn sleep_interruptible(stop: &AtomicBool, total: Duration) {
    let mut remaining = total;
    let step = Duration::from_millis(20);
    while !remaining.is_zero() && !stop.load(Ordering::Acquire) {
        let chunk = remaining.min(step);
        thread::sleep(chunk);
        remaining = remaining.saturating_sub(chunk);
    }
}

/// Subscribes to `tycho-compositor` IPC events with bounded exponential reconnect backoff.
///
/// Exits promptly when `stop` becomes `true` or when `on_event` returns `false`.
pub fn run_compositor_ipc_session_loop_with_backoff<F>(
    comp_sock: &Path,
    stop: &AtomicBool,
    initial_backoff: Duration,
    max_backoff: Duration,
    mut on_event: F,
) where
    F: FnMut(OsdEvent) -> bool,
{
    let effective_initial = initial_backoff.max(Duration::from_millis(1));
    let effective_max = max_backoff.max(effective_initial);
    let mut backoff = effective_initial;
    let mut tracker = ModifierLockTracker::new();
    let subscribe_payload =
        format!(r#"{{"version":{IPC_PROTOCOL_VERSION},"command":"SubscribeEvents"}}"#);
    let subscribe_line = format!("{subscribe_payload}\n");

    while !stop.load(Ordering::Acquire) {
        let mut received_valid_frame = false;

        if let Ok(mut stream) = UnixStream::connect(comp_sock) {
            let timeouts_ok = stream
                .set_write_timeout(Some(Duration::from_secs(2)))
                .is_ok()
                && stream
                    .set_read_timeout(Some(Duration::from_millis(250)))
                    .is_ok();
            let write_ok = timeouts_ok
                && stream
                    .write_all(subscribe_line.as_bytes())
                    .and_then(|()| stream.flush())
                    .is_ok();

            if write_ok {
                let mut reader = BufReader::new(stream);
                while !stop.load(Ordering::Acquire) {
                    match read_bounded_line(&mut reader, MAX_OSD_LINE_BYTES) {
                        Ok(Some(line)) => {
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            if serde_json::from_str::<serde_json::Value>(trimmed).is_ok() {
                                received_valid_frame = true;
                            }
                            for envelope in tracker.handle_compositor_event_line(trimmed) {
                                if !on_event(envelope.event) {
                                    return;
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(OsdError::Io(err))
                            if matches!(
                                err.kind(),
                                ErrorKind::WouldBlock
                                    | ErrorKind::TimedOut
                                    | ErrorKind::Interrupted
                            ) =>
                        {
                            continue;
                        }
                        Err(_) => break,
                    }
                }
            }
        }

        if stop.load(Ordering::Acquire) {
            break;
        }

        if received_valid_frame {
            backoff = effective_initial;
            sleep_interruptible(stop, backoff);
        } else {
            sleep_interruptible(stop, backoff);
            backoff = backoff.saturating_mul(2).min(effective_max);
        }
    }
}

/// Zero-animation GTK 4 stylesheet for the transient OSD overlay pill.
pub const OSD_CSS: &str = r#"
window,
.tycho-osd-pill,
.osd-title,
.osd-value,
.osd-progress,
.osd-progress trough,
.osd-progress progress,
.osd-muted,
.osd-alert {
    transition: none;
    animation: none;
}

window {
    background-color: transparent;
}

.tycho-osd-pill {
    background-color: #181a1f;
    color: #e6e9ef;
    border: 1px solid #353b45;
    border-radius: 10px;
    padding: 10px 14px;
}

.osd-title {
    font-weight: 600;
    color: #e6e9ef;
}

.osd-value {
    color: #b7c0cf;
}

.osd-progress trough {
    background-color: #282d36;
    border-radius: 4px;
    min-height: 6px;
}

.osd-progress progress {
    background-color: #7aa2f7;
    border-radius: 4px;
    min-height: 6px;
}

.osd-muted .osd-value,
.osd-muted .osd-title {
    color: #a6adc8;
}

.osd-muted .osd-progress progress {
    background-color: #6c7086;
}

.osd-alert {
    border-color: #f38ba8;
}

.osd-alert .osd-value {
    color: #f38ba8;
}

.osd-alert .osd-progress progress {
    background-color: #f38ba8;
}
"#;

/// Toolkit-independent rendered presentation model for a single [`OsdEvent`].
#[derive(Debug, Clone, PartialEq)]
pub struct OsdPresentation {
    pub icon_name: String,
    pub title: String,
    pub value_label: String,
    pub progress_fraction: Option<f64>,
    pub muted_or_alert: bool,
}

fn sanitize_and_truncate(raw: &str, max_chars: usize) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut prev_space = false;

    for ch in raw.chars() {
        if ch.is_control() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push(' ');
                prev_space = true;
            }
            continue;
        }
        if ch.is_whitespace() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(ch);
            prev_space = false;
        }
    }

    let trimmed = cleaned.trim();
    let char_count = trimmed.chars().count();
    if char_count <= max_chars {
        return trimmed.to_owned();
    }

    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }

    let keep = max_chars - 3;
    let mut truncated: String = trimmed.chars().take(keep).collect();
    while truncated.ends_with(' ') {
        truncated.pop();
    }
    truncated.push_str("...");
    truncated
}

fn text_char_budget(width_px: i32) -> usize {
    let effective = width_px.max(MIN_OSD_WIDTH_PX);
    ((effective - 80) / 8).clamp(16, 48) as usize
}

/// Formats an [`OsdEvent`] into a toolkit-independent [`OsdPresentation`] sized for `width_px`.
#[must_use]
pub fn present_osd_event(event: &OsdEvent, width_px: i32) -> OsdPresentation {
    let budget = text_char_budget(width_px);

    match event {
        OsdEvent::Volume { volume_pct, muted } => {
            let icon_name = if *muted || *volume_pct == 0 {
                "audio-volume-muted-symbolic"
            } else if *volume_pct < 34 {
                "audio-volume-low-symbolic"
            } else if *volume_pct < 67 {
                "audio-volume-medium-symbolic"
            } else {
                "audio-volume-high-symbolic"
            };
            let value_label = if *muted {
                "Muted".to_owned()
            } else {
                format!("{volume_pct}%")
            };
            let progress_fraction = Some(if *muted {
                0.0
            } else {
                f64::from((*volume_pct).min(100)) / 100.0
            });
            OsdPresentation {
                icon_name: icon_name.to_owned(),
                title: "Volume".to_owned(),
                value_label,
                progress_fraction,
                muted_or_alert: *muted || *volume_pct > 100,
            }
        }
        OsdEvent::MicMute { muted } => OsdPresentation {
            icon_name: if *muted {
                "microphone-sensitivity-muted-symbolic".to_owned()
            } else {
                "audio-input-microphone-symbolic".to_owned()
            },
            title: "Microphone".to_owned(),
            value_label: if *muted {
                "Muted".to_owned()
            } else {
                "Active".to_owned()
            },
            progress_fraction: None,
            muted_or_alert: *muted,
        },
        OsdEvent::Brightness { brightness_pct } => {
            let clamped = (*brightness_pct).min(100);
            OsdPresentation {
                icon_name: "display-brightness-symbolic".to_owned(),
                title: "Brightness".to_owned(),
                value_label: format!("{clamped}%"),
                progress_fraction: Some(f64::from(clamped) / 100.0),
                muted_or_alert: false,
            }
        }
        OsdEvent::Media { action } => {
            let formatted = sanitize_and_truncate(action, budget);
            let value_label = if formatted.is_empty() {
                "Media".to_owned()
            } else {
                formatted
            };
            OsdPresentation {
                icon_name: "media-playback-start-symbolic".to_owned(),
                title: "Media".to_owned(),
                value_label,
                progress_fraction: None,
                muted_or_alert: false,
            }
        }
        OsdEvent::CapsLock { active } => OsdPresentation {
            icon_name: "input-keyboard-symbolic".to_owned(),
            title: "Caps Lock".to_owned(),
            value_label: if *active {
                "ON".to_owned()
            } else {
                "OFF".to_owned()
            },
            progress_fraction: None,
            muted_or_alert: *active,
        },
        OsdEvent::NumLock { active } => OsdPresentation {
            icon_name: "input-keyboard-symbolic".to_owned(),
            title: "Num Lock".to_owned(),
            value_label: if *active {
                "ON".to_owned()
            } else {
                "OFF".to_owned()
            },
            progress_fraction: None,
            muted_or_alert: *active,
        },
        OsdEvent::PowerProfile { profile } => {
            let normalized = profile.trim().to_ascii_lowercase();
            let (icon_name, value_label) = match normalized.as_str() {
                "performance" => (
                    "power-profile-performance-symbolic",
                    "Performance".to_owned(),
                ),
                "balanced" => ("power-profile-balanced-symbolic", "Balanced".to_owned()),
                "power-saver" | "power_saver" => (
                    "power-profile-power-saver-symbolic",
                    "Power Saver".to_owned(),
                ),
                _ => {
                    let fallback = sanitize_and_truncate(profile, budget);
                    let label = if fallback.is_empty() {
                        "Unknown".to_owned()
                    } else {
                        fallback
                    };
                    ("power-profile-balanced-symbolic", label)
                }
            };
            OsdPresentation {
                icon_name: icon_name.to_owned(),
                title: "Power Profile".to_owned(),
                value_label,
                progress_fraction: None,
                muted_or_alert: false,
            }
        }
    }
}

/// Resolves the default `tycho-osd` Unix socket path (`$XDG_RUNTIME_DIR/tycho-osd.sock`).
#[must_use]
pub fn default_osd_socket_path() -> PathBuf {
    if let Some(runtime_dir) = env::var_os("XDG_RUNTIME_DIR").filter(|val| !val.is_empty()) {
        return PathBuf::from(runtime_dir).join("tycho-osd.sock");
    }

    let uid_or_pid = env::var("UID")
        .ok()
        .filter(|val| !val.trim().is_empty())
        .unwrap_or_else(|| std::process::id().to_string());

    env::temp_dir().join(format!("tycho-osd-{uid_or_pid}.sock"))
}

/// Formats a deterministic multi-line dry-run summary for `tycho-osd --dry-run`.
#[must_use]
pub fn format_osd_dry_run_summary(
    config: &OsdConfig,
    osd_socket: &Path,
    compositor_socket: Option<&Path>,
    sample: Option<&OsdPresentation>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "namespace: {OSD_NAMESPACE}");
    let _ = writeln!(out, "layer: overlay");
    let _ = writeln!(out, "anchors: bottom");
    let _ = writeln!(out, "keyboard_mode: none");
    let _ = writeln!(out, "animations: disabled");
    let _ = writeln!(out, "width_px: {}", config.width_px.max(MIN_OSD_WIDTH_PX));
    let _ = writeln!(out, "margin_bottom_px: {}", config.margin_bottom_px);
    let _ = writeln!(out, "hide_timeout_ms: {}", config.hide_timeout_ms);
    let _ = writeln!(
        out,
        "subscribe_compositor_ipc: {}",
        config.subscribe_compositor_ipc
    );
    let _ = writeln!(out, "osd_socket: {}", osd_socket.display());
    let _ = writeln!(
        out,
        "compositor_socket: {}",
        compositor_socket
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<unset>".to_owned())
    );

    if let Some(pres) = sample {
        let _ = writeln!(out, "sample:");
        let _ = writeln!(out, "  icon: {}", pres.icon_name);
        let _ = writeln!(out, "  title: {}", pres.title);
        let _ = writeln!(out, "  value: {}", pres.value_label);
        let _ = writeln!(
            out,
            "  progress: {}",
            pres.progress_fraction
                .map(|frac| format!("{frac:.2}"))
                .unwrap_or_else(|| "none".to_owned())
        );
        let _ = writeln!(out, "  muted_or_alert: {}", pres.muted_or_alert);
    }

    out
}

/// Runs the GTK 4 + `gtk4-layer-shell` transient OSD daemon.
#[cfg(feature = "gtk4-ui")]
pub fn run_osd_daemon(
    config: OsdConfig,
    osd_socket: PathBuf,
    compositor_socket: Option<PathBuf>,
    read_stdin: bool,
) -> Result<(), OsdError> {
    use std::cell::RefCell;
    use std::io;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use gtk4::prelude::*;
    use gtk4::{gdk, glib, pango};
    use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

    use crate::{parse_osd_envelope_line, OsdDisplayState, OsdSocketServer};

    struct GtkOsdUi {
        window: gtk4::Window,
        pill: gtk4::Box,
        icon: gtk4::Image,
        title_label: gtk4::Label,
        value_label: gtk4::Label,
        progress_bar: gtk4::ProgressBar,
        display_state: OsdDisplayState,
        hide_timer: Option<glib::SourceId>,
        started: Instant,
        effective_width: i32,
        hide_timeout_ms: u64,
        pending_event: Arc<Mutex<Option<OsdEvent>>>,
    }

    thread_local! {
        static GTK_OSD_UI: RefCell<Option<GtkOsdUi>> = const { RefCell::new(None) };
    }

    fn drain_pending_osd_event() {
        GTK_OSD_UI.with(|slot| {
            let mut guard = slot.borrow_mut();
            let Some(ui) = guard.as_mut() else {
                return;
            };

            let latest_event = ui
                .pending_event
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .take();

            let Some(event) = latest_event else {
                return;
            };

            let now_ms = ui.started.elapsed().as_millis() as u64;
            let applied = ui
                .display_state
                .apply_event(event, now_ms, ui.hide_timeout_ms);
            let pres = present_osd_event(applied, ui.effective_width);

            ui.icon.set_icon_name(Some(&pres.icon_name));
            ui.title_label.set_text(&pres.title);
            ui.value_label.set_text(&pres.value_label);

            if let Some(fraction) = pres.progress_fraction {
                ui.progress_bar.set_fraction(fraction.clamp(0.0, 1.0));
                ui.progress_bar.set_visible(true);
            } else {
                ui.progress_bar.set_visible(false);
            }

            let is_muted = matches!(
                applied,
                OsdEvent::Volume { muted: true, .. } | OsdEvent::MicMute { muted: true }
            );
            if is_muted {
                ui.pill.add_css_class("osd-muted");
            } else {
                ui.pill.remove_css_class("osd-muted");
            }

            if pres.muted_or_alert && !is_muted {
                ui.pill.add_css_class("osd-alert");
            } else {
                ui.pill.remove_css_class("osd-alert");
            }

            ui.window.set_visible(true);

            if let Some(source_id) = ui.hide_timer.take() {
                source_id.remove();
            }

            let timeout_ms = ui.hide_timeout_ms;
            ui.hide_timer = Some(glib::timeout_add_local_once(
                Duration::from_millis(timeout_ms),
                || {
                    GTK_OSD_UI.with(|inner_slot| {
                        let mut inner_guard = inner_slot.borrow_mut();
                        let Some(inner_ui) = inner_guard.as_mut() else {
                            return;
                        };
                        inner_ui.hide_timer = None;
                        let now = inner_ui.started.elapsed().as_millis() as u64;
                        let expire_at = inner_ui
                            .display_state
                            .hide_deadline_ms()
                            .unwrap_or(now)
                            .max(now);
                        if inner_ui.display_state.tick_expire(expire_at) {
                            inner_ui.window.set_visible(false);
                        }
                    });
                },
            ));
        });
    }

    fn enqueue_osd_event(pending: &Arc<Mutex<Option<OsdEvent>>>, event: OsdEvent) {
        {
            let mut slot = pending.lock().unwrap_or_else(|err| err.into_inner());
            *slot = Some(event);
        }
        glib::MainContext::default().invoke(drain_pending_osd_event);
    }

    config.validate()?;

    gtk4::init().map_err(|err| OsdError::Io(io::Error::other(err.to_string())))?;

    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }

    let provider = gtk4::CssProvider::new();
    provider.load_from_data(OSD_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let effective_width = config.width_px.max(MIN_OSD_WIDTH_PX);
    let hide_timeout_ms = config.hide_timeout_ms;

    let window = gtk4::Window::new();
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_width_request(effective_width);
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(Some(OSD_NAMESPACE));
    window.set_anchor(Edge::Bottom, true);
    window.set_margin(Edge::Bottom, config.margin_bottom_px);
    window.set_keyboard_mode(KeyboardMode::None);

    let pill = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    pill.add_css_class("tycho-osd-pill");
    pill.set_width_request(effective_width);

    let header_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    let icon = gtk4::Image::from_icon_name("audio-volume-high-symbolic");
    icon.set_pixel_size(18);

    let title_label = gtk4::Label::new(None);
    title_label.add_css_class("osd-title");
    title_label.set_xalign(0.0);
    title_label.set_hexpand(true);
    title_label.set_ellipsize(pango::EllipsizeMode::End);

    let value_label = gtk4::Label::new(None);
    value_label.add_css_class("osd-value");
    value_label.set_xalign(1.0);
    value_label.set_ellipsize(pango::EllipsizeMode::End);

    header_row.append(&icon);
    header_row.append(&title_label);
    header_row.append(&value_label);

    let progress_bar = gtk4::ProgressBar::new();
    progress_bar.add_css_class("osd-progress");
    progress_bar.set_visible(false);

    pill.append(&header_row);
    pill.append(&progress_bar);

    window.set_child(Some(&pill));
    window.set_visible(false);

    let main_loop = glib::MainLoop::new(None, false);
    let stop_ipc = Arc::new(AtomicBool::new(false));
    {
        let stop_for_close = Arc::clone(&stop_ipc);
        let loop_ref = main_loop.clone();
        window.connect_close_request(move |_| {
            stop_for_close.store(true, Ordering::Release);
            if loop_ref.is_running() {
                loop_ref.quit();
            }
            glib::Propagation::Proceed
        });
        let stop_for_destroy = Arc::clone(&stop_ipc);
        let loop_ref = main_loop.clone();
        window.connect_destroy(move |_| {
            stop_for_destroy.store(true, Ordering::Release);
            if loop_ref.is_running() {
                loop_ref.quit();
            }
        });
    }

    let pending_event: Arc<Mutex<Option<OsdEvent>>> = Arc::new(Mutex::new(None));

    GTK_OSD_UI.with(|slot| {
        *slot.borrow_mut() = Some(GtkOsdUi {
            window,
            pill,
            icon,
            title_label,
            value_label,
            progress_bar,
            display_state: OsdDisplayState::new(),
            hide_timer: None,
            started: Instant::now(),
            effective_width,
            hide_timeout_ms,
            pending_event: Arc::clone(&pending_event),
        });
    });

    let server = OsdSocketServer::bind(&osd_socket)?;
    let pending_socket = Arc::clone(&pending_event);
    let _socket_handle = server.spawn_reader(move |envelope| {
        enqueue_osd_event(&pending_socket, envelope.event);
    });

    if config.subscribe_compositor_ipc {
        if let Some(comp_sock) = compositor_socket {
            let pending_comp = Arc::clone(&pending_event);
            let stop_for_thread = Arc::clone(&stop_ipc);
            let stop_for_cb = Arc::clone(&stop_ipc);
            let _ = thread::Builder::new()
                .name("tycho-osd-compositor-ipc".to_owned())
                .spawn(move || {
                    run_compositor_ipc_session_loop_with_backoff(
                        &comp_sock,
                        &stop_for_thread,
                        Duration::from_millis(IPC_RECONNECT_INITIAL_MS),
                        Duration::from_millis(IPC_RECONNECT_MAX_MS),
                        move |event| {
                            if stop_for_cb.load(Ordering::Acquire) {
                                return false;
                            }
                            enqueue_osd_event(&pending_comp, event);
                            true
                        },
                    );
                });
        }
    }

    if read_stdin {
        let pending_stdin = Arc::clone(&pending_event);
        let stop_for_stdin = Arc::clone(&stop_ipc);
        let _ = thread::Builder::new()
            .name("tycho-osd-stdin".to_owned())
            .spawn(move || {
                let stdin = io::stdin();
                let mut reader = BufReader::new(stdin.lock());
                while !stop_for_stdin.load(Ordering::Acquire) {
                    match read_bounded_line(&mut reader, MAX_OSD_LINE_BYTES) {
                        Ok(Some(line)) => {
                            if line.trim().is_empty() {
                                continue;
                            }
                            if let Ok(envelope) = parse_osd_envelope_line(&line) {
                                enqueue_osd_event(&pending_stdin, envelope.event);
                            }
                        }
                        Ok(None) | Err(_) => break,
                    }
                }
            });
    }

    main_loop.run();
    stop_ipc.store(true, Ordering::Release);

    GTK_OSD_UI.with(|slot| {
        if let Some(mut ui) = slot.borrow_mut().take() {
            if let Some(source_id) = ui.hide_timer.take() {
                source_id.remove();
            }
        }
    });

    Ok(())
}

/// Fallback when compiled without the `gtk4-ui` feature.
#[cfg(not(feature = "gtk4-ui"))]
pub fn run_osd_daemon(
    _config: OsdConfig,
    _osd_socket: PathBuf,
    _compositor_socket: Option<PathBuf>,
    _read_stdin: bool,
) -> Result<(), OsdError> {
    Err(OsdError::Validation(
        "gtk4-ui feature is disabled".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::{send_osd_envelope, OsdEnvelope, OsdSocketServer};

    fn unique_test_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = env::temp_dir().join(format!("tycho-osd-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn osd_presentation_narrow_width_long_text_and_socket_round_trip() {
        // 1. CSS invariants: zero animations, zero sway/cosmic references.
        assert!(OSD_CSS.contains("transition: none;"));
        assert!(OSD_CSS.contains("animation: none;"));
        let lower_css = OSD_CSS.to_ascii_lowercase();
        assert!(!lower_css.contains("sway"));
        assert!(!lower_css.contains("cosmic"));

        // 2. Presentation for all 6 OsdEvent variants at MIN_OSD_WIDTH_PX (240px).
        let vol_normal = present_osd_event(
            &OsdEvent::Volume {
                volume_pct: 75,
                muted: false,
            },
            MIN_OSD_WIDTH_PX,
        );
        assert_eq!(vol_normal.title, "Volume");
        assert_eq!(vol_normal.value_label, "75%");
        assert_eq!(vol_normal.progress_fraction, Some(0.75));
        assert!(!vol_normal.muted_or_alert);

        let vol_muted = present_osd_event(
            &OsdEvent::Volume {
                volume_pct: 60,
                muted: true,
            },
            MIN_OSD_WIDTH_PX,
        );
        assert_eq!(vol_muted.value_label, "Muted");
        assert_eq!(vol_muted.progress_fraction, Some(0.0));
        assert!(vol_muted.muted_or_alert);

        let vol_over = present_osd_event(
            &OsdEvent::Volume {
                volume_pct: 125,
                muted: false,
            },
            MIN_OSD_WIDTH_PX,
        );
        assert_eq!(vol_over.value_label, "125%");
        assert_eq!(vol_over.progress_fraction, Some(1.0));
        assert!(vol_over.muted_or_alert);

        let mic = present_osd_event(&OsdEvent::MicMute { muted: true }, MIN_OSD_WIDTH_PX);
        assert_eq!(mic.title, "Microphone");
        assert_eq!(mic.value_label, "Muted");
        assert_eq!(mic.progress_fraction, None);
        assert!(mic.muted_or_alert);

        let bright = present_osd_event(
            &OsdEvent::Brightness {
                brightness_pct: 140,
            },
            MIN_OSD_WIDTH_PX,
        );
        assert_eq!(bright.title, "Brightness");
        assert_eq!(bright.value_label, "100%");
        assert_eq!(bright.progress_fraction, Some(1.0));

        // 120-char Media action with control chars must be sanitized and truncated at 240px.
        let long_action = format!("track\n\t{}", "A".repeat(120));
        let media = present_osd_event(
            &OsdEvent::Media {
                action: long_action,
            },
            MIN_OSD_WIDTH_PX,
        );
        assert_eq!(media.title, "Media");
        assert!(media.value_label.ends_with("..."));
        assert!(media.value_label.chars().count() <= text_char_budget(MIN_OSD_WIDTH_PX));
        assert!(!media.value_label.chars().any(char::is_control));

        let caps = present_osd_event(&OsdEvent::CapsLock { active: true }, MIN_OSD_WIDTH_PX);
        assert_eq!(caps.title, "Caps Lock");
        assert_eq!(caps.value_label, "ON");
        assert!(caps.muted_or_alert);

        let profile = present_osd_event(
            &OsdEvent::PowerProfile {
                profile: "power-saver".to_owned(),
            },
            MIN_OSD_WIDTH_PX,
        );
        assert_eq!(profile.title, "Power Profile");
        assert_eq!(profile.value_label, "Power Saver");

        // 3. Hardened 0o600 OsdSocketServer + send_osd_envelope round-trip & NotASocket checks.
        let dir = unique_test_dir("socket");

        // Regular file refusal.
        let regular_file = dir.join("not-a-socket.txt");
        fs::write(&regular_file, b"hello").expect("write regular file");
        assert!(matches!(
            OsdSocketServer::bind(&regular_file),
            Err(OsdError::NotASocket(_))
        ));

        // Symlink refusal.
        let symlink_path = dir.join("symlink.sock");
        symlink(&regular_file, &symlink_path).expect("create symlink");
        assert!(matches!(
            OsdSocketServer::bind(&symlink_path),
            Err(OsdError::NotASocket(_))
        ));

        // Active listener round-trip and 0o600 permissions.
        let sock_path = dir.join("osd.sock");
        let server = OsdSocketServer::bind(&sock_path).expect("bind osd socket");
        let mode = fs::symlink_metadata(&sock_path)
            .expect("stat socket")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        let expected = OsdEnvelope::new(OsdEvent::Volume {
            volume_pct: 82,
            muted: false,
        });
        let expected_send = expected.clone();
        let sock_for_client = sock_path.clone();
        let sender = thread::spawn(move || send_osd_envelope(&sock_for_client, &expected_send));

        let received = server.accept_one_line().expect("accept osd envelope");
        sender
            .join()
            .expect("join sender thread")
            .expect("send osd envelope");
        assert_eq!(received, expected);

        // Second bind against active listener must fail with SocketInUse.
        assert!(matches!(
            OsdSocketServer::bind(&sock_path),
            Err(OsdError::SocketInUse(_))
        ));

        drop(server);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn osd_compositor_ipc_eof_backoff_avoids_spin_loop() {
        assert_eq!(next_reconnect_backoff_ms(250, false), 500);
        assert_eq!(next_reconnect_backoff_ms(500, false), 1_000);
        assert_eq!(next_reconnect_backoff_ms(1_000, false), 2_000);
        assert_eq!(next_reconnect_backoff_ms(2_000, false), 2_000);
        assert_eq!(next_reconnect_backoff_ms(2_000, true), 250);
        assert_eq!(next_reconnect_backoff_ms(500, true), 250);

        let dir = unique_test_dir("ipc-eof");
        let sock_path = dir.join("compositor.sock");
        let listener = UnixListener::bind(&sock_path).expect("bind compositor test listener");
        listener
            .set_nonblocking(true)
            .expect("set nonblocking listener");

        let accepted = Arc::new(AtomicUsize::new(0));
        let stop_server = Arc::new(AtomicBool::new(false));
        let accepted_server = Arc::clone(&accepted);
        let stop_server_flag = Arc::clone(&stop_server);
        let server_handle = thread::spawn(move || {
            while !stop_server_flag.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        accepted_server.fetch_add(1, Ordering::AcqRel);
                        drop(stream);
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        let stop_client = Arc::new(AtomicBool::new(false));
        let stop_client_flag = Arc::clone(&stop_client);
        let sock_for_client = sock_path.clone();
        let client_handle = thread::spawn(move || {
            run_compositor_ipc_session_loop_with_backoff(
                &sock_for_client,
                &stop_client_flag,
                Duration::from_millis(30),
                Duration::from_millis(120),
                |_| true,
            );
        });

        thread::sleep(Duration::from_millis(140));
        stop_client.store(true, Ordering::Release);
        client_handle.join().expect("join client backoff thread");

        stop_server.store(true, Ordering::Release);
        server_handle.join().expect("join eof listener thread");

        let count = accepted.load(Ordering::Acquire);
        assert!(
            (1..=4).contains(&count),
            "expected bounded reconnects (1..=4), observed {count}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn osd_num_lock_presentation_at_narrow_width() {
        let on = present_osd_event(&OsdEvent::NumLock { active: true }, MIN_OSD_WIDTH_PX);
        assert_eq!(on.icon_name, "input-keyboard-symbolic");
        assert_eq!(on.title, "Num Lock");
        assert_eq!(on.value_label, "ON");
        assert_eq!(on.progress_fraction, None);
        assert!(on.muted_or_alert);

        let off = present_osd_event(&OsdEvent::NumLock { active: false }, MIN_OSD_WIDTH_PX);
        assert_eq!(off.icon_name, "input-keyboard-symbolic");
        assert_eq!(off.title, "Num Lock");
        assert_eq!(off.value_label, "OFF");
        assert_eq!(off.progress_fraction, None);
        assert!(!off.muted_or_alert);
    }
}
