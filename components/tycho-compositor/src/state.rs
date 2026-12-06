use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::{EventLoop, Interest, Mode as CalloopMode, PostAction};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::desktop::{layer_map_for_output, PopupManager, Space, Window};
use smithay::input::keyboard::Keysym;
use smithay::input::{Seat, SeatState};
use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{
    ClientData, ClientId, DisconnectReason, InitError, ObjectId,
};
use smithay::reexports::wayland_server::{BindError, Display, DisplayHandle, Resource};
use smithay::utils::{Logical, Point, Size, Transform, SERIAL_COUNTER};
use smithay::wayland::compositor::{with_states, CompositorClientState, CompositorState};
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer, WlrLayerShellState};
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgShellState, XdgToplevelSurfaceData};
use smithay::wayland::shm::ShmState;
use smithay::wayland::socket::ListeningSocketSource;
use thiserror::Error;
use tycho_tiler::{Edge, PixelRect, TileId};

use crate::input::{CompositorAction, InputRouter, ModifierState};
use crate::ipc::{IpcError, IpcEvent, IpcServer};
use crate::layout_bridge::{BridgeError, OverflowPolicy, WorkspaceSet};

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
    pub layer_shell_state: WlrLayerShellState,
    pub damage_tracker: OutputDamageTracker,
    pub output: Output,
    pub workspaces: WorkspaceSet,
    pub input_router: InputRouter,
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
        let layer_shell_state = WlrLayerShellState::new::<Self>(&display_handle);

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
            layer_shell_state,
            damage_tracker,
            output,
            workspaces,
            input_router: InputRouter::new(),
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

        self.refresh_keyboard_focus();
        self.broadcast_focus_changed();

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
            self.refresh_keyboard_focus();
            self.broadcast_focus_changed();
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

    /// Updates [`WorkspaceSet`] usable area and immediately commits instant-snap
    /// geometry updates to all tracked windows with zero animation frames.
    pub fn sync_usable_area(
        &mut self,
        usable_x: i32,
        usable_y: i32,
        usable_w: u32,
        usable_h: u32,
    ) -> Vec<(TileId, u32, PixelRect)> {
        let commits = self
            .workspaces
            .set_usable_area(usable_x, usable_y, usable_w, usable_h);
        for &(tile_id, _, rect) in &commits {
            self.apply_window_rect(tile_id, rect);
        }
        commits
    }

    /// Arranges `zwlr_layer_shell_v1` surfaces on `output`, reads its
    /// `non_exclusive_zone()`, updates [`WorkspaceSet`] usable area, commits
    /// instant-snap tile geometry, and refreshes keyboard focus for exclusive
    /// `Overlay` / `Top` layer surfaces.
    pub fn arrange_layers_and_resnap(&mut self, output: &Output) -> Vec<(TileId, u32, PixelRect)> {
        let zone = {
            let mut map = layer_map_for_output(output);
            map.arrange();
            map.non_exclusive_zone()
        };
        let (fallback_w, fallback_h) = self.workspaces.output_dimensions();
        let usable_w = u32::try_from(zone.size.w).unwrap_or(fallback_w).max(1);
        let usable_h = u32::try_from(zone.size.h).unwrap_or(fallback_h).max(1);
        let commits = self.sync_usable_area(zone.loc.x, zone.loc.y, usable_w, usable_h);
        self.refresh_keyboard_focus();
        commits
    }

    /// Assigns seat keyboard focus, giving priority to `Overlay` then `Top`
    /// layer surfaces requesting [`KeyboardInteractivity::Exclusive`], and
    /// falling back to the active workspace's focused toplevel surface.
    pub fn refresh_keyboard_focus(&mut self) {
        let exclusive_layer_surface = {
            let map = layer_map_for_output(&self.output);
            [Layer::Overlay, Layer::Top].into_iter().find_map(|layer| {
                map.layers_on(layer)
                    .rev()
                    .find(|surface| {
                        surface.cached_state().keyboard_interactivity
                            == KeyboardInteractivity::Exclusive
                    })
                    .map(|surface| surface.wl_surface().clone())
            })
        };

        let target = exclusive_layer_surface.or_else(|| {
            let focused = self.workspaces.focused_window()?;
            let window = self.tile_to_window.get(&focused)?;
            window.toplevel().map(|t| t.wl_surface().clone())
        });

        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
        }
    }

    /// Dispatches a unified [`CompositorAction`] from keyboard input (`winit` / `drm`)
    /// or IPC, immediately committing instant-snap window geometry and broadcasting
    /// [`IpcEvent::WorkspaceChanged`] / [`IpcEvent::FocusChanged`] to subscribers.
    pub fn apply_action(&mut self, action: CompositorAction) -> Vec<(TileId, u32, PixelRect)> {
        let prev_workspace = self.workspaces.active_workspace();
        let prev_focused = self.workspaces.focused_window();

        let commits = match action {
            CompositorAction::ResizeEdge(edge, direction) => self
                .workspaces
                .resize_active(edge, direction)
                .unwrap_or_default(),
            CompositorAction::MoveTile(direction) => {
                self.workspaces.move_active(direction).unwrap_or_default()
            }
            CompositorAction::EdgeJump(direction) => self
                .workspaces
                .edge_jump_active(direction)
                .unwrap_or_default(),
            CompositorAction::SwitchWorkspace(index) => {
                self.workspaces.switch_workspace(index).unwrap_or_default()
            }
            CompositorAction::ToggleFloating => {
                self.workspaces.toggle_floating_active().unwrap_or_default()
            }
            CompositorAction::ToggleFullscreen => self
                .workspaces
                .toggle_fullscreen_active()
                .unwrap_or_default(),
            CompositorAction::ApplyZonePreset(preset) => self
                .workspaces
                .apply_zone_preset(preset)
                .unwrap_or_default(),
            CompositorAction::ExitSession => {
                self.running = false;
                return Vec::new();
            }
        };

        for &(tile_id, _, rect) in &commits {
            self.apply_window_rect(tile_id, rect);
        }

        self.refresh_keyboard_focus();

        let active_workspace = self.workspaces.active_workspace();
        if !commits.is_empty() || active_workspace != prev_workspace {
            self.broadcast_ipc_event(&IpcEvent::WorkspaceChanged {
                active: active_workspace,
            });
        }

        if self.workspaces.focused_window() != prev_focused || active_workspace != prev_workspace {
            self.broadcast_focus_changed();
        }

        commits
    }

    /// Feeds a key event through [`InputRouter`], broadcasts any modifier lock
    /// event, and immediately executes any resulting [`CompositorAction`].
    pub fn handle_key_event(
        &mut self,
        keysym: Keysym,
        pressed: bool,
        modifiers: ModifierState,
    ) -> Vec<(TileId, u32, PixelRect)> {
        let outcome = self.input_router.handle_key(keysym, pressed, modifiers);
        if let Some(ipc_event) = outcome.ipc_event {
            self.broadcast_ipc_event(&ipc_event);
        }
        match outcome.action {
            Some(action) => self.apply_action(action),
            None => Vec::new(),
        }
    }

    /// Snaps a dragged floating window using the active Sticky modifier mode
    /// (`MagneticAll` when Sticky is held, `Free` otherwise) and commits immediately.
    pub fn drag_floating_window(
        &mut self,
        tile_id: TileId,
        proposed: PixelRect,
        threshold_px: u32,
    ) -> Result<PixelRect, BridgeError> {
        let mode = self.input_router.snap_mode();
        let snapped = self
            .workspaces
            .snap_floating_drag(tile_id, proposed, threshold_px, mode)?;
        self.apply_window_rect(tile_id, snapped);
        Ok(snapped)
    }

    /// Resizes a floating window's `edge` by `delta_px` alongside any coupled
    /// `EdgeBond` neighbors and commits all updated geometries immediately.
    pub fn resize_floating_window_seam(
        &mut self,
        tile_id: TileId,
        edge: Edge,
        delta_px: i32,
        min_size: (u32, u32),
    ) -> Result<Vec<(TileId, u32, PixelRect)>, BridgeError> {
        let commits = self
            .workspaces
            .resize_floating_seam(tile_id, edge, delta_px, min_size)?;
        for &(id, _, rect) in &commits {
            self.apply_window_rect(id, rect);
        }
        Ok(commits)
    }

    /// Broadcasts an [`IpcEvent`] to all subscribed IPC clients when IPC is active.
    pub fn broadcast_ipc_event(&mut self, event: &IpcEvent) {
        if let Some(ipc) = self.ipc_server.as_mut() {
            ipc.broadcast_event(event);
        }
    }

    fn broadcast_focus_changed(&mut self) {
        let focused = self.workspaces.focused_window();
        let app_id = focused
            .and_then(|id| self.workspaces.window_app_id(id))
            .map(str::to_string);
        self.broadcast_ipc_event(&IpcEvent::FocusChanged {
            window_id: focused.map(|id| id.0),
            app_id,
        });
    }

    /// Updates the primary [`Output`] mode/scale, refreshes the damage tracker,
    /// re-arranges layer-shell exclusive zones, and immediately re-commits
    /// [`WorkspaceSet`] usable-area geometry.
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

        let output = self.output.clone();
        let _ = self.arrange_layers_and_resnap(&output);
        self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
    }

    /// Polls the optional [`IpcServer`] once, synchronizes any IPC-mutated
    /// window geometries into [`Space`] and `xdg_toplevel` configures, and stops
    /// the event loop if `ExitSession` was requested.
    pub fn poll_ipc(&mut self) {
        let Some(mut ipc) = self.ipc_server.take() else {
            return;
        };

        let before_rects: Vec<(TileId, Option<PixelRect>)> = self
            .tile_to_window
            .keys()
            .copied()
            .map(|id| (id, self.workspaces.window_rect(id)))
            .collect();

        let _ = ipc.poll_once(&mut self.workspaces);
        if ipc.exit_requested() {
            self.running = false;
        }
        self.ipc_server = Some(ipc);

        let mut geometry_changed = false;
        for (tile_id, prev_rect) in before_rects {
            let current_rect = self.workspaces.window_rect(tile_id);
            if current_rect != prev_rect {
                if let Some(rect) = current_rect {
                    self.apply_window_rect(tile_id, rect);
                    geometry_changed = true;
                }
            }
        }
        if geometry_changed {
            self.refresh_keyboard_focus();
        }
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

    #[test]
    fn live_keybind_and_ipc_resize_commit_instant_snap() {
        use std::io::{BufRead, BufReader, Write};
        use std::thread;

        use smithay::input::keyboard::keysyms;
        use tycho_tiler::{lattice_to_pixels, Direction, Rect, StartupRule};

        use crate::ipc::{
            send_ipc_request, IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION,
        };

        let dir = unique_temp_dir("live-keybind-ipc");
        let ipc_path = dir.join("tycho-compositor.sock");

        let display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let ipc_server = IpcServer::bind(&ipc_path).expect("failed to bind IPC server");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            Some(ipc_server),
        );

        // Configure TILER_SPEC.md T1 startup rules on 5120x1440 (12x6 lattice):
        // a (0,0,4,2), b (0,2,4,6), c (4,0,8,4).
        let t1_rules = vec![
            StartupRule {
                app_id: "app.a".to_string(),
                title_substring: None,
                rect: Rect::new(0, 0, 4, 2).expect("valid T1 rect a"),
                workspace: 1,
                command: None,
            },
            StartupRule {
                app_id: "app.b".to_string(),
                title_substring: None,
                rect: Rect::new(0, 2, 4, 6).expect("valid T1 rect b"),
                workspace: 1,
                command: None,
            },
            StartupRule {
                app_id: "app.c".to_string(),
                title_substring: None,
                rect: Rect::new(4, 0, 8, 4).expect("valid T1 rect c"),
                workspace: 1,
                command: None,
            },
        ];
        state.workspaces = WorkspaceSet::new(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            OverflowPolicy::NextWorkspace,
            t1_rules,
        );

        // Map b, c, then a so `a` is the focused window on workspace 1.
        let id_b = state.allocate_tile_id();
        let id_c = state.allocate_tile_id();
        let id_a = state.allocate_tile_id();
        let _ = state.workspaces.map_window(id_b, "app.b", None);
        let _ = state.workspaces.map_window(id_c, "app.c", None);
        let _ = state.workspaces.map_window(id_a, "app.a", None);
        assert_eq!(state.workspaces.focused_window(), Some(id_a));

        // Connect an IPC event subscriber and promote it via poll_ipc.
        let mut sub_stream =
            UnixStream::connect(&ipc_path).expect("failed to connect IPC subscriber");
        sub_stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("failed to set subscriber read timeout");
        let sub_req = serde_json::to_string(&IpcRequest {
            version: IPC_PROTOCOL_VERSION,
            command: IpcCommand::SubscribeEvents,
        })
        .expect("failed to serialize SubscribeEvents");
        writeln!(sub_stream, "{sub_req}").expect("failed to write SubscribeEvents");
        sub_stream.flush().expect("failed to flush SubscribeEvents");

        state.poll_ipc();

        let mut sub_reader = BufReader::new(sub_stream);
        let mut sub_ack_line = String::new();
        sub_reader
            .read_line(&mut sub_ack_line)
            .expect("failed to read SubscribeEvents ack");
        let sub_ack: IpcResponse =
            serde_json::from_str(&sub_ack_line).expect("failed to decode SubscribeEvents ack");
        assert_eq!(
            sub_ack,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Subscribed,
            }
        );

        // Trigger Meta + W + Up through InputRouter -> apply_action.
        let meta = ModifierState {
            logo: true,
            ..ModifierState::default()
        };
        let press_w = state
            .input_router
            .handle_key(Keysym::new(keysyms::KEY_w), true, meta);
        assert_eq!(press_w.action, None);

        let press_up = state
            .input_router
            .handle_key(Keysym::new(keysyms::KEY_Up), true, meta);
        let action = press_up
            .action
            .expect("Meta + W + Up must emit ResizeEdge(Top, Up)");
        assert_eq!(
            action,
            CompositorAction::ResizeEdge(Edge::Top, Direction::Up)
        );

        let commits = state.apply_action(action);
        assert_eq!(commits.len(), 3, "T1 resize must settle all 3 windows");

        let expected_a = lattice_to_pixels(
            Rect::new(0, 0, 4, 4).expect("valid expected T1 rect a"),
            12,
            6,
            0,
            0,
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
        );
        let expected_b = lattice_to_pixels(
            Rect::new(4, 0, 8, 4).expect("valid expected T1 rect b"),
            12,
            6,
            0,
            0,
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
        );
        let expected_c = lattice_to_pixels(
            Rect::new(8, 0, 12, 4).expect("valid expected T1 rect c"),
            12,
            6,
            0,
            0,
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
        );

        assert_eq!(state.workspaces.window_rect(id_a), Some(expected_a));
        assert_eq!(state.workspaces.window_rect(id_b), Some(expected_b));
        assert_eq!(state.workspaces.window_rect(id_c), Some(expected_c));

        // Verify subscribed IPC client received WorkspaceChanged.
        let mut event_line = String::new();
        sub_reader
            .read_line(&mut event_line)
            .expect("failed to read broadcast IPC event");
        let event: IpcEvent =
            serde_json::from_str(&event_line).expect("failed to decode broadcast IPC event");
        assert_eq!(event, IpcEvent::WorkspaceChanged { active: 1 });

        // Query state and dispatch a live resize via IpcServer over TYCHO_COMPOSITOR_SOCK.
        let ipc_path_query = ipc_path.clone();
        let query_handle = thread::spawn(move || {
            let state_resp = send_ipc_request(
                &ipc_path_query,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::GetState,
                },
            )
            .expect("IPC GetState failed");
            let resize_resp = send_ipc_request(
                &ipc_path_query,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::ResizeActive {
                        edge: Edge::Top,
                        direction: Direction::Down,
                    },
                },
            )
            .expect("IPC ResizeActive failed");
            (state_resp, resize_resp)
        });

        for _ in 0..50 {
            state.poll_ipc();
            if query_handle.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }

        let (state_resp, resize_resp) = query_handle.join().expect("IPC client thread panicked");
        match state_resp {
            IpcResponse::Ok {
                version,
                payload: IpcPayload::State(snapshot),
            } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(snapshot.active_workspace, 1);
                assert_eq!(snapshot.focused_window, Some(id_a.0));
                assert_eq!(snapshot.focused_app_id.as_deref(), Some("app.a"));
            }
            other => panic!("unexpected GetState response: {other:?}"),
        }

        let expected_a_shrunk = lattice_to_pixels(
            Rect::new(0, 0, 4, 2).expect("valid expected shrunk rect a"),
            12,
            6,
            0,
            0,
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
        );
        match resize_resp {
            IpcResponse::Ok {
                version,
                payload: IpcPayload::GeometryCommits(ipc_commits),
            } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert!(
                    ipc_commits.contains(&(id_a, 1, expected_a_shrunk)),
                    "expected shrunk tile `a` commit in {ipc_commits:?}"
                );
            }
            other => panic!("unexpected ResizeActive response: {other:?}"),
        }
        assert_eq!(state.workspaces.window_rect(id_a), Some(expected_a_shrunk));

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }
}
