use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use tracing::{error, info};
use tycho_compositor::drm_backend::{run_drm_compositor, DrmBackendConfig};
use tycho_compositor::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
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
    check_init: bool,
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

fn parse_args() -> Result<Option<CliArgs>, String> {
    let mut backend = default_backend();
    let mut width = DEFAULT_OUTPUT_WIDTH;
    let mut height = DEFAULT_OUTPUT_HEIGHT;
    let mut socket = default_ipc_socket_path();
    let mut check_init = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--backend" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--backend requires a value (headless|winit|drm)".to_string())?;
                backend = match value.as_str() {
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
                socket = PathBuf::from(value);
            }
            "--check-init" => {
                check_init = true;
            }
            "--help" | "-h" => {
                println!(
                    "Usage: tycho-compositor [--backend <headless|winit|drm>] [--width <u32>] [--height <u32>] [--socket <PATH>] [--check-init]"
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
        check_init,
    }))
}

fn run_headless(args: &CliArgs) -> Result<(), String> {
    let mut bootstrap = init_headless_compositor(args.width, args.height, args.socket.clone())
        .map_err(|err| err.to_string())?;

    info!(
        WAYLAND_DISPLAY = %bootstrap.wayland_socket_name,
        TYCHO_COMPOSITOR_SOCK = %bootstrap.ipc_socket_path.display(),
        width = args.width,
        height = args.height,
        "tycho-compositor headless backend started"
    );

    while bootstrap.state.running {
        bootstrap
            .event_loop
            .dispatch(Some(Duration::from_millis(16)), &mut bootstrap.state)
            .map_err(|err| format!("event loop dispatch failed: {err}"))?;
        bootstrap.state.poll_ipc();
        bootstrap.state.space.refresh();
        bootstrap.state.popups.cleanup();
        let _ = bootstrap.state.display_handle.flush_clients();
    }

    info!("tycho-compositor headless backend shutting down cleanly");
    Ok(())
}

#[cfg(feature = "winit-backend")]
fn run_winit(args: &CliArgs) -> Result<(), String> {
    use calloop::generic::Generic;
    use calloop::{EventLoop, Interest, Mode as CalloopMode, PostAction};
    use smithay::backend::input::{
        AbsolutePositionEvent, ButtonState, Event as InputEventTrait, InputEvent, KeyState,
        KeyboardKeyEvent, PointerButtonEvent,
    };
    use smithay::backend::renderer::element::surface::WaylandSurfaceRenderElement;
    use smithay::backend::renderer::glow::GlowRenderer;
    use smithay::backend::winit::{self, WinitEvent};
    use smithay::desktop::space::render_output;
    use smithay::input::keyboard::FilterResult;
    use smithay::reexports::wayland_server::Display;
    use smithay::utils::{Logical, Size, SERIAL_COUNTER};
    use smithay::wayland::socket::ListeningSocketSource;
    use tycho_compositor::input::{CompositorAction, ModifierState};
    use tycho_compositor::ipc::IpcServer;
    use tycho_compositor::state::TychoCompositorState;

    let (mut backend, winit_event_loop) = winit::init::<GlowRenderer>()
        .map_err(|err| format!("failed to initialize winit backend: {err}"))?;

    let initial_size = backend.window_size();
    let initial_w = u32::try_from(initial_size.w).unwrap_or(args.width).max(1);
    let initial_h = u32::try_from(initial_size.h).unwrap_or(args.height).max(1);

    let mut event_loop: EventLoop<'static, TychoCompositorState> =
        EventLoop::try_new().map_err(|err| format!("failed to create event loop: {err}"))?;
    let display: Display<TychoCompositorState> =
        Display::new().map_err(|err| format!("failed to create Wayland display: {err}"))?;
    let display_handle = display.handle();

    let ipc_server = IpcServer::bind(&args.socket).map_err(|err| err.to_string())?;
    let mut state =
        TychoCompositorState::new(display_handle, initial_w, initial_h, Some(ipc_server));

    let listening_socket = ListeningSocketSource::new_auto()
        .map_err(|err| format!("failed to bind Wayland socket: {err}"))?;
    let wayland_socket_name = listening_socket
        .socket_name()
        .to_string_lossy()
        .into_owned();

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

    event_loop
        .handle()
        .insert_source(winit_event_loop, move |event, _, state| match event {
            WinitEvent::Resized { size, scale_factor } => {
                let w = u32::try_from(size.w).unwrap_or(1).max(1);
                let h = u32::try_from(size.h).unwrap_or(1).max(1);
                state.resize_output(w, h, scale_factor);
            }
            WinitEvent::Redraw => {
                let age = backend.buffer_age().unwrap_or(0);
                let render_damage = match backend.bind() {
                    Ok((renderer, mut framebuffer)) => {
                        let res = render_output::<
                            GlowRenderer,
                            WaylandSurfaceRenderElement<GlowRenderer>,
                            _,
                            _,
                        >(
                            &state.output,
                            renderer,
                            &mut framebuffer,
                            1.0,
                            age,
                            [&state.space],
                            &[],
                            &mut state.damage_tracker,
                            [0.08, 0.09, 0.11, 1.0],
                        );
                        match res {
                            Ok(output_res) => output_res.damage.cloned(),
                            Err(err) => {
                                error!(error = %err, "winit render_output failed");
                                None
                            }
                        }
                    }
                    Err(err) => {
                        error!(error = %err, "winit backend.bind failed");
                        None
                    }
                };

                if let Err(err) = backend.submit(render_damage.as_deref()) {
                    error!(error = %err, "winit backend.submit failed");
                }

                let elapsed = state.start_time.elapsed();
                for window in state.space.elements() {
                    window.send_frame(&state.output, elapsed, Some(Duration::ZERO), |_, _| {
                        Some(state.output.clone())
                    });
                }

                state.space.refresh();
                state.popups.cleanup();
                let _ = state.display_handle.flush_clients();
                backend.window().request_redraw();
            }
            WinitEvent::CloseRequested => {
                state.running = false;
            }
            WinitEvent::Input(input_event) => match input_event {
                InputEvent::Keyboard { event } => {
                    let key_state = event.state();
                    let pressed = key_state == KeyState::Pressed;
                    let serial = SERIAL_COUNTER.next_serial();
                    let time = event.time_msec();
                    let key_code = event.key_code();

                    let intercepted = state.seat.get_keyboard().and_then(|keyboard| {
                        keyboard.input::<CompositorAction, _>(
                            state,
                            key_code,
                            key_state,
                            serial,
                            time,
                            |state, modifiers, handle| {
                                let mod_state = ModifierState {
                                    logo: modifiers.logo,
                                    shift: modifiers.shift,
                                    ctrl: modifiers.ctrl,
                                    alt: modifiers.alt,
                                    caps_lock: modifiers.caps_lock,
                                    num_lock: modifiers.num_lock,
                                };
                                let outcome = state.input_router.handle_key(
                                    handle.modified_sym(),
                                    pressed,
                                    mod_state,
                                );
                                if let Some(ipc_event) = outcome.ipc_event {
                                    state.broadcast_ipc_event(&ipc_event);
                                }
                                match outcome.action {
                                    Some(action) => FilterResult::Intercept(action),
                                    None => FilterResult::Forward,
                                }
                            },
                        )
                    });

                    if let Some(action) = intercepted {
                        let _ = state.apply_action(action);
                    }
                }
                InputEvent::PointerMotionAbsolute { event } => {
                    let (w, h) = state.workspaces.output_dimensions();
                    let size = Size::<i32, Logical>::from((w as i32, h as i32));
                    let pos = event.position_transformed(size);
                    state.input_router.handle_pointer_motion(pos.x, pos.y);
                }
                InputEvent::PointerButton { event } => {
                    state.input_router.handle_pointer_button(
                        event.button_code(),
                        event.state() == ButtonState::Pressed,
                    );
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

    while state.running {
        event_loop
            .dispatch(Some(Duration::from_millis(16)), &mut state)
            .map_err(|err| format!("event loop dispatch failed: {err}"))?;
        state.poll_ipc();
        state.space.refresh();
        state.popups.cleanup();
        let _ = state.display_handle.flush_clients();
    }

    info!("tycho-compositor winit backend shutting down cleanly");
    Ok(())
}

#[cfg(not(feature = "winit-backend"))]
fn run_winit(_args: &CliArgs) -> Result<(), String> {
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
        Backend::Headless => run_headless(&args),
        Backend::Winit => run_winit(&args),
        Backend::Drm => run_drm_compositor(DrmBackendConfig {
            output_profiles: Vec::new(),
            ipc_socket_path: Some(args.socket.clone()),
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
