use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::{EventLoop, Interest, Mode as CalloopMode, PostAction};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::desktop::{PopupManager, Space, Window};
use smithay::input::{Seat, SeatState};
use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{
    ClientData, ClientId, DisconnectReason, InitError, ObjectId,
};
use smithay::reexports::wayland_server::{BindError, Display, DisplayHandle, Resource};
use smithay::utils::{Logical, Point, Size, Transform};
use smithay::wayland::compositor::{with_states, CompositorClientState, CompositorState};
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgShellState, XdgToplevelSurfaceData};
use smithay::wayland::shm::ShmState;
use smithay::wayland::socket::ListeningSocketSource;
use thiserror::Error;
use tycho_tiler::{PixelRect, TileId};

use crate::ipc::{IpcError, IpcServer};
use crate::layout_bridge::{OverflowPolicy, WorkspaceSet};

/// Default virtual output refresh rate in millihertz (`120 Hz`).
pub const DEFAULT_REFRESH_MHZ: i32 = 120_000;

/// Per-client Wayland state attached to each connected client.
#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

/// Errors produced when bootstrapping the compositor event loop and sockets.
#[derive(Debug, Error)]
pub enum CompositorInitError {
    #[error("failed to create calloop event loop: {0}")]
    EventLoop(#[from] calloop::Error),
    #[error("failed to create Wayland display: {0}")]
    Display(#[from] InitError),
    #[error("failed to bind Wayland listening socket: {0}")]
    WaylandSocket(#[from] BindError),
    #[error("failed to bind compositor IPC socket: {0}")]
    Ipc(#[from] IpcError),
    #[error("failed to register calloop event source: {0}")]
    EventSource(String),
}

/// Core `smithay` Wayland compositor state for Project-Tycho.
///
/// Owns protocol globals, damage tracking, seat/input state, `tycho-tiler`
/// [`WorkspaceSet`] orchestration, and the versioned Unix-socket [`IpcServer`].
pub struct TychoCompositorState {
    pub display_handle: DisplayHandle,
    pub space: Space<Window>,
    pub popups: PopupManager,
    pub compositor_state: CompositorState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Self>,
    pub seat: Seat<Self>,
    pub data_device_state: DataDeviceState,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    pub damage_tracker: OutputDamageTracker,
    pub output: Output,
    pub workspaces: WorkspaceSet,
    pub ipc_server: Option<IpcServer>,
    pub running: bool,
    pub start_time: Instant,
    next_tile_id: u64,
    surface_to_tile: HashMap<ObjectId, TileId>,
    tile_to_window: HashMap<TileId, Window>,
}

impl TychoCompositorState {
    /// Constructs compositor protocol states, a primary virtual [`Output`] at
    /// `width × height @ 120_000 mHz`, a damage tracker, and a [`WorkspaceSet`].
    pub fn new(
        display_handle: DisplayHandle,
        width: u32,
        height: u32,
        ipc_server: Option<IpcServer>,
    ) -> Self {
        let compositor_state = CompositorState::new::<Self>(&display_handle);
        let shm_state = ShmState::new::<Self>(&display_handle, Vec::new());
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&display_handle);

        let mut seat_state = SeatState::<Self>::new();
        let mut seat = seat_state.new_wl_seat(&display_handle, "tycho-seat-0");
        let _ = seat.add_keyboard(Default::default(), 200, 25);
        seat.add_pointer();

        let data_device_state = DataDeviceState::new::<Self>(&display_handle);
        let xdg_shell_state = XdgShellState::new::<Self>(&display_handle);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&display_handle);

        let output = Output::new(
            "tycho-0".to_string(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "Project-Tycho".to_string(),
                model: "Virtual Output".to_string(),
            },
        );
        let mode = OutputMode {
            size: (width as i32, height as i32).into(),
            refresh: DEFAULT_REFRESH_MHZ,
        };
        output.change_current_state(
            Some(mode),
            Some(Transform::Normal),
            Some(Scale::Integer(1)),
            Some((0, 0).into()),
        );
        output.set_preferred(mode);
        output.create_global::<Self>(&display_handle);

        let mut space = Space::default();
        space.map_output(&output, (0, 0));

        let damage_tracker = OutputDamageTracker::from_output(&output);
        let workspaces =
            WorkspaceSet::new(width, height, OverflowPolicy::NextWorkspace, Vec::new());

        Self {
            display_handle,
            space,
            popups: PopupManager::default(),
            compositor_state,
            shm_state,
            output_manager_state,
            seat_state,
            seat,
            data_device_state,
            xdg_shell_state,
            xdg_decoration_state,
            damage_tracker,
            output,
            workspaces,
            ipc_server,
            running: true,
            start_time: Instant::now(),
            next_tile_id: 1,
            surface_to_tile: HashMap::new(),
            tile_to_window: HashMap::new(),
        }
    }

    /// Allocates the next monotonic [`TileId`].
    pub fn allocate_tile_id(&mut self) -> TileId {
        let id = TileId(self.next_tile_id);
        self.next_tile_id = self.next_tile_id.saturating_add(1);
        id
    }

    /// Returns the [`TileId`] associated with `surface`, if mapped.
    pub fn tile_id_for_surface(&self, surface: &ToplevelSurface) -> Option<TileId> {
        self.surface_to_tile
            .get(&surface.wl_surface().id())
            .copied()
    }

    /// Maps a newly created `xdg_toplevel` using [`WorkspaceSet::map_window`],
    /// commits its instant-snap size and decoration state, and places the
    /// [`Window`] into [`Space`] with zero animation timers.
    pub fn map_toplevel(&mut self, surface: ToplevelSurface) -> TileId {
        let tile_id = self.allocate_tile_id();
        let (app_id, title) = with_states(surface.wl_surface(), |states| {
            let guard = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().ok());
            match guard {
                Some(data) => (data.app_id.clone().unwrap_or_default(), data.title.clone()),
                None => (String::new(), None),
            }
        });

        let commits = self
            .workspaces
            .map_window(tile_id, &app_id, title.as_deref());
        let initial_rect = commits
            .iter()
            .find(|(id, _, _)| *id == tile_id)
            .map(|(_, _, rect)| *rect)
            .unwrap_or_else(|| self.workspaces.usable_area());

        surface.with_pending_state(|state| {
            state.size = Some(Size::<i32, Logical>::from((
                initial_rect.width as i32,
                initial_rect.height as i32,
            )));
            state.states.set(xdg_toplevel::State::Activated);
            state.decoration_mode = Some(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        });
        surface.send_configure();

        let surface_id = surface.wl_surface().id();
        let window = Window::new_wayland_window(surface);
        self.space.map_element(
            window.clone(),
            Point::<i32, Logical>::from((initial_rect.x, initial_rect.y)),
            true,
        );
        self.surface_to_tile.insert(surface_id, tile_id);
        self.tile_to_window.insert(tile_id, window);

        // Apply any secondary tile moves emitted by `WorkspaceSet::map_window` immediately.
        for (moved_id, _, rect) in commits {
            if moved_id != tile_id {
                self.apply_window_rect(moved_id, rect);
            }
        }

        tile_id
    }

    /// Unmaps a destroyed `xdg_toplevel` from [`Space`] and [`WorkspaceSet`].
    pub fn unmap_toplevel(&mut self, surface: &ToplevelSurface) {
        let surface_id = surface.wl_surface().id();
        if let Some(tile_id) = self.surface_to_tile.remove(&surface_id) {
            if let Some(window) = self.tile_to_window.remove(&tile_id) {
                self.space.unmap_elem(&window);
            }
            let _ = self.workspaces.unmap_window(tile_id);
        }
    }

    /// Applies an instant-snap [`PixelRect`] to a tracked window in [`Space`] and
    /// sends its updated `xdg_toplevel` configure without animation timers.
    pub fn apply_window_rect(&mut self, tile_id: TileId, rect: PixelRect) {
        if let Some(window) = self.tile_to_window.get(&tile_id).cloned() {
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|state| {
                    state.size = Some(Size::<i32, Logical>::from((
                        rect.width as i32,
                        rect.height as i32,
                    )));
                });
                toplevel.send_configure();
            }
            self.space
                .map_element(window, Point::<i32, Logical>::from((rect.x, rect.y)), false);
        }
    }

    /// Updates the primary [`Output`] mode/scale, refreshes the damage tracker,
    /// and immediately re-commits [`WorkspaceSet`] usable-area geometry.
    pub fn resize_output(&mut self, width: u32, height: u32, scale_factor: f64) {
        let clamped_w = width.max(1);
        let clamped_h = height.max(1);
        let mode = OutputMode {
            size: (clamped_w as i32, clamped_h as i32).into(),
            refresh: DEFAULT_REFRESH_MHZ,
        };
        let scale = if scale_factor > 0.0 {
            Scale::Fractional(scale_factor)
        } else {
            Scale::Integer(1)
        };
        self.output
            .change_current_state(Some(mode), None, Some(scale), None);
        self.output.set_preferred(mode);
        self.damage_tracker = OutputDamageTracker::from_output(&self.output);

        let commits = self.workspaces.set_usable_area(0, 0, clamped_w, clamped_h);
        for (tile_id, _, rect) in commits {
            self.apply_window_rect(tile_id, rect);
        }
    }

    /// Polls the optional [`IpcServer`] once and stops the event loop if
    /// `ExitSession` was requested.
    pub fn poll_ipc(&mut self) {
        let Some(mut ipc) = self.ipc_server.take() else {
            return;
        };
        let _ = ipc.poll_once(&mut self.workspaces);
        if ipc.exit_requested() {
            self.running = false;
        }
        self.ipc_server = Some(ipc);
    }

    /// Inserts an accepted Wayland client stream into the display.
    pub fn accept_wayland_client(&mut self, stream: UnixStream) {
        if let Err(err) = self
            .display_handle
            .insert_client(stream, Arc::new(ClientState::default()))
        {
            tracing::warn!(error = %err, "failed to insert Wayland client");
        }
    }
}

/// Live headless compositor handles returned by [`init_headless_compositor`].
pub struct HeadlessBootstrap {
    pub event_loop: EventLoop<'static, TychoCompositorState>,
    pub state: TychoCompositorState,
    pub wayland_socket_name: String,
    pub ipc_socket_path: PathBuf,
}

/// Initializes a headless `smithay` compositor: `EventLoop`, `Display`,
/// `ListeningSocketSource`, `Output`, and `IpcServer`.
pub fn init_headless_compositor(
    width: u32,
    height: u32,
    ipc_socket_path: PathBuf,
) -> Result<HeadlessBootstrap, CompositorInitError> {
    let event_loop: EventLoop<'static, TychoCompositorState> = EventLoop::try_new()?;
    let display: Display<TychoCompositorState> = Display::new()?;
    let display_handle = display.handle();

    let ipc_server = IpcServer::bind(&ipc_socket_path)?;
    let state = TychoCompositorState::new(display_handle, width, height, Some(ipc_server));

    let listening_socket = ListeningSocketSource::new_auto()?;
    let wayland_socket_name = listening_socket
        .socket_name()
        .to_string_lossy()
        .into_owned();

    event_loop
        .handle()
        .insert_source(listening_socket, |client_stream, _, state| {
            state.accept_wayland_client(client_stream);
        })
        .map_err(|err| CompositorInitError::EventSource(err.to_string()))?;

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
        .map_err(|err| CompositorInitError::EventSource(err.to_string()))?;

    Ok(HeadlessBootstrap {
        event_loop,
        state,
        wayland_socket_name,
        ipc_socket_path,
    })
}

/// Executes the `--check-init` headless bootstrap sequence: binds Wayland and
/// IPC sockets, runs one non-blocking `EventLoop` dispatch tick, and returns
/// the bound socket identifiers cleanly.
pub fn check_init_headless(
    width: u32,
    height: u32,
    ipc_socket_path: PathBuf,
) -> Result<(String, PathBuf), CompositorInitError> {
    let mut bootstrap = init_headless_compositor(width, height, ipc_socket_path)?;
    bootstrap
        .event_loop
        .dispatch(Some(Duration::ZERO), &mut bootstrap.state)?;
    bootstrap.state.poll_ipc();
    let _ = bootstrap.state.display_handle.flush_clients();
    Ok((bootstrap.wayland_socket_name, bootstrap.ipc_socket_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tycho-compositor-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("failed to create temp test directory");
        dir
    }

    #[test]
    fn check_init_headless_bootstrap_succeeds() {
        let _guard = ENV_LOCK.lock().expect("env mutex poisoned");
        let dir = unique_temp_dir("check-init");
        let prev_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);

        let ipc_path = dir.join("tycho-compositor.sock");
        let result = check_init_headless(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            ipc_path.clone(),
        );

        match prev_runtime_dir {
            Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }

        let (wl_socket, bound_ipc_path) = result.expect("check_init_headless should succeed");
        assert!(
            wl_socket.starts_with("wayland-"),
            "expected wayland-* socket name, got {wl_socket}"
        );
        assert_eq!(bound_ipc_path, ipc_path);

        // Both sockets should be cleaned up after HeadlessBootstrap drops.
        assert!(
            !ipc_path.exists(),
            "IPC socket should be removed when HeadlessBootstrap drops"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
