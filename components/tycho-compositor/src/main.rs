use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use smithay::desktop::layer_map_for_output;
use smithay::desktop::utils::send_frames_surface_tree;
use smithay::input::pointer::CursorImageStatus;
use tracing::{error, info};
use tycho_compositor::drm_backend::{run_drm_compositor, DrmBackendConfig};
use tycho_compositor::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
use tycho_compositor::output_config::{
    arrange_outputs, resolve_effective_output_profiles, OutputProfileConfig,
};
use tycho_compositor::state::{check_init_headless, init_headless_compositor};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Backend {
    Headless,
    Winit,
    Drm,
}

#[derive(Debug, Clone)]
struct CliArgs {
    backend: Backend,
    width: u32,
    height: u32,
    socket: PathBuf,
    outputs_config: Option<PathBuf>,
    check_init: bool,
    enable_xwayland: bool,
}

fn default_backend() -> Backend {
    let has_display = env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    let has_wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    if has_display || has_wayland {
        Backend::Winit
    } else {
        Backend::Headless
    }
}

fn default_ipc_socket_path() -> PathBuf {
    if let Some(runtime_dir) = env::var_os("XDG_RUNTIME_DIR") {
        if !runtime_dir.is_empty() {
            return PathBuf::from(runtime_dir).join("tycho-compositor.sock");
        }
    }
    env::temp_dir().join(format!("tycho-compositor-{}.sock", std::process::id()))
}

fn parse_args_from<I, S>(iter: I) -> Result<Option<CliArgs>, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut backend = default_backend();
    let mut width = DEFAULT_OUTPUT_WIDTH;
    let mut height = DEFAULT_OUTPUT_HEIGHT;
    let mut socket = default_ipc_socket_path();
    let mut outputs_config = None;
    let mut check_init = false;
    let mut enable_xwayland = false;

    let mut args = iter.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_ref() {
            "--backend" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--backend requires a value (headless|winit|drm)".to_string())?;
                backend = match value.as_ref() {
                    "headless" => Backend::Headless,
                    "winit" => Backend::Winit,
                    "drm" => Backend::Drm,
                    other => {
                        return Err(format!(
                            "unknown --backend value `{other}` (expected headless, winit, or drm)"
                        ));
                    }
                };
            }
            "--width" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--width requires a positive integer".to_string())?;
                let value = value.as_ref();
                width = value
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --width `{value}`"))?;
                if width == 0 {
                    return Err("--width must be greater than 0".to_string());
                }
            }
            "--height" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--height requires a positive integer".to_string())?;
                let value = value.as_ref();
                height = value
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --height `{value}`"))?;
                if height == 0 {
                    return Err("--height must be greater than 0".to_string());
                }
            }
            "--socket" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--socket requires a path".to_string())?;
                socket = PathBuf::from(value.as_ref());
            }
            "--outputs-config" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--outputs-config requires a path".to_string())?;
                outputs_config = Some(PathBuf::from(value.as_ref()));
            }
            "--check-init" => {
                check_init = true;
            }
            "--xwayland" => {
                enable_xwayland = true;
            }
            "--help" | "-h" => {
                println!(
                    "Usage: tycho-compositor [--backend <headless|winit|drm>] [--width <u32>] [--height <u32>] [--socket <PATH>] [--outputs-config <PATH>] [--check-init] [--xwayland]"
                );
                return Ok(None);
            }
            other => {
                return Err(format!("unrecognized argument `{other}`"));
            }
        }
    }

    Ok(Some(CliArgs {
        backend,
        width,
        height,
        socket,
        outputs_config,
        check_init,
        enable_xwayland,
    }))
}

fn parse_args() -> Result<Option<CliArgs>, String> {
    parse_args_from(env::args().skip(1))
}

fn run_headless(args: &CliArgs, output_profiles: &[OutputProfileConfig]) -> Result<(), String> {
    let mut bootstrap = init_headless_compositor(args.width, args.height, args.socket.clone())
        .map_err(|err| err.to_string())?;

    if !output_profiles.is_empty() {
        let resolved = arrange_outputs(output_profiles).map_err(|err| err.to_string())?;
        bootstrap.state.apply_resolved_outputs(&resolved);
    }

    if args.enable_xwayland {
        #[cfg(feature = "xwayland")]
        bootstrap
            .state
            .spawn_xwayland(bootstrap.event_loop.handle())?;
        #[cfg(not(feature = "xwayland"))]
        return Err(
            "XWayland support is not compiled in (rebuild tycho-compositor with `--features xwayland`)"
                .to_string(),
        );
    }

    info!(
        WAYLAND_DISPLAY = %bootstrap.wayland_socket_name,
        TYCHO_COMPOSITOR_SOCK = %bootstrap.ipc_socket_path.display(),
        width = args.width,
        height = args.height,
        "tycho-compositor headless backend started"
    );

    while bootstrap.state.running {
        let timeout = if bootstrap.state.has_active_ipc_clients()
            || bootstrap.state.needs_redraw()
            || bootstrap.state.has_immediate_screencopy()
        {
            Some(Duration::from_millis(16))
        } else {
            None
        };
        bootstrap
            .event_loop
            .dispatch(timeout, &mut bootstrap.state)
            .map_err(|err| format!("event loop dispatch failed: {err}"))?;
        bootstrap.state.poll_ipc();
        bootstrap.state.space.refresh();
        bootstrap.state.popups.cleanup();
        bootstrap.state.cleanup_dead_lock_surfaces();
        let damaged = bootstrap.state.take_needs_redraw();
        bootstrap
            .state
            .fulfill_pending_screencopies_software(damaged);
        let _ = bootstrap.state.confirm_pending_session_lock();
        let elapsed = bootstrap.state.start_time.elapsed();
        let active_outputs = bootstrap.state.active_outputs();
        if bootstrap.state.is_session_locked() {
            for output in &active_outputs {
                if let Some(lock_surface) = bootstrap.state.lock_surface_for_output(&output.name())
                {
                    send_frames_surface_tree(
                        lock_surface.wl_surface(),
                        output,
                        elapsed,
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    );
                }
            }
        } else {
            for output in &active_outputs {
                for window in bootstrap.state.space.elements() {
                    window.send_frame(output, elapsed, Some(Duration::ZERO), |_, _| {
                        Some(output.clone())
                    });
                }
                {
                    let mut layer_map = layer_map_for_output(output);
                    for layer in layer_map.layers() {
                        layer.send_frame(output, elapsed, Some(Duration::ZERO), |_, _| {
                            Some(output.clone())
                        });
                    }
                    layer_map.cleanup();
                }
            }
        }
        if let CursorImageStatus::Surface(cursor_surface) = bootstrap.state.cursor_status() {
            for output in &active_outputs {
                send_frames_surface_tree(
                    &cursor_surface,
                    output,
                    elapsed,
                    Some(Duration::ZERO),
                    |_, _| Some(output.clone()),
                );
            }
        }
        let _ = bootstrap.state.display_handle.flush_clients();
    }

    info!("tycho-compositor headless backend shutting down cleanly");
    Ok(())
}

#[cfg(feature = "winit-backend")]
fn run_winit(args: &CliArgs, output_profiles: &[OutputProfileConfig]) -> Result<(), String> {
    use std::cell::RefCell;
    use std::rc::Rc;

    use calloop::generic::Generic;
    use calloop::{EventLoop, Interest, Mode as CalloopMode, PostAction};
    use smithay::backend::input::{
        AbsolutePositionEvent, Event as InputEventTrait, InputEvent, KeyboardKeyEvent,
        PointerButtonEvent, PointerMotionEvent, TouchEvent,
    };
    use smithay::backend::renderer::glow::GlowRenderer;
    use smithay::backend::renderer::ImportDma;
    use smithay::backend::winit::{self, WinitEvent};
    use smithay::reexports::wayland_server::Display;
    use smithay::reexports::winit::dpi::LogicalSize;
    use smithay::reexports::winit::window::Window as WinitWindow;
    use smithay::utils::{Logical, Size};
    use smithay::wayland::socket::ListeningSocketSource;
    use tycho_compositor::ipc::IpcServer;
    use tycho_compositor::state::TychoCompositorState;

    let (backend, winit_event_loop) = winit::init_from_attributes::<GlowRenderer>(
        WinitWindow::default_attributes()
            .with_inner_size(LogicalSize::new(args.width as f64, args.height as f64))
            .with_title("Project-Tycho")
            .with_visible(true),
    )
    .map_err(|err| format!("failed to initialize winit backend: {err}"))?;

    let initial_size = backend.window_size();
    let initial_w = u32::try_from(initial_size.w).unwrap_or(args.width).max(1);
    let initial_h = u32::try_from(initial_size.h).unwrap_or(args.height).max(1);
    let initial_scale = backend.scale_factor();
    let backend = Rc::new(RefCell::new(backend));
    let backend_for_winit = Rc::clone(&backend);

    let mut event_loop: EventLoop<'static, TychoCompositorState> =
        EventLoop::try_new().map_err(|err| format!("failed to create event loop: {err}"))?;
    let display: Display<TychoCompositorState> =
        Display::new().map_err(|err| format!("failed to create Wayland display: {err}"))?;
    let display_handle = display.handle();

    let ipc_server = IpcServer::bind(&args.socket).map_err(|err| err.to_string())?;
    let mut state =
        TychoCompositorState::new(display_handle, initial_w, initial_h, Some(ipc_server));
    let winit_profile = output_profiles
        .iter()
        .find(|profile| profile.connector == "tycho-0")
        .or_else(|| (output_profiles.len() == 1).then(|| &output_profiles[0]));
    if let Some(profile) = winit_profile {
        state.set_output_display_policy(
            Some(profile.connector.clone()),
            profile.vrr,
            profile.allow_tearing,
        );
    }
    state.attach_idle_notifier(event_loop.handle());
    state
        .attach_ipc_event_source(event_loop.handle())
        .map_err(|err| err.to_string())?;
    state.resize_output(initial_w, initial_h, initial_scale);
    let dmabuf_formats = backend
        .borrow_mut()
        .renderer()
        .dmabuf_formats()
        .into_iter()
        .collect();
    let _ = state.init_dmabuf_global(dmabuf_formats);
    let backend_for_dmabuf = Rc::clone(&backend);
    state.set_dmabuf_validator(move |dmabuf| {
        backend_for_dmabuf
            .try_borrow_mut()
            .is_ok_and(|mut b| b.renderer().import_dmabuf(dmabuf, None).is_ok())
    });

    let listening_socket = ListeningSocketSource::new_auto()
        .map_err(|err| format!("failed to bind Wayland socket: {err}"))?;
    let wayland_socket_name = listening_socket
        .socket_name()
        .to_string_lossy()
        .into_owned();
    state.set_wayland_display(wayland_socket_name.clone());

    event_loop
        .handle()
        .insert_source(listening_socket, |client_stream, _, state| {
            state.accept_wayland_client(client_stream);
        })
        .map_err(|err| format!("failed to register Wayland socket source: {err}"))?;

    event_loop
        .handle()
        .insert_source(
            Generic::new(display, Interest::READ, CalloopMode::Level),
            |_, display, state| {
                // SAFETY: `display` is owned exclusively by this event source on the main loop.
                unsafe {
                    let _ = display.get_mut().dispatch_clients(state);
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|err| format!("failed to register Wayland display source: {err}"))?;

    if args.enable_xwayland {
        #[cfg(feature = "xwayland")]
        state.spawn_xwayland(event_loop.handle())?;
        #[cfg(not(feature = "xwayland"))]
        return Err(
            "XWayland support is not compiled in (rebuild tycho-compositor with `--features xwayland`)"
                .to_string(),
        );
    }

    event_loop
        .handle()
        .insert_source(winit_event_loop, move |event, _, state| match event {
            WinitEvent::Resized { size, scale_factor } => {
                let w = u32::try_from(size.w).unwrap_or(1).max(1);
                let h = u32::try_from(size.h).unwrap_or(1).max(1);
                state.resize_output(w, h, scale_factor);
                backend_for_winit.borrow().window().request_redraw();
            }
            WinitEvent::Redraw => {
                let mut backend = backend_for_winit.borrow_mut();
                let age = backend.buffer_age().unwrap_or(0);
                let (render_ok, render_damage) = match backend.bind() {
                    Ok((renderer, mut framebuffer)) => {
                        match tycho_compositor::capture::render_output_or_lock_glow(
                            state,
                            renderer,
                            &mut framebuffer,
                            age,
                            None,
                            false,
                        ) {
                            Ok(damage) => (true, damage),
                            Err(err) => {
                                error!(error = %err, "winit render_output failed");
                                (false, None)
                            }
                        }
                    }
                    Err(err) => {
                        error!(error = %err, "winit backend.bind failed");
                        (false, None)
                    }
                };

                match backend.submit(render_damage.as_deref()) {
                    Ok(()) => {
                        if render_ok {
                            let _ = state.confirm_pending_session_lock();
                        }
                    }
                    Err(err) => {
                        error!(error = %err, "winit backend.submit failed");
                    }
                }
                let damaged = render_damage
                    .as_ref()
                    .is_some_and(|rects| !rects.is_empty());
                state.fulfill_pending_screencopies_glow(backend.renderer(), damaged);

                let elapsed = state.start_time.elapsed();
                if state.is_session_locked() {
                    if let Some(lock_surface) = state.active_lock_surface() {
                        let output = state.output.clone();
                        send_frames_surface_tree(
                            lock_surface.wl_surface(),
                            &output,
                            elapsed,
                            Some(Duration::ZERO),
                            |_, _| Some(output.clone()),
                        );
                    }
                } else {
                    for window in state.space.elements() {
                        window.send_frame(&state.output, elapsed, Some(Duration::ZERO), |_, _| {
                            Some(state.output.clone())
                        });
                    }
                    {
                        let mut layer_map = layer_map_for_output(&state.output);
                        for layer in layer_map.layers() {
                            layer.send_frame(
                                &state.output,
                                elapsed,
                                Some(Duration::ZERO),
                                |_, _| Some(state.output.clone()),
                            );
                        }
                        layer_map.cleanup();
                    }
                }
                if let CursorImageStatus::Surface(cursor_surface) = state.cursor_status() {
                    let output = state.output.clone();
                    send_frames_surface_tree(
                        &cursor_surface,
                        &output,
                        elapsed,
                        Some(Duration::ZERO),
                        |_, _| Some(output.clone()),
                    );
                }

                state.space.refresh();
                state.popups.cleanup();
                let _ = state.display_handle.flush_clients();
            }
            WinitEvent::CloseRequested => {
                state.running = false;
            }
            WinitEvent::Input(input_event) => match input_event {
                InputEvent::Keyboard { event } => {
                    let _ = state.process_seat_key_input(
                        event.key_code(),
                        event.state(),
                        event.time_msec(),
                    );
                }
                InputEvent::PointerMotion { event } => {
                    state.handle_pointer_motion_delta(
                        (
                            PointerMotionEvent::<winit::WinitInput>::delta_x(&event),
                            PointerMotionEvent::<winit::WinitInput>::delta_y(&event),
                        ),
                        InputEventTrait::<winit::WinitInput>::time_msec(&event),
                    );
                }
                InputEvent::PointerMotionAbsolute { event } => {
                    let (w, h) = state.workspaces.output_dimensions();
                    let size = Size::<i32, Logical>::from((w as i32, h as i32));
                    let pos = event.position_transformed(size);
                    state.handle_pointer_motion_logical((pos.x, pos.y), event.time_msec());
                }
                InputEvent::PointerButton { event } => {
                    state.handle_pointer_button(
                        event.button_code(),
                        event.state(),
                        event.time_msec(),
                    );
                }
                InputEvent::PointerAxis { event } => {
                    state.handle_pointer_axis::<winit::WinitInput>(&event);
                }
                InputEvent::TouchDown { event } => {
                    let (w, h) = state.workspaces.output_dimensions();
                    let size = Size::<i32, Logical>::from((w as i32, h as i32));
                    let pos = event.position_transformed(size);
                    state.handle_touch_down(event.slot(), (pos.x, pos.y), event.time_msec());
                }
                InputEvent::TouchMotion { event } => {
                    let (w, h) = state.workspaces.output_dimensions();
                    let size = Size::<i32, Logical>::from((w as i32, h as i32));
                    let pos = event.position_transformed(size);
                    state.handle_touch_motion(event.slot(), (pos.x, pos.y), event.time_msec());
                }
                InputEvent::TouchUp { event } => {
                    state.handle_touch_up(event.slot(), event.time_msec());
                }
                InputEvent::TouchFrame { .. } => {
                    state.handle_touch_frame();
                }
                InputEvent::TouchCancel { .. } => {
                    state.handle_touch_cancel();
                }
                _ => {}
            },
            WinitEvent::Focus(_) => {}
        })
        .map_err(|err| format!("failed to register winit event source: {err}"))?;

    info!(
        WAYLAND_DISPLAY = %wayland_socket_name,
        TYCHO_COMPOSITOR_SOCK = %args.socket.display(),
        width = initial_w,
        height = initial_h,
        "tycho-compositor winit backend started"
    );

    backend.borrow().window().request_redraw();
    let _ = state.take_needs_redraw();

    while state.running {
        let timeout = if state.has_active_ipc_clients() {
            Some(Duration::from_millis(16))
        } else {
            None
        };
        event_loop
            .dispatch(timeout, &mut state)
            .map_err(|err| format!("event loop dispatch failed: {err}"))?;
        state.poll_ipc();
        state.space.refresh();
        layer_map_for_output(&state.output).cleanup();
        state.popups.cleanup();
        state.cleanup_dead_lock_surfaces();
        let _ = state.display_handle.flush_clients();
        if state.take_needs_redraw() || state.has_immediate_screencopy() {
            backend.borrow().window().request_redraw();
        }
    }

    info!("tycho-compositor winit backend shutting down cleanly");
    Ok(())
}

#[cfg(not(feature = "winit-backend"))]
fn run_winit(_args: &CliArgs, _output_profiles: &[OutputProfileConfig]) -> Result<(), String> {
    Err("winit backend is not compiled in (enable Cargo feature `winit-backend`)".to_string())
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => return ExitCode::SUCCESS,
        Err(msg) => {
            error!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    let output_profiles = match resolve_effective_output_profiles(args.outputs_config.as_deref()) {
        Ok(profiles) => profiles,
        Err(err) => {
            error!(
                path = ?args.outputs_config,
                error = %err,
                "failed to load output profiles"
            );
            return ExitCode::FAILURE;
        }
    };

    if args.check_init {
        return match check_init_headless(args.width, args.height, args.socket.clone()) {
            Ok((wl_socket, ipc_path)) => {
                info!(
                    WAYLAND_DISPLAY = %wl_socket,
                    TYCHO_COMPOSITOR_SOCK = %ipc_path.display(),
                    "tycho-compositor --check-init succeeded"
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                error!(error = %err, "tycho-compositor --check-init failed");
                ExitCode::FAILURE
            }
        };
    }

    let result = match args.backend {
        Backend::Headless => run_headless(&args, &output_profiles),
        Backend::Winit => run_winit(&args, &output_profiles),
        Backend::Drm => run_drm_compositor(DrmBackendConfig {
            output_profiles,
            ipc_socket_path: Some(args.socket.clone()),
            enable_xwayland: args.enable_xwayland,
        })
        .map_err(|err| err.to_string()),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            error!("{msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_accepts_xwayland_flag_and_defaults_false() {
        let headless = parse_args_from(["--backend", "headless"])
            .expect("headless args should parse")
            .expect("headless args should return Some");
        assert!(!headless.enable_xwayland);

        let winit = parse_args_from([
            "--backend",
            "winit",
            "--xwayland",
            "--width",
            "1920",
            "--height",
            "1080",
        ])
        .expect("winit args with --xwayland should parse")
        .expect("winit args with --xwayland should return Some");
        assert!(winit.enable_xwayland);
        assert_eq!(winit.width, 1920);
        assert_eq!(winit.height, 1080);

        assert!(parse_args_from(["--help"])
            .expect("--help should parse")
            .is_none());
    }

    #[test]
    fn parse_args_accepts_outputs_config_and_rejects_missing_value() {
        let with_cfg = parse_args_from(["--outputs-config", "/etc/tycho/outputs.toml"])
            .expect("--outputs-config with path should parse")
            .expect("--outputs-config should return Some");
        assert_eq!(
            with_cfg.outputs_config,
            Some(PathBuf::from("/etc/tycho/outputs.toml"))
        );

        let without_cfg = parse_args_from(["--backend", "headless"])
            .expect("args without --outputs-config should parse")
            .expect("args should return Some");
        assert_eq!(without_cfg.outputs_config, None);

        let missing = parse_args_from(["--outputs-config"]);
        assert!(
            missing.is_err(),
            "bare --outputs-config without value must return Err"
        );
    }
}
