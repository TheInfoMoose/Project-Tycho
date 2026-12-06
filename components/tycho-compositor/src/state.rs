use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::{EventLoop, Interest, Mode as CalloopMode, PostAction};
use smithay::backend::input::{ButtonState, KeyState};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::desktop::{layer_map_for_output, PopupManager, Space, Window, WindowSurfaceType};
use smithay::input::keyboard::{FilterResult, Keycode, Keysym};
use smithay::input::pointer::{ButtonEvent, MotionEvent};
use smithay::input::{Seat, SeatState};
use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{
    ClientData, ClientId, DisconnectReason, InitError, ObjectId,
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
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
use crate::layout_bridge::{BridgeError, OverflowPolicy, WindowMode, WorkspaceSet};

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

#[derive(Debug, Clone, Copy)]
struct FloatingDragState {
    tile_id: TileId,
    start_pointer: (f64, f64),
    start_rect: PixelRect,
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
    needs_redraw: bool,
    next_tile_id: u64,
    pending_toplevels: HashMap<ObjectId, ToplevelSurface>,
    surface_to_tile: HashMap<ObjectId, TileId>,
    tile_to_window: HashMap<TileId, Window>,
    floating_drag: Option<FloatingDragState>,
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
            needs_redraw: true,
            next_tile_id: 1,
            pending_toplevels: HashMap::new(),
            surface_to_tile: HashMap::new(),
            tile_to_window: HashMap::new(),
            floating_drag: None,
        }
    }

    /// Marks the compositor output as requiring a redraw on the next frame tick.
    pub fn request_redraw(&mut self) {
        self.needs_redraw = true;
    }

    /// Returns `true` when compositor state or client surfaces have changed since
    /// the last redraw was consumed.
    pub const fn needs_redraw(&self) -> bool {
        self.needs_redraw
    }

    /// Consumes and clears the dirty redraw flag, returning its previous value.
    pub fn take_needs_redraw(&mut self) -> bool {
        std::mem::replace(&mut self.needs_redraw, false)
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

    pub(crate) fn tile_id_for_wl_surface(&self, surface: &WlSurface) -> Option<TileId> {
        self.surface_to_tile.get(&surface.id()).copied()
    }

    pub(crate) fn window_for_wl_surface(&self, surface: &WlSurface) -> Option<Window> {
        let tile_id = self.tile_id_for_wl_surface(surface)?;
        self.tile_to_window.get(&tile_id).cloned()
    }

    pub(crate) fn queue_pending_toplevel(&mut self, surface: ToplevelSurface) {
        self.pending_toplevels
            .insert(surface.wl_surface().id(), surface);
    }

    pub(crate) fn take_pending_toplevel(&mut self, surface: &WlSurface) -> Option<ToplevelSurface> {
        self.pending_toplevels.remove(&surface.id())
    }

    pub(crate) fn is_pending_toplevel(&self, surface: &ToplevelSurface) -> bool {
        self.pending_toplevels
            .contains_key(&surface.wl_surface().id())
    }

    fn exclusive_layer_surface(&self) -> Option<WlSurface> {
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

        let is_fullscreen = matches!(
            self.workspaces.window_mode(tile_id),
            Some(WindowMode::Fullscreen { .. })
        );
        let should_be_activated = self.exclusive_layer_surface().is_none()
            && self.workspaces.window_workspace(tile_id)
                == Some(self.workspaces.active_workspace())
            && self.workspaces.focused_window() == Some(tile_id);

        surface.with_pending_state(|state| {
            state.size = Some(Size::<i32, Logical>::from((
                initial_rect.width as i32,
                initial_rect.height as i32,
            )));
            if should_be_activated {
                state.states.set(xdg_toplevel::State::Activated);
            } else {
                state.states.unset(xdg_toplevel::State::Activated);
            }
            if is_fullscreen {
                state.states.set(xdg_toplevel::State::Fullscreen);
            } else {
                state.states.unset(xdg_toplevel::State::Fullscreen);
            }
            state.decoration_mode = Some(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        });
        surface.send_configure();

        let surface_id = surface.wl_surface().id();
        let window = Window::new_wayland_window(surface);
        self.surface_to_tile.insert(surface_id, tile_id);
        self.tile_to_window.insert(tile_id, window);

        // Apply any secondary tile moves emitted by `WorkspaceSet::map_window` immediately.
        for (moved_id, _, rect) in commits {
            if moved_id != tile_id {
                self.apply_window_rect(moved_id, rect);
            }
        }

        self.sync_active_workspace_space();
        self.refresh_keyboard_focus();
        self.broadcast_focus_changed();
        self.request_redraw();

        tile_id
    }

    /// Unmaps a destroyed `xdg_toplevel` from [`Space`] and [`WorkspaceSet`].
    pub fn unmap_toplevel(&mut self, surface: &ToplevelSurface) {
        let surface_id = surface.wl_surface().id();
        self.pending_toplevels.remove(&surface_id);
        if let Some(tile_id) = self.surface_to_tile.remove(&surface_id) {
            if self
                .floating_drag
                .is_some_and(|drag| drag.tile_id == tile_id)
            {
                self.floating_drag = None;
            }
            if let Some(window) = self.tile_to_window.remove(&tile_id) {
                self.space.unmap_elem(&window);
            }
            let _ = self.workspaces.unmap_window(tile_id);
            self.refresh_keyboard_focus();
            self.broadcast_focus_changed();
            self.request_redraw();
        }
    }

    /// Applies an instant-snap [`PixelRect`] to a tracked window in [`Space`] and
    /// sends its updated `xdg_toplevel` configure without animation timers.
    pub fn apply_window_rect(&mut self, tile_id: TileId, rect: PixelRect) {
        if let Some(window) = self.tile_to_window.get(&tile_id).cloned() {
            let is_fullscreen = matches!(
                self.workspaces.window_mode(tile_id),
                Some(WindowMode::Fullscreen { .. })
            );
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|state| {
                    state.size = Some(Size::<i32, Logical>::from((
                        rect.width as i32,
                        rect.height as i32,
                    )));
                    if is_fullscreen {
                        state.states.set(xdg_toplevel::State::Fullscreen);
                    } else {
                        state.states.unset(xdg_toplevel::State::Fullscreen);
                    }
                });
                toplevel.send_configure();
            }
            if self.workspaces.window_workspace(tile_id) == Some(self.workspaces.active_workspace())
            {
                self.space.map_element(
                    window,
                    Point::<i32, Logical>::from((rect.x, rect.y)),
                    false,
                );
            } else {
                self.space.unmap_elem(&window);
            }
            self.request_redraw();
        }
    }

    /// Synchronizes [`Space`] so it contains only windows belonging to the active
    /// workspace, positioned at their committed `(rect.x, rect.y)` coordinates.
    pub fn sync_active_workspace_space(&mut self) {
        let active_ws = self.workspaces.active_workspace();
        let tracked: Vec<(TileId, Window)> = self
            .tile_to_window
            .iter()
            .map(|(&id, window)| (id, window.clone()))
            .collect();

        for (tile_id, window) in tracked {
            if self.workspaces.window_workspace(tile_id) == Some(active_ws) {
                let rect = self
                    .workspaces
                    .window_rect(tile_id)
                    .unwrap_or_else(|| self.workspaces.usable_area());
                self.space.map_element(
                    window,
                    Point::<i32, Logical>::from((rect.x, rect.y)),
                    false,
                );
            } else {
                self.space.unmap_elem(&window);
            }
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
    ///
    /// Also synchronizes `xdg_toplevel::State::Activated` across all mapped
    /// toplevels so only the active workspace's focused toplevel is activated
    /// (when no exclusive layer surface holds focus).
    pub fn refresh_keyboard_focus(&mut self) {
        let exclusive_layer_surface = self.exclusive_layer_surface();
        let active_ws = self.workspaces.active_workspace();
        let active_focused = if exclusive_layer_surface.is_none() {
            self.workspaces
                .focused_window()
                .filter(|&id| self.workspaces.window_workspace(id) == Some(active_ws))
        } else {
            None
        };

        for (&tile_id, window) in &self.tile_to_window {
            let should_activate = active_focused == Some(tile_id);
            if let Some(toplevel) = window.toplevel() {
                let changed = toplevel.with_pending_state(|state| {
                    let was_activated = state.states.contains(xdg_toplevel::State::Activated);
                    if should_activate {
                        state.states.set(xdg_toplevel::State::Activated);
                    } else {
                        state.states.unset(xdg_toplevel::State::Activated);
                    }
                    was_activated != should_activate
                });
                if changed {
                    toplevel.send_configure();
                }
            }
        }

        let target = exclusive_layer_surface.or_else(|| {
            let focused = active_focused?;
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

        self.sync_active_workspace_space();
        self.refresh_keyboard_focus();
        self.request_redraw();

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

    /// Feeds a raw XKB keycode through the seat keyboard filter, intercepting
    /// compositor bindings and `Meta + W/A/S/D` chord prefix/release events so
    /// they never leak to focused Wayland clients.
    ///
    /// Returns `true` when the key event was intercepted by the compositor and
    /// `false` when forwarded to the focused client.
    pub fn process_seat_key_input(
        &mut self,
        key_code: Keycode,
        key_state: KeyState,
        time_msec: u32,
    ) -> bool {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return false;
        };
        let pressed = key_state == KeyState::Pressed;
        let serial = SERIAL_COUNTER.next_serial();

        let intercepted = keyboard.input::<Option<CompositorAction>, _>(
            self,
            key_code,
            key_state,
            serial,
            time_msec,
            |state, modifiers, handle| {
                let mod_state = ModifierState {
                    logo: modifiers.logo,
                    shift: modifiers.shift,
                    ctrl: modifiers.ctrl,
                    alt: modifiers.alt,
                    caps_lock: modifiers.caps_lock,
                    num_lock: modifiers.num_lock,
                };
                let outcome =
                    state
                        .input_router
                        .handle_key(handle.modified_sym(), pressed, mod_state);
                if let Some(ipc_event) = outcome.ipc_event {
                    state.broadcast_ipc_event(&ipc_event);
                }
                if outcome.consumed {
                    FilterResult::Intercept(outcome.action)
                } else {
                    FilterResult::Forward
                }
            },
        );

        match intercepted {
            Some(maybe_action) => {
                if let Some(action) = maybe_action {
                    let _ = self.apply_action(action);
                }
                true
            }
            None => false,
        }
    }

    fn layer_surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let map = layer_map_for_output(&self.output);
        for layer_kind in [Layer::Overlay, Layer::Top] {
            for layer in map.layers_on(layer_kind).rev() {
                if let Some(geo) = map.layer_geometry(layer) {
                    let rel = pos - geo.loc.to_f64();
                    if let Some((surface, surf_loc)) =
                        layer.surface_under(rel, WindowSurfaceType::ALL)
                    {
                        return Some((surface, (geo.loc + surf_loc).to_f64()));
                    }
                }
            }
        }
        None
    }

    fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        if let Some(layer_hit) = self.layer_surface_under(pos) {
            return Some(layer_hit);
        }
        if let Some((window, window_loc)) = self.space.element_under(pos) {
            let rel = pos - window_loc.to_f64();
            if let Some((surface, surf_loc)) = window.surface_under(rel, WindowSurfaceType::ALL) {
                return Some((surface, (window_loc + surf_loc).to_f64()));
            }
        }
        None
    }

    /// Processes absolute logical pointer motion, updating any active floating
    /// window Sticky-drag grab and forwarding [`MotionEvent`] + `frame` through
    /// the seat pointer.
    pub fn handle_pointer_motion_logical(&mut self, pos: (f64, f64), time_msec: u32) {
        self.input_router.handle_pointer_motion(pos.0, pos.1);

        if let Some(drag) = self.floating_drag {
            let dx = (pos.0 - drag.start_pointer.0).round() as i32;
            let dy = (pos.1 - drag.start_pointer.1).round() as i32;
            let proposed = PixelRect {
                x: drag.start_rect.x + dx,
                y: drag.start_rect.y + dy,
                width: drag.start_rect.width,
                height: drag.start_rect.height,
            };
            if self
                .drag_floating_window(drag.tile_id, proposed, 16)
                .is_err()
            {
                self.floating_drag = None;
            }
        }

        let location = Point::<f64, Logical>::from(pos);
        let under = self.surface_under(location);
        if let Some(pointer) = self.seat.get_pointer() {
            let serial = SERIAL_COUNTER.next_serial();
            pointer.motion(
                self,
                under,
                &MotionEvent {
                    location,
                    serial,
                    time: time_msec,
                },
            );
            pointer.frame(self);
        }
    }

    /// Processes relative pointer motion by clamping `pointer_position + delta`
    /// within the active output bounds and delegating to
    /// [`Self::handle_pointer_motion_logical`].
    pub fn handle_pointer_motion_delta(&mut self, delta: (f64, f64), time_msec: u32) {
        let (x, y) = self.input_router.pointer_position();
        let (output_w, output_h) = self.workspaces.output_dimensions();
        let next_x = (x + delta.0).clamp(0.0, output_w as f64);
        let next_y = (y + delta.1).clamp(0.0, output_h as f64);
        self.handle_pointer_motion_logical((next_x, next_y), time_msec);
    }

    /// Processes a pointer button press or release: hit-tests active-workspace
    /// surfaces (`Overlay`/`Top` layer surfaces first, then [`Space`]), updates
    /// window focus and z-order on click, starts/ends `Meta`-drag grabs for
    /// floating windows, and forwards [`ButtonEvent`] + `frame` through the seat
    /// pointer.
    pub fn handle_pointer_button(&mut self, button_code: u32, state: ButtonState, time_msec: u32) {
        let pressed = state == ButtonState::Pressed;
        self.input_router
            .handle_pointer_button(button_code, pressed);

        if pressed {
            let pos_tuple = self.input_router.pointer_position();
            let pos = Point::<f64, Logical>::from(pos_tuple);
            if self.layer_surface_under(pos).is_none() {
                let clicked_window = self
                    .space
                    .element_under(pos)
                    .map(|(window, _)| window.clone());
                if let Some(window) = clicked_window {
                    if let Some(tile_id) = window
                        .toplevel()
                        .and_then(|toplevel| self.tile_id_for_surface(toplevel))
                    {
                        let focus_changed = self.workspaces.focus_window(tile_id);
                        self.space.raise_element(&window, true);
                        if focus_changed {
                            self.refresh_keyboard_focus();
                            self.broadcast_focus_changed();
                            self.request_redraw();
                        }
                        if self.input_router.modifiers().logo {
                            if let Some(WindowMode::Floating(rect)) =
                                self.workspaces.window_mode(tile_id)
                            {
                                self.floating_drag = Some(FloatingDragState {
                                    tile_id,
                                    start_pointer: pos_tuple,
                                    start_rect: rect,
                                });
                            }
                        }
                    }
                }
            }
        } else if !self.input_router.is_pointer_dragging() {
            self.floating_drag = None;
        }

        if let Some(pointer) = self.seat.get_pointer() {
            let serial = SERIAL_COUNTER.next_serial();
            pointer.button(
                self,
                &ButtonEvent {
                    button: button_code,
                    state,
                    serial,
                    time: time_msec,
                },
            );
            pointer.frame(self);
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
        self.request_redraw();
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
        self.request_redraw();
        Ok(commits)
    }

    /// Broadcasts an [`IpcEvent`] to all subscribed IPC clients when IPC is active.
    pub fn broadcast_ipc_event(&mut self, event: &IpcEvent) {
        if let Some(ipc) = self.ipc_server.as_mut() {
            ipc.broadcast_event(event);
        }
    }

    pub(crate) fn broadcast_focus_changed(&mut self) {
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
    /// updates [`WorkspaceSet`] output dimensions, re-arranges layer-shell
    /// exclusive zones, and immediately re-commits usable-area geometry.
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

        let dim_commits = self.workspaces.set_output_dimensions(clamped_w, clamped_h);
        for (tile_id, _, rect) in dim_commits {
            self.apply_window_rect(tile_id, rect);
        }

        let output = self.output.clone();
        let _ = self.arrange_layers_and_resnap(&output);
        self.request_redraw();
        self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
    }

    /// Polls the optional [`IpcServer`] once, synchronizes any IPC-mutated
    /// window geometries into [`Space`] and `xdg_toplevel` configures, and stops
    /// the event loop if `ExitSession` was requested.
    pub fn poll_ipc(&mut self) {
        let Some(mut ipc) = self.ipc_server.take() else {
            return;
        };

        let prev_workspace = self.workspaces.active_workspace();
        let prev_focused = self.workspaces.focused_window();
        let before_windows: Vec<(TileId, Option<PixelRect>, Option<WindowMode>)> = self
            .tile_to_window
            .keys()
            .copied()
            .map(|id| {
                (
                    id,
                    self.workspaces.window_rect(id),
                    self.workspaces.window_mode(id),
                )
            })
            .collect();

        let _ = ipc.poll_once(&mut self.workspaces);
        if ipc.exit_requested() {
            self.running = false;
        }
        self.ipc_server = Some(ipc);

        let mut geometry_changed = false;
        for (tile_id, prev_rect, prev_mode) in before_windows {
            let current_rect = self.workspaces.window_rect(tile_id);
            let current_mode = self.workspaces.window_mode(tile_id);
            if current_rect != prev_rect || current_mode != prev_mode {
                if let Some(rect) = current_rect {
                    self.apply_window_rect(tile_id, rect);
                    geometry_changed = true;
                }
            }
        }

        let workspace_changed = self.workspaces.active_workspace() != prev_workspace;
        let focus_changed = self.workspaces.focused_window() != prev_focused;

        if workspace_changed || geometry_changed {
            self.sync_active_workspace_space();
        }
        if geometry_changed || workspace_changed || focus_changed {
            self.refresh_keyboard_focus();
            self.request_redraw();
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

    #[test]
    fn workspace_isolation_and_resize_output_sync() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use tycho_tiler::{Rect, StartupRule};
        use wayland_client::protocol::{wl_callback, wl_compositor, wl_registry, wl_surface};
        use wayland_client::{Connection, Dispatch, QueueHandle};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        use crate::ipc::{
            send_ipc_request, IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION,
        };

        #[derive(Default)]
        struct MinimalClient {
            compositor: Option<wl_compositor::WlCompositor>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for MinimalClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _data: &(),
                _conn: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_registry::Event::Global {
                    name,
                    interface,
                    version,
                } = event
                {
                    match interface.as_str() {
                        "wl_compositor" => {
                            state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        "xdg_wm_base" => {
                            state.wm_base = Some(registry.bind(name, version.min(2), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for MinimalClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_callback::WlCallback,
                event: wl_callback::Event,
                done: &Arc<AtomicBool>,
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if matches!(event, wl_callback::Event::Done { .. }) {
                    done.store(true, Ordering::Release);
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for MinimalClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_compositor::WlCompositor,
                _event: wl_compositor::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_surface::WlSurface, ()> for MinimalClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_surface::WlSurface,
                _event: wl_surface::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for MinimalClient {
            fn event(
                _state: &mut Self,
                wm_base: &xdg_wm_base::XdgWmBase,
                event: xdg_wm_base::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let xdg_wm_base::Event::Ping { serial } = event {
                    wm_base.pong(serial);
                }
            }
        }

        impl Dispatch<xdg_surface::XdgSurface, ()> for MinimalClient {
            fn event(
                _state: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    xdg_surface.ack_configure(serial);
                }
            }
        }

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for MinimalClient {
            fn event(
                _state: &mut Self,
                _proxy: &xdg_toplevel::XdgToplevel,
                _event: xdg_toplevel::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        fn roundtrip(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            event_queue: &mut wayland_client::EventQueue<MinimalClient>,
            client: &mut MinimalClient,
        ) {
            let qh = event_queue.handle();
            let done = Arc::new(AtomicBool::new(false));
            let _cb = conn.display().sync(&qh, Arc::clone(&done));
            for _ in 0..200 {
                conn.flush().expect("failed to flush client socket");
                display
                    .dispatch_clients(state)
                    .expect("failed to dispatch Wayland server");
                display
                    .flush_clients()
                    .expect("failed to flush Wayland server");
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                event_queue
                    .dispatch_pending(client)
                    .expect("failed to dispatch client events");
                if done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("Wayland roundtrip did not complete");
        }

        let dir = unique_temp_dir("workspace-isolation-resize");
        let ipc_path = dir.join("tycho-compositor.sock");

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let ipc_server = IpcServer::bind(&ipc_path).expect("failed to bind IPC server");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            Some(ipc_server),
        );
        state.workspaces = WorkspaceSet::new(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            OverflowPolicy::NextWorkspace,
            vec![StartupRule {
                app_id: "org.example.ws2".to_string(),
                title_substring: None,
                rect: Rect::new(0, 0, 4, 3).expect("valid ws2 startup rect"),
                workspace: 2,
                command: None,
            }],
        );

        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert Wayland client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<MinimalClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = MinimalClient::default();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let compositor = client
            .compositor
            .clone()
            .expect("wl_compositor must be bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base must be bound");

        // Map window 1 onto workspace 1 and window 2 onto workspace 2.
        let s1 = compositor.create_surface(&qh, ());
        let x1 = wm_base.get_xdg_surface(&s1, &qh, ());
        let t1 = x1.get_toplevel(&qh, ());
        t1.set_app_id("org.example.ws1".to_string());
        s1.commit();

        let s2 = compositor.create_surface(&qh, ());
        let x2 = wm_base.get_xdg_surface(&s2, &qh, ());
        let t2 = x2.get_toplevel(&qh, ());
        t2.set_app_id("org.example.ws2".to_string());
        s2.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let tile1 = TileId(1);
        let tile2 = TileId(2);
        let ws1_surface = state
            .tile_to_window
            .get(&tile1)
            .and_then(|w| w.toplevel())
            .map(|t| t.wl_surface().clone())
            .expect("tile 1 should have a mapped WlSurface");
        let ws2_surface = state
            .tile_to_window
            .get(&tile2)
            .and_then(|w| w.toplevel())
            .map(|t| t.wl_surface().clone())
            .expect("tile 2 should have a mapped WlSurface");

        assert_eq!(state.workspaces.active_workspace(), 1);
        assert_eq!(state.space.elements().count(), 1);
        assert_eq!(
            state
                .space
                .elements()
                .next()
                .and_then(|w| w.toplevel())
                .map(|t| t.wl_surface().clone()),
            Some(ws1_surface.clone())
        );
        assert_eq!(
            state
                .seat
                .get_keyboard()
                .and_then(|kbd| kbd.current_focus()),
            Some(ws1_surface)
        );

        let _ = state.take_needs_redraw();
        assert!(!state.needs_redraw());

        // Switch to workspace 2 over IPC and verify Space + keyboard focus update.
        let ipc_path_switch = ipc_path.clone();
        let switch_handle = thread::spawn(move || {
            send_ipc_request(
                &ipc_path_switch,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::SwitchWorkspace { index: 2 },
                },
            )
            .expect("IPC SwitchWorkspace failed")
        });

        for _ in 0..50 {
            state.poll_ipc();
            if switch_handle.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let switch_resp = switch_handle.join().expect("IPC switch thread panicked");
        assert!(matches!(switch_resp, IpcResponse::Ok { .. }));

        assert_eq!(state.workspaces.active_workspace(), 2);
        assert!(state.needs_redraw());
        assert_eq!(state.space.elements().count(), 1);
        assert_eq!(
            state
                .space
                .elements()
                .next()
                .and_then(|w| w.toplevel())
                .map(|t| t.wl_surface().clone()),
            Some(ws2_surface.clone())
        );
        assert_eq!(
            state
                .seat
                .get_keyboard()
                .and_then(|kbd| kbd.current_focus()),
            Some(ws2_surface)
        );

        // Fullscreen window 2 and resize the output to 2560x1080.
        let _ = state.apply_action(CompositorAction::ToggleFullscreen);
        assert_eq!(
            state.workspaces.window_rect(tile2),
            Some(PixelRect {
                x: 0,
                y: 0,
                width: DEFAULT_OUTPUT_WIDTH,
                height: DEFAULT_OUTPUT_HEIGHT,
            })
        );

        state.resize_output(2560, 1080, 1.0);
        assert_eq!(state.workspaces.output_dimensions(), (2560, 1080));
        assert_eq!(
            state.workspaces.window_rect(tile2),
            Some(PixelRect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1080,
            })
        );

        // Query GetState over IPC to verify output dimensions match 2560x1080.
        let ipc_path_state = ipc_path.clone();
        let state_handle = thread::spawn(move || {
            send_ipc_request(
                &ipc_path_state,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::GetState,
                },
            )
            .expect("IPC GetState failed")
        });

        for _ in 0..50 {
            state.poll_ipc();
            if state_handle.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let state_resp = state_handle.join().expect("IPC state thread panicked");
        match state_resp {
            IpcResponse::Ok {
                version,
                payload: IpcPayload::State(snapshot),
            } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(snapshot.active_workspace, 2);
                assert_eq!(snapshot.output_width, 2560);
                assert_eq!(snapshot.output_height, 1080);
            }
            other => panic!("unexpected GetState response after resize_output: {other:?}"),
        }

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn seat_keyboard_intercepts_meta_w_and_pointer_click_focuses_and_drags() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat,
            wl_shm, wl_shm_pool, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        use crate::ipc::{IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION};

        #[derive(Default)]
        struct InputTestClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            seat: Option<wl_seat::WlSeat>,
            keyboard: Option<wl_keyboard::WlKeyboard>,
            pointer: Option<wl_pointer::WlPointer>,
            received_keys: Vec<(u32, u32)>,
            received_buttons: Vec<(u32, u32)>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for InputTestClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _data: &(),
                _conn: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_registry::Event::Global {
                    name,
                    interface,
                    version,
                } = event
                {
                    match interface.as_str() {
                        "wl_compositor" => {
                            state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        "wl_shm" => {
                            state.shm = Some(registry.bind(name, version.min(1), qh, ()));
                        }
                        "xdg_wm_base" => {
                            state.wm_base = Some(registry.bind(name, version.min(2), qh, ()));
                        }
                        "wl_seat" => {
                            state.seat = Some(registry.bind(name, version.min(5), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for InputTestClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_callback::WlCallback,
                event: wl_callback::Event,
                done: &Arc<AtomicBool>,
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if matches!(event, wl_callback::Event::Done { .. }) {
                    done.store(true, Ordering::Release);
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for InputTestClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_compositor::WlCompositor,
                _event: wl_compositor::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm::WlShm, ()> for InputTestClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_shm::WlShm,
                _event: wl_shm::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for InputTestClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_shm_pool::WlShmPool,
                _event: wl_shm_pool::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_buffer::WlBuffer, ()> for InputTestClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_buffer::WlBuffer,
                _event: wl_buffer::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_surface::WlSurface, ()> for InputTestClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_surface::WlSurface,
                _event: wl_surface::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_seat::WlSeat, ()> for InputTestClient {
            fn event(
                state: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _data: &(),
                _conn: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: WEnum::Value(caps),
                } = event
                {
                    if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                        state.keyboard = Some(seat.get_keyboard(qh, ()));
                    }
                    if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                        state.pointer = Some(seat.get_pointer(qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_keyboard::WlKeyboard, ()> for InputTestClient {
            fn event(
                state: &mut Self,
                _proxy: &wl_keyboard::WlKeyboard,
                event: wl_keyboard::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let wl_keyboard::Event::Key {
                    key,
                    state: key_state,
                    ..
                } = event
                {
                    state.received_keys.push((key, u32::from(key_state)));
                }
            }
        }

        impl Dispatch<wl_pointer::WlPointer, ()> for InputTestClient {
            fn event(
                state: &mut Self,
                _proxy: &wl_pointer::WlPointer,
                event: wl_pointer::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let wl_pointer::Event::Button {
                    button,
                    state: btn_state,
                    ..
                } = event
                {
                    state.received_buttons.push((button, u32::from(btn_state)));
                }
            }
        }

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for InputTestClient {
            fn event(
                _state: &mut Self,
                wm_base: &xdg_wm_base::XdgWmBase,
                event: xdg_wm_base::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let xdg_wm_base::Event::Ping { serial } = event {
                    wm_base.pong(serial);
                }
            }
        }

        impl Dispatch<xdg_surface::XdgSurface, ()> for InputTestClient {
            fn event(
                _state: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    xdg_surface.ack_configure(serial);
                }
            }
        }

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for InputTestClient {
            fn event(
                _state: &mut Self,
                _proxy: &xdg_toplevel::XdgToplevel,
                _event: xdg_toplevel::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        fn roundtrip(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            event_queue: &mut wayland_client::EventQueue<InputTestClient>,
            client: &mut InputTestClient,
        ) {
            let qh = event_queue.handle();
            let done = Arc::new(AtomicBool::new(false));
            let _cb = conn.display().sync(&qh, Arc::clone(&done));
            for _ in 0..200 {
                conn.flush().expect("failed to flush client socket");
                display
                    .dispatch_clients(state)
                    .expect("failed to dispatch Wayland server");
                display
                    .flush_clients()
                    .expect("failed to flush Wayland server");
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                event_queue
                    .dispatch_pending(client)
                    .expect("failed to dispatch client events");
                if done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("Wayland roundtrip did not complete");
        }

        let dir = unique_temp_dir("seat-input-pointer");
        let ipc_path = dir.join("tycho-compositor.sock");

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let ipc_server = IpcServer::bind(&ipc_path).expect("failed to bind IPC server");
        let mut state = TychoCompositorState::new(display.handle(), 1200, 600, Some(ipc_server));

        // Subscribe an IPC client so we can assert FocusChanged broadcasts.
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
        let mut ack_line = String::new();
        sub_reader
            .read_line(&mut ack_line)
            .expect("failed to read SubscribeEvents ack");
        let ack: IpcResponse =
            serde_json::from_str(&ack_line).expect("failed to decode SubscribeEvents ack");
        assert_eq!(
            ack,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Subscribed,
            }
        );

        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert Wayland client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<InputTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = InputTestClient::default();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        // Second roundtrip ensures wl_seat capabilities -> wl_keyboard & wl_pointer are bound.
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(client.keyboard.is_some(), "wl_keyboard must be bound");
        assert!(client.pointer.is_some(), "wl_pointer must be bound");

        let compositor = client
            .compositor
            .clone()
            .expect("wl_compositor must be bound");
        let shm = client.shm.clone().expect("wl_shm must be bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base must be bound");

        // Create a shared 600x600 SHM buffer so both mapped windows have valid hit-test geometry.
        let buf_w = 600i32;
        let buf_h = 600i32;
        let stride = buf_w * 4;
        let buf_size = (stride * buf_h) as usize;
        let shm_path = dir.join("shm-buffer.bin");
        let shm_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&shm_path)
            .expect("failed to create shm backing file");
        shm_file
            .set_len(buf_size as u64)
            .expect("failed to size shm backing file");
        let pool = shm.create_pool(shm_file.as_fd(), buf_size as i32, &qh, ());
        let buf1 = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());
        let buf2 = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());

        // Map two windows onto workspace 1.
        let s1 = compositor.create_surface(&qh, ());
        let x1 = wm_base.get_xdg_surface(&s1, &qh, ());
        let t1 = x1.get_toplevel(&qh, ());
        t1.set_app_id("org.example.win1".to_string());
        s1.commit();

        let s2 = compositor.create_surface(&qh, ());
        let x2 = wm_base.get_xdg_surface(&s2, &qh, ());
        let t2 = x2.get_toplevel(&qh, ());
        t2.set_app_id("org.example.win2".to_string());
        s2.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        // Attach buffers and commit so Smithay Space::element_under has non-empty bounding boxes.
        s1.attach(Some(&buf1), 0, 0);
        s1.commit();
        s2.attach(Some(&buf2), 0, 0);
        s2.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        state.space.refresh();

        let tile1 = TileId(1);
        let tile2 = TileId(2);
        assert_eq!(state.workspaces.focused_window(), Some(tile2));

        // Drain the initial two FocusChanged events produced when mapping tile1 and tile2.
        for _ in 0..2 {
            let mut line = String::new();
            sub_reader
                .read_line(&mut line)
                .expect("failed to drain initial FocusChanged");
        }

        // Feed XKB keycodes (evdev + 8): Super_L (133), w (25), Up (111), w release, Super_L release.
        const XKB_SUPER_L: u32 = 125 + 8;
        const XKB_SHIFT_L: u32 = 42 + 8;
        const XKB_W: u32 = 17 + 8;
        const XKB_UP: u32 = 103 + 8;
        const XKB_A: u32 = 30 + 8;

        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Pressed, 1));
        assert!(state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Pressed, 2));
        assert!(state.process_seat_key_input(Keycode::new(XKB_UP), KeyState::Pressed, 3));
        assert!(state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Released, 4));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Released, 5));

        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert!(
            client
                .received_keys
                .iter()
                .all(|&(evdev_key, _)| evdev_key != 17 && evdev_key != 103),
            "Meta + W + Up chord keys must not leak to client; received: {:?}",
            client.received_keys
        );

        // Plain `a` press & release MUST be delivered to the focused client.
        assert!(!state.process_seat_key_input(Keycode::new(XKB_A), KeyState::Pressed, 6));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_A), KeyState::Released, 7));
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(
            client.received_keys.contains(&(30, 1)),
            "plain `a` press must be delivered to client; received: {:?}",
            client.received_keys
        );

        // Click on tile1's rectangle -> transfers focus from tile2 to tile1 and broadcasts FocusChanged.
        let rect1 = state
            .workspaces
            .window_rect(tile1)
            .expect("tile1 must have a committed rect");
        let click_x = f64::from(rect1.x) + 50.0;
        let click_y = f64::from(rect1.y) + 50.0;
        state.handle_pointer_motion_logical((click_x, click_y), 10);
        state.handle_pointer_button(0x110, ButtonState::Pressed, 11);
        state.handle_pointer_button(0x110, ButtonState::Released, 12);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(state.workspaces.focused_window(), Some(tile1));
        assert!(
            client.received_buttons.contains(&(0x110, 1)),
            "wl_pointer button press must be delivered to client"
        );

        let mut focus_event_line = String::new();
        sub_reader
            .read_line(&mut focus_event_line)
            .expect("failed to read FocusChanged event");
        let focus_event: IpcEvent =
            serde_json::from_str(&focus_event_line).expect("failed to decode FocusChanged event");
        assert_eq!(
            focus_event,
            IpcEvent::FocusChanged {
                window_id: Some(tile1.0),
                app_id: Some("org.example.win1".to_string()),
            }
        );

        // Toggle tile1 to floating, hold Meta + Shift (Sticky MagneticAll), and drag near left edge x = 0.
        let _ = state.apply_action(CompositorAction::ToggleFloating);
        let float_start = match state.workspaces.window_mode(tile1) {
            Some(WindowMode::Floating(rect)) => rect,
            other => panic!("expected tile1 to be Floating, got {other:?}"),
        };
        state.space.refresh();

        let _ = state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Pressed, 20);
        let _ = state.process_seat_key_input(Keycode::new(XKB_SHIFT_L), KeyState::Pressed, 21);

        let grab_x = f64::from(float_start.x) + 20.0;
        let grab_y = f64::from(float_start.y) + 20.0;
        state.handle_pointer_motion_logical((grab_x, grab_y), 22);
        state.handle_pointer_button(0x110, ButtonState::Pressed, 23);

        // Drag so proposed x = 8 (within 16px magnetic threshold of left output edge x = 0).
        let target_dx = 8 - float_start.x;
        state.handle_pointer_motion_delta((f64::from(target_dx), 0.0), 24);
        let snapped_rect = state
            .workspaces
            .window_rect(tile1)
            .expect("floating tile1 must have a rect after drag");
        assert_eq!(
            snapped_rect.x, 0,
            "Meta + Shift pointer drag within 16px of left edge must magnetically snap x to 0; got {snapped_rect:?}"
        );

        // Release pointer button -> ends floating drag grab; subsequent motion must not move tile1.
        state.handle_pointer_button(0x110, ButtonState::Released, 25);
        state.handle_pointer_motion_delta((100.0, 50.0), 26);
        assert_eq!(
            state.workspaces.window_rect(tile1),
            Some(snapped_rect),
            "floating window must stay stationary after pointer button release"
        );

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }
}
