use std::collections::{HashMap, HashSet};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::{
    EventLoop, Interest, LoopHandle, Mode as CalloopMode, PostAction, RegistrationToken,
};
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::{Format as DrmFormat, Fourcc};
use smithay::backend::input::{
    Axis, AxisSource, ButtonState, Event as InputEventTrait, InputBackend, KeyState,
    PointerAxisEvent, TouchSlot,
};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use smithay::desktop::utils::under_from_surface_tree;
use smithay::desktop::{layer_map_for_output, PopupManager, Space, Window, WindowSurfaceType};
use smithay::input::keyboard::{
    xkb, FilterResult, KeyboardTarget, Keycode, Keysym, ModifiersState, XkbConfig,
};
use smithay::input::pointer::{AxisFrame, ButtonEvent, CursorImageStatus, MotionEvent};
use smithay::input::touch::{
    DownEvent, GrabStartData as TouchGrabStartData, MotionEvent as TouchMotionEvent,
    OrientationEvent as TouchOrientationEvent, ShapeEvent as TouchShapeEvent, TouchGrab,
    TouchInnerHandle, TouchTarget, UpEvent,
};
use smithay::input::{Seat, SeatState};
use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{
    ClientData, ClientId, DisconnectReason, GlobalId, InitError, ObjectId,
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{BindError, Display, DisplayHandle, Resource, Weak};
use smithay::utils::{Logical, Point, Serial, Size, Transform, SERIAL_COUNTER};
use smithay::wayland::compositor::{
    with_states, with_surface_tree_downward, CompositorClientState, CompositorState,
    TraversalAction,
};
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufState};
use smithay::wayland::fractional_scale::{with_fractional_scale, FractionalScaleManagerState};
use smithay::wayland::idle_notify::IdleNotifierState;
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::selection::data_device::{set_data_device_focus, DataDeviceState};
use smithay::wayland::selection::ext_data_control;
use smithay::wayland::selection::primary_selection::{set_primary_focus, PrimarySelectionState};
use smithay::wayland::selection::wlr_data_control;
use smithay::wayland::session_lock::{LockSurface, SessionLockManagerState};
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer, WlrLayerShellState};
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgShellState, XdgToplevelSurfaceData};
use smithay::wayland::shm::ShmState;
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::text_input::TextInputSeat;
use smithay::wayland::viewporter::ViewporterState;
#[cfg(feature = "xwayland")]
use smithay::wayland::xwayland_shell::XWaylandShellState;
use thiserror::Error;
use tycho_tiler::{Edge, PixelRect, SnapMode, TileId};

use crate::capture::ScreencopyManagerState;
use crate::ime::TychoImeState;
use crate::input::{CompositorAction, CompositorInputConfig, InputRouter, ModifierState, BTN_LEFT};
use crate::ipc::{
    IpcError, IpcEvent, IpcPayload, IpcResponse, IpcServer, OutputDisplayState, OutputInfo,
    TouchAction, IPC_PROTOCOL_VERSION,
};
use crate::layout_bridge::{BridgeError, OverflowPolicy, WindowMode, WorkspaceSet};
use crate::output_config::{ResolvedOutput, VrrMode, VrrSupportState};
use crate::output_power::{OutputPowerManagerState, OutputPowerMode};
use crate::session::SessionLockStatus;
use crate::tearing::{TearingControlManagerState, TearingHint};
use crate::virtual_input::VirtualInputState;
use crate::wlr_output_management::{
    WlrOutputHeadDescriptor, WlrOutputManagerState, WlrOutputReconfigure,
};
#[cfg(feature = "xwayland")]
use crate::xwayland_bridge::XWaylandRuntime;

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
pub(crate) struct FloatingDragState {
    pub(crate) tile_id: TileId,
    start_pointer: (f64, f64),
    start_rect: PixelRect,
}

struct PendingToplevel {
    surface: ToplevelSurface,
    requested_fullscreen: Option<bool>,
}

struct ManagedOutput {
    name: String,
    output: Output,
    global: GlobalId,
    damage_tracker: OutputDamageTracker,
    logical_rect: PixelRect,
    usable_area: PixelRect,
    display: OutputDisplayState,
    power_mode: OutputPowerMode,
}

struct ActiveTouchCancelGrab {
    start_data: TouchGrabStartData<TychoCompositorState>,
    slots: Vec<(TouchSlot, WlSurface)>,
}

impl TouchGrab<TychoCompositorState> for ActiveTouchCancelGrab {
    fn down(
        &mut self,
        data: &mut TychoCompositorState,
        handle: &mut TouchInnerHandle<'_, TychoCompositorState>,
        focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &DownEvent,
        seq: Serial,
    ) {
        handle.down(data, focus, event, seq);
    }

    fn up(
        &mut self,
        data: &mut TychoCompositorState,
        handle: &mut TouchInnerHandle<'_, TychoCompositorState>,
        event: &UpEvent,
        seq: Serial,
    ) {
        handle.up(data, event, seq);
    }

    fn motion(
        &mut self,
        data: &mut TychoCompositorState,
        handle: &mut TouchInnerHandle<'_, TychoCompositorState>,
        focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &TouchMotionEvent,
        seq: Serial,
    ) {
        handle.motion(data, focus, event, seq);
    }

    fn frame(
        &mut self,
        data: &mut TychoCompositorState,
        handle: &mut TouchInnerHandle<'_, TychoCompositorState>,
        seq: Serial,
    ) {
        handle.frame(data, seq);
    }

    fn cancel(
        &mut self,
        data: &mut TychoCompositorState,
        handle: &mut TouchInnerHandle<'_, TychoCompositorState>,
        seq: Serial,
    ) {
        handle.cancel(data, seq);
        let seat = data.seat.clone();
        for (slot, surface) in self.slots.drain(..) {
            handle.down(
                data,
                None,
                &DownEvent {
                    slot,
                    location: Point::from((0.0, 0.0)),
                    serial: SERIAL_COUNTER.next_serial(),
                    time: 0,
                },
                seq,
            );
            <WlSurface as TouchTarget<TychoCompositorState>>::cancel(&surface, &seat, data, seq);
        }
    }

    fn shape(
        &mut self,
        data: &mut TychoCompositorState,
        handle: &mut TouchInnerHandle<'_, TychoCompositorState>,
        event: &TouchShapeEvent,
        seq: Serial,
    ) {
        handle.shape(data, event, seq);
    }

    fn orientation(
        &mut self,
        data: &mut TychoCompositorState,
        handle: &mut TouchInnerHandle<'_, TychoCompositorState>,
        event: &TouchOrientationEvent,
        seq: Serial,
    ) {
        handle.orientation(data, event, seq);
    }

    fn start_data(&self) -> &TouchGrabStartData<TychoCompositorState> {
        &self.start_data
    }

    fn unset(&mut self, _data: &mut TychoCompositorState) {}
}

const DEFAULT_CURSOR_SIZE: usize = 24;

#[rustfmt::skip]
const DEFAULT_CURSOR_BITMAP: [&str; DEFAULT_CURSOR_SIZE] = [
    "#.......................",
    "##......................",
    "#@#.....................",
    "#@@#....................",
    "#@@@#...................",
    "#@@@@#..................",
    "#@@@@@#.................",
    "#@@@@@@#................",
    "#@@@@@@@#...............",
    "#@@@@@@@@#..............",
    "#@@@@@@@@@#.............",
    "#@@@@@@@@@@#............",
    "#@@@@@@@@@@@#...........",
    "#@@@@@@@#####...........",
    "#@@@@@@#................",
    "#@@@#@@#................",
    "#@@##@@@#...............",
    "#@#..#@@#...............",
    "##...#@@@#..............",
    "#.....#@@#..............",
    "......#@@@#.............",
    ".......#@@#.............",
    "........##..............",
    "........................",
];

fn build_default_cursor_buffer() -> MemoryRenderBuffer {
    let mut pixels = Vec::with_capacity(DEFAULT_CURSOR_SIZE * DEFAULT_CURSOR_SIZE * 4);
    for row in DEFAULT_CURSOR_BITMAP {
        for ch in row.bytes().take(DEFAULT_CURSOR_SIZE) {
            let rgba = match ch {
                b'#' => [0u8, 0, 0, 255],
                b'@' => [255u8, 255, 255, 255],
                _ => [0u8, 0, 0, 0],
            };
            pixels.extend_from_slice(&rgba);
        }
    }
    MemoryRenderBuffer::from_slice(
        &pixels,
        Fourcc::Argb8888,
        (DEFAULT_CURSOR_SIZE as i32, DEFAULT_CURSOR_SIZE as i32),
        1,
        Transform::Normal,
        None,
    )
}

pub(crate) fn deduplicate_commits(
    commits: impl IntoIterator<Item = (TileId, u32, PixelRect)>,
) -> Vec<(TileId, PixelRect)> {
    let mut order: Vec<TileId> = Vec::new();
    let mut latest: HashMap<TileId, PixelRect> = HashMap::new();
    for (tile_id, _, rect) in commits {
        if let Some(existing) = latest.get_mut(&tile_id) {
            *existing = rect;
        } else {
            order.push(tile_id);
            latest.insert(tile_id, rect);
        }
    }
    order
        .into_iter()
        .filter_map(|tile_id| latest.remove(&tile_id).map(|rect| (tile_id, rect)))
        .collect()
}

type DmabufValidator = Box<dyn FnMut(&Dmabuf) -> bool>;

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
    pub primary_selection_state: PrimarySelectionState,
    pub wlr_data_control_state: wlr_data_control::DataControlState,
    pub ext_data_control_state: ext_data_control::DataControlState,
    pub session_lock_manager_state: SessionLockManagerState,
    pub idle_notifier_state: Option<IdleNotifierState<Self>>,
    pub xdg_shell_state: XdgShellState,
    pub xdg_decoration_state: XdgDecorationState,
    pub layer_shell_state: WlrLayerShellState,
    #[cfg(feature = "xwayland")]
    pub xwayland_shell_state: XWaylandShellState,
    #[cfg(feature = "xwayland")]
    pub(crate) xwayland_runtime: XWaylandRuntime,
    #[cfg(feature = "xwayland")]
    pub(crate) x11_window_to_tile: HashMap<u32, TileId>,
    pub virtual_input_state: VirtualInputState,
    pub ime_state: TychoImeState,
    pub viewporter_state: ViewporterState,
    pub fractional_scale_manager_state: FractionalScaleManagerState,
    pub dmabuf_state: DmabufState,
    pub dmabuf_global: Option<DmabufGlobal>,
    dmabuf_formats: HashSet<DrmFormat>,
    dmabuf_validator: Option<DmabufValidator>,
    pub screencopy_state: ScreencopyManagerState,
    pub tearing_control_state: TearingControlManagerState,
    pub output_power_state: OutputPowerManagerState,
    pub wlr_output_manager_state: WlrOutputManagerState,
    pending_wlr_output_reconfigure: Option<WlrOutputReconfigure>,
    pub damage_tracker: OutputDamageTracker,
    pub output: Output,
    managed_outputs: Vec<ManagedOutput>,
    pub workspaces: WorkspaceSet,
    pub input_router: InputRouter,
    input_config: CompositorInputConfig,
    pending_libinput_reapply: bool,
    pub ipc_server: Option<IpcServer>,
    ipc_loop_handle: Option<LoopHandle<'static, Self>>,
    ipc_client_tokens: HashMap<u64, RegistrationToken>,
    output_display: OutputDisplayState,
    wayland_display: Option<String>,
    pub running: bool,
    pub start_time: Instant,
    needs_redraw: bool,
    next_tile_id: u64,
    pending_toplevels: HashMap<ObjectId, PendingToplevel>,
    pub(crate) surface_to_tile: HashMap<ObjectId, TileId>,
    pub(crate) tile_to_window: HashMap<TileId, Window>,
    pub(crate) floating_drag: Option<FloatingDragState>,
    suppressed_pointer_buttons: HashSet<u32>,
    intercepted_keycodes: HashSet<Keycode>,
    active_touch_slots: HashMap<TouchSlot, WlSurface>,
    pub(crate) floating_z_order: Vec<TileId>,
    pub(crate) on_demand_layer_focus: Option<WlSurface>,
    fractional_scale_surfaces: HashMap<ObjectId, Weak<WlSurface>>,
    pub(crate) session_lock_status: SessionLockStatus,
    pub(crate) lock_surfaces: HashMap<String, LockSurface>,
    cursor_status: CursorImageStatus,
    pub(crate) default_cursor_buffer: MemoryRenderBuffer,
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

        let input_config = match crate::input::resolve_effective_input_config(None) {
            Ok(config) => config,
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    "failed to resolve input.conf / TYCHO_* input settings; falling back to built-in defaults"
                );
                CompositorInputConfig::default()
            }
        };

        let mut seat_state = SeatState::<Self>::new();
        let mut seat = seat_state.new_wl_seat(&display_handle, "tycho-seat-0");
        let xkb_cfg = XkbConfig {
            rules: &input_config.xkb_rules,
            model: &input_config.xkb_model,
            layout: &input_config.xkb_layout,
            variant: &input_config.xkb_variant,
            options: input_config.xkb_options.clone(),
        };
        if let Err(err) = seat.add_keyboard(
            xkb_cfg,
            input_config.kb_repeat_delay_ms,
            input_config.kb_repeat_rate,
        ) {
            tracing::warn!(
                error = ?err,
                layout = %input_config.xkb_layout,
                "failed to compile configured XKB keymap at startup; falling back to default XKB keymap"
            );
            let _ = seat.add_keyboard(
                XkbConfig::default(),
                input_config.kb_repeat_delay_ms,
                input_config.kb_repeat_rate,
            );
        }
        seat.add_pointer();
        seat.add_touch();

        let data_device_state = DataDeviceState::new::<Self>(&display_handle);
        let primary_selection_state = PrimarySelectionState::new::<Self>(&display_handle);
        let wlr_data_control_state = wlr_data_control::DataControlState::new::<Self, _>(
            &display_handle,
            Some(&primary_selection_state),
            |_| true,
        );
        let ext_data_control_state = ext_data_control::DataControlState::new::<Self, _>(
            &display_handle,
            Some(&primary_selection_state),
            |_| true,
        );
        let session_lock_manager_state =
            SessionLockManagerState::new::<Self, _>(&display_handle, |_| true);
        let xdg_shell_state = XdgShellState::new::<Self>(&display_handle);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&display_handle);
        let layer_shell_state = WlrLayerShellState::new::<Self>(&display_handle);
        #[cfg(feature = "xwayland")]
        let xwayland_shell_state = XWaylandShellState::new::<Self>(&display_handle);
        let virtual_input_state = VirtualInputState::new(&display_handle);
        let ime_state = TychoImeState::new(&display_handle);
        let viewporter_state = ViewporterState::new::<Self>(&display_handle);
        let fractional_scale_manager_state =
            FractionalScaleManagerState::new::<Self>(&display_handle);
        let dmabuf_state = DmabufState::new();
        let screencopy_state = ScreencopyManagerState::new(&display_handle);
        let tearing_control_state = TearingControlManagerState::new(&display_handle);
        let output_power_state = OutputPowerManagerState::new(&display_handle);
        let mut wlr_output_manager_state = WlrOutputManagerState::new(&display_handle);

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
        let global = output.create_global::<Self>(&display_handle);

        let mut space = Space::default();
        space.map_output(&output, (0, 0));

        let damage_tracker = OutputDamageTracker::from_output(&output);
        let managed_damage_tracker = OutputDamageTracker::from_output(&output);
        let workspaces =
            WorkspaceSet::new(width, height, OverflowPolicy::NextWorkspace, Vec::new());
        let initial_logical_rect = PixelRect {
            x: 0,
            y: 0,
            width: width.max(1),
            height: height.max(1),
        };
        let initial_display = OutputDisplayState::default();
        let initial_head = WlrOutputHeadDescriptor {
            name: output.name(),
            description: format!("Project-Tycho {}", output.name()),
            make: "Project-Tycho".to_string(),
            model: "Virtual Output".to_string(),
            serial_number: String::new(),
            physical_size_mm: (0, 0),
            modes: vec![(
                (width.max(1), height.max(1)),
                DEFAULT_REFRESH_MHZ as u32,
                true,
            )],
            enabled: true,
            current_mode: ((width.max(1), height.max(1)), DEFAULT_REFRESH_MHZ as u32),
            position: (0, 0),
            transform: smithay::reexports::wayland_server::protocol::wl_output::Transform::Normal,
            scale: 1.0,
            adaptive_sync_enabled: false,
            vrr_supported: false,
        };
        wlr_output_manager_state.set_heads(&display_handle, vec![initial_head]);
        let managed_outputs = vec![ManagedOutput {
            name: output.name(),
            output: output.clone(),
            global,
            damage_tracker: managed_damage_tracker,
            logical_rect: initial_logical_rect,
            usable_area: workspaces.usable_area(),
            display: initial_display.clone(),
            power_mode: OutputPowerMode::On,
        }];
        let keybinds = match crate::input::load_effective_keybinds() {
            Ok(config) => config,
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    "failed to load keybinds.toml; falling back to built-in defaults"
                );
                crate::input::KeybindConfig::default()
            }
        };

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
            primary_selection_state,
            wlr_data_control_state,
            ext_data_control_state,
            session_lock_manager_state,
            idle_notifier_state: None,
            xdg_shell_state,
            xdg_decoration_state,
            layer_shell_state,
            #[cfg(feature = "xwayland")]
            xwayland_shell_state,
            #[cfg(feature = "xwayland")]
            xwayland_runtime: XWaylandRuntime::default(),
            #[cfg(feature = "xwayland")]
            x11_window_to_tile: HashMap::new(),
            virtual_input_state,
            ime_state,
            viewporter_state,
            fractional_scale_manager_state,
            dmabuf_state,
            dmabuf_global: None,
            dmabuf_formats: HashSet::new(),
            dmabuf_validator: None,
            screencopy_state,
            tearing_control_state,
            output_power_state,
            wlr_output_manager_state,
            pending_wlr_output_reconfigure: None,
            damage_tracker,
            output,
            managed_outputs,
            workspaces,
            input_router: InputRouter::with_keybinds(keybinds),
            input_config,
            pending_libinput_reapply: true,
            ipc_server,
            ipc_loop_handle: None,
            ipc_client_tokens: HashMap::new(),
            output_display: initial_display,
            wayland_display: None,
            running: true,
            start_time: Instant::now(),
            needs_redraw: true,
            next_tile_id: 1,
            pending_toplevels: HashMap::new(),
            surface_to_tile: HashMap::new(),
            tile_to_window: HashMap::new(),
            floating_drag: None,
            suppressed_pointer_buttons: HashSet::new(),
            intercepted_keycodes: HashSet::new(),
            active_touch_slots: HashMap::new(),
            floating_z_order: Vec::new(),
            on_demand_layer_focus: None,
            fractional_scale_surfaces: HashMap::new(),
            session_lock_status: SessionLockStatus::Unlocked,
            lock_surfaces: HashMap::new(),
            cursor_status: CursorImageStatus::default_named(),
            default_cursor_buffer: build_default_cursor_buffer(),
        }
    }

    /// Records the bound `WAYLAND_DISPLAY` socket name on compositor state and
    /// forwards it to the active [`IpcServer`] when present.
    pub fn set_wayland_display(&mut self, display: impl Into<String>) {
        let display = display.into();
        if let Some(ipc_server) = self.ipc_server.as_mut() {
            ipc_server.set_wayland_display(display.clone());
        }
        self.wayland_display = Some(display);
    }

    /// Returns the active [`CompositorInputConfig`] applied to the seat keyboard and `libinput`.
    pub fn input_config(&self) -> &CompositorInputConfig {
        &self.input_config
    }

    /// Consumes and clears the flag indicating `libinput` devices need configuration re-applied.
    pub fn take_pending_libinput_reapply(&mut self) -> bool {
        std::mem::replace(&mut self.pending_libinput_reapply, false)
    }

    /// Applies a validated [`CompositorInputConfig`] to the Smithay seat keyboard (XKB layout +
    /// repeat info) and marks `libinput` devices for re-application on the next DRM dispatch pass.
    ///
    /// If XKB keymap compilation fails, `self.input_config` and the active repeat timing are left
    /// unmodified.
    pub fn apply_input_config(&mut self, cfg: CompositorInputConfig) -> Result<(), String> {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return Err("seat has no keyboard".to_string());
        };
        let xkb_cfg = XkbConfig {
            rules: &cfg.xkb_rules,
            model: &cfg.xkb_model,
            layout: &cfg.xkb_layout,
            variant: &cfg.xkb_variant,
            options: cfg.xkb_options.clone(),
        };
        keyboard
            .set_xkb_config(self, xkb_cfg)
            .map_err(|err| format!("failed to apply XKB configuration: {err:?}"))?;
        keyboard.change_repeat_info(cfg.kb_repeat_rate, cfg.kb_repeat_delay_ms);
        self.input_config = cfg;
        self.pending_libinput_reapply = true;
        Ok(())
    }

    /// Returns the bound `WAYLAND_DISPLAY` socket name, if set.
    pub fn wayland_display(&self) -> Option<&str> {
        self.wayland_display.as_deref()
    }

    /// Returns the active XWayland `DISPLAY` number when the `xwayland` feature
    /// is enabled and the XWayland server is ready; otherwise `None`.
    pub fn xwayland_display(&self) -> Option<u32> {
        #[cfg(feature = "xwayland")]
        {
            self.xwayland_runtime.display_number
        }
        #[cfg(not(feature = "xwayland"))]
        {
            None
        }
    }

    fn wl_surface_for_window(&self, window: &Window) -> Option<WlSurface> {
        let surface = window.toplevel().map(|t| t.wl_surface().clone());
        #[cfg(feature = "xwayland")]
        let surface = surface.or_else(|| window.x11_surface().and_then(|x11| x11.wl_surface()));
        surface
    }

    fn tile_id_for_window(&self, window: &Window) -> Option<TileId> {
        let tile_id = window
            .toplevel()
            .and_then(|toplevel| self.tile_id_for_surface(toplevel));
        #[cfg(feature = "xwayland")]
        let tile_id = tile_id.or_else(|| {
            window
                .x11_surface()
                .and_then(|x11| self.x11_window_to_tile.get(&x11.window_id()).copied())
        });
        tile_id
    }

    /// Returns `true` while the session is locking or locked via `ext-session-lock-v1`.
    pub fn is_session_locked(&self) -> bool {
        self.session_lock_status.is_locked()
    }

    /// Returns the `ClientId` of the active `zwp_input_method_v2` IME client, if any.
    pub fn active_ime_client_id(&self) -> Option<ClientId> {
        self.ime_state.active_ime_client_id()
    }

    /// Returns the committed [`TearingHint`] of the active workspace's focused
    /// fullscreen window along with whether a live fullscreen surface is active.
    ///
    /// Always returns `(TearingHint::Vsync, false)` while the session is locked
    /// via `ext-session-lock-v1`.
    pub fn active_tearing_surface_hint(&self) -> (TearingHint, bool) {
        if self.is_session_locked() {
            return (TearingHint::Vsync, false);
        }
        let Some(tile_id) = self.workspaces.focused_window() else {
            return (TearingHint::Vsync, false);
        };
        if !matches!(
            self.workspaces.window_mode(tile_id),
            Some(WindowMode::Fullscreen { .. })
        ) {
            return (TearingHint::Vsync, false);
        }
        let Some(window) = self.tile_to_window.get(&tile_id) else {
            return (TearingHint::Vsync, false);
        };
        let Some(wl_surface) = self.wl_surface_for_window(window) else {
            return (TearingHint::Vsync, false);
        };
        if !wl_surface.is_alive() {
            return (TearingHint::Vsync, false);
        }
        (crate::tearing::surface_tearing_hint(&wl_surface), true)
    }

    /// Evaluates whether the next compositor frame is eligible to tear based on
    /// output policy, session lock state, driver async-flip capability, and the
    /// active focused fullscreen surface's committed presentation hint.
    pub fn should_tear_next_frame(
        &self,
        output_allow_tearing: bool,
        async_flip_supported: bool,
    ) -> bool {
        let (active_surface_hint, surface_fullscreen) = self.active_tearing_surface_hint();
        crate::tearing::evaluate_tearing_active(
            output_allow_tearing,
            self.is_session_locked(),
            async_flip_supported,
            active_surface_hint,
            surface_fullscreen,
        )
    }

    /// Returns `true` iff the session is unlocked and the active workspace's focused
    /// window is mapped in [`WindowMode::Fullscreen`].
    pub fn has_fullscreen_window(&self) -> bool {
        if self.is_session_locked() {
            return false;
        }
        let Some(tile_id) = self.workspaces.focused_window() else {
            return false;
        };
        matches!(
            self.workspaces.window_mode(tile_id),
            Some(WindowMode::Fullscreen { .. })
        ) && self.tile_to_window.contains_key(&tile_id)
    }

    fn build_output_infos(&self) -> Vec<OutputInfo> {
        self.managed_outputs
            .iter()
            .map(|managed| OutputInfo {
                name: managed.display.name.clone(),
                width: managed.logical_rect.width,
                height: managed.logical_rect.height,
                usable_area: managed.usable_area,
                vrr_mode: managed.display.vrr_mode,
                vrr_support: managed.display.vrr_support,
                vrr_enabled: managed.display.vrr_enabled,
                allow_tearing: managed.display.allow_tearing,
                tearing_supported: managed.display.tearing_supported,
                tearing_active: managed.display.tearing_active,
            })
            .collect()
    }

    fn sync_ipc_outputs_snapshot(&mut self) {
        let infos = self.build_output_infos();
        if let Some(ipc) = self.ipc_server.as_mut() {
            ipc.sync_outputs_snapshot(infos);
        }
    }

    /// Returns all currently active managed [`Output`] handles in logical arrangement order.
    pub fn active_outputs(&self) -> Vec<Output> {
        self.managed_outputs
            .iter()
            .map(|managed| managed.output.clone())
            .collect()
    }

    /// Returns the logical [`PixelRect`] of the active output named `name`, if present.
    pub fn output_logical_rect(&self, name: &str) -> Option<PixelRect> {
        self.managed_outputs
            .iter()
            .find(|managed| managed.name == name || managed.display.name == name)
            .map(|managed| managed.logical_rect)
    }

    /// Returns the live VRR/tearing [`OutputDisplayState`] for the named output, if active.
    pub fn output_display_state_for(&self, name: &str) -> Option<&OutputDisplayState> {
        self.managed_outputs
            .iter()
            .find(|managed| managed.name == name || managed.display.name == name)
            .map(|managed| &managed.display)
    }

    /// Returns the current [`OutputPowerMode`] for the named active output, if present.
    pub fn output_power_mode(&self, name: &str) -> Option<OutputPowerMode> {
        self.managed_outputs
            .iter()
            .find(|managed| managed.name == name || managed.display.name == name)
            .map(|managed| managed.power_mode)
    }

    /// Updates the [`OutputPowerMode`] for the named active output, returning `true` if
    /// the output exists and `false` otherwise.
    pub fn set_output_power_mode(&mut self, name: &str, mode: OutputPowerMode) -> bool {
        let Some(managed) = self
            .managed_outputs
            .iter_mut()
            .find(|managed| managed.name == name || managed.display.name == name)
        else {
            return false;
        };
        let prev = managed.power_mode;
        managed.power_mode = mode;
        if prev != mode && mode == OutputPowerMode::On {
            self.request_redraw();
        }
        true
    }

    /// Updates VRR/tearing policy for a specific active output by connector/output name,
    /// recalculating `tearing_active`, syncing [`IpcServer`], and broadcasting
    /// [`IpcEvent::OutputsChanged`] when the observable state changes.
    pub fn set_named_output_display_policy(
        &mut self,
        name: &str,
        vrr_mode: VrrMode,
        allow_tearing: bool,
    ) -> bool {
        let Some(idx) = self
            .managed_outputs
            .iter()
            .position(|managed| managed.name == name || managed.display.name == name)
        else {
            return false;
        };
        let tearing_supported = self.managed_outputs[idx].display.tearing_supported;
        let tearing_active = self.should_tear_next_frame(allow_tearing, tearing_supported);
        let prev = self.managed_outputs[idx].display.clone();
        let head_name = self.managed_outputs[idx].name.clone();
        let display = &mut self.managed_outputs[idx].display;
        display.vrr_mode = vrr_mode;
        display.allow_tearing = allow_tearing;
        display.tearing_active = tearing_active;
        let vrr_supported = display.vrr_support != VrrSupportState::NotSupported;
        let adaptive_sync_enabled =
            vrr_supported && (display.vrr_enabled || vrr_mode != VrrMode::Off);
        let changed = *display != prev;
        if idx == 0 {
            self.output_display = self.managed_outputs[0].display.clone();
        }
        let dhandle = self.display_handle.clone();
        self.wlr_output_manager_state.update_head_vrr(
            &dhandle,
            &head_name,
            adaptive_sync_enabled,
            vrr_supported,
        );
        self.sync_ipc_outputs_snapshot();
        if changed {
            self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
        }
        true
    }

    /// Updates hardware VRR/tearing capabilities for a specific active output by name,
    /// recalculating `tearing_active`, syncing [`IpcServer`], and broadcasting
    /// [`IpcEvent::OutputsChanged`] when the observable state changes.
    pub fn update_named_output_hardware_caps(
        &mut self,
        name: &str,
        vrr_support: VrrSupportState,
        vrr_enabled: bool,
        tearing_supported: bool,
    ) {
        let Some(idx) = self
            .managed_outputs
            .iter()
            .position(|managed| managed.name == name || managed.display.name == name)
        else {
            return;
        };
        let allow_tearing = self.managed_outputs[idx].display.allow_tearing;
        let tearing_active = self.should_tear_next_frame(allow_tearing, tearing_supported);
        let prev = self.managed_outputs[idx].display.clone();
        let head_name = self.managed_outputs[idx].name.clone();
        let display = &mut self.managed_outputs[idx].display;
        display.vrr_support = vrr_support;
        display.vrr_enabled = vrr_enabled;
        display.tearing_supported = tearing_supported;
        display.tearing_active = tearing_active;
        let vrr_supported = vrr_support != VrrSupportState::NotSupported;
        let adaptive_sync_enabled =
            vrr_supported && (vrr_enabled || display.vrr_mode != VrrMode::Off);
        let changed = *display != prev;
        if idx == 0 {
            self.output_display = self.managed_outputs[0].display.clone();
        }
        let dhandle = self.display_handle.clone();
        self.wlr_output_manager_state.update_head_vrr(
            &dhandle,
            &head_name,
            adaptive_sync_enabled,
            vrr_supported,
        );
        self.sync_ipc_outputs_snapshot();
        if changed {
            self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
        }
    }

    /// Returns a mutable reference to the [`OutputDamageTracker`] for the named output.
    pub fn damage_tracker_for_output_mut(
        &mut self,
        name: &str,
    ) -> Option<&mut OutputDamageTracker> {
        let idx = self
            .managed_outputs
            .iter()
            .position(|managed| managed.name == name || managed.display.name == name)?;
        if idx == 0 {
            Some(&mut self.damage_tracker)
        } else {
            Some(&mut self.managed_outputs[idx].damage_tracker)
        }
    }

    #[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
    pub(crate) fn space_and_damage_tracker_mut(
        &mut self,
        name: &str,
    ) -> (&Space<Window>, &mut OutputDamageTracker) {
        let idx = self
            .managed_outputs
            .iter()
            .position(|managed| managed.name == name || managed.display.name == name);
        match idx {
            Some(i) if i > 0 => (&self.space, &mut self.managed_outputs[i].damage_tracker),
            _ => (&self.space, &mut self.damage_tracker),
        }
    }

    /// Returns and clears any pending DRM reconfiguration queued by
    /// `zwlr_output_configuration_v1.apply`.
    pub fn take_pending_wlr_output_reconfigure(&mut self) -> Option<WlrOutputReconfigure> {
        self.pending_wlr_output_reconfigure.take()
    }

    pub(crate) fn queue_wlr_output_reconfigure(&mut self, reconfig: WlrOutputReconfigure) {
        self.pending_wlr_output_reconfigure = Some(reconfig);
    }

    /// Replaces the full `zwlr_output_manager_v1` connected head list (including
    /// hardware mode lists and client-disabled connectors).
    pub fn sync_wlr_output_heads(&mut self, heads: Vec<WlrOutputHeadDescriptor>) {
        let dhandle = self.display_handle.clone();
        self.wlr_output_manager_state.set_heads(&dhandle, heads);
    }

    /// Reconciles the compositor's active multi-output registry against `resolved`,
    /// reusing existing `Output` + `wl_output` globals for still-connected connectors,
    /// creating globals for newly connected outputs, and unmapping/removing globals for
    /// disconnected outputs.
    pub fn apply_resolved_outputs(&mut self, resolved: &[ResolvedOutput]) {
        let items: Vec<(ResolvedOutput, Transform)> = resolved
            .iter()
            .cloned()
            .map(|item| {
                let transform = self
                    .managed_outputs
                    .iter()
                    .find(|m| m.name == item.connector)
                    .map(|m| m.output.current_transform())
                    .unwrap_or(Transform::Normal);
                (item, transform)
            })
            .collect();
        self.apply_resolved_outputs_with_transforms(&items, true);
    }

    pub(crate) fn apply_resolved_outputs_with_transforms(
        &mut self,
        resolved: &[(ResolvedOutput, Transform)],
        sync_wlr_heads: bool,
    ) {
        let prev_infos = self.build_output_infos();

        let mut existing: HashMap<String, ManagedOutput> = self
            .managed_outputs
            .drain(..)
            .map(|managed| (managed.name.clone(), managed))
            .collect();
        let mut next_managed = Vec::with_capacity(resolved.len());

        for (item, transform) in resolved {
            let phys_w = item.physical_px.0.max(1);
            let phys_h = item.physical_px.1.max(1);
            let refresh = i32::try_from(item.refresh_mhz)
                .unwrap_or(DEFAULT_REFRESH_MHZ)
                .max(1);
            let effective_scale = if item.scale.is_finite() && item.scale > 0.0 {
                item.scale
            } else {
                1.0
            };
            let mode = OutputMode {
                size: (phys_w as i32, phys_h as i32).into(),
                refresh,
            };
            let scale = Scale::Fractional(effective_scale);
            let origin = (item.logical_rect.x, item.logical_rect.y);

            if let Some(mut reused) = existing.remove(&item.connector) {
                reused.output.change_current_state(
                    Some(mode),
                    Some(*transform),
                    Some(scale),
                    Some(origin.into()),
                );
                reused.output.set_preferred(mode);
                self.space.map_output(&reused.output, origin);
                reused.damage_tracker = OutputDamageTracker::from_output(&reused.output);
                reused.logical_rect = item.logical_rect;
                reused.usable_area = item.logical_rect;
                reused.display.name = item.connector.clone();
                reused.display.vrr_mode = item.vrr;
                reused.display.allow_tearing = item.allow_tearing;
                reused.display.tearing_active = self.should_tear_next_frame(
                    reused.display.allow_tearing,
                    reused.display.tearing_supported,
                );
                next_managed.push(reused);
            } else {
                let output = Output::new(
                    item.connector.clone(),
                    PhysicalProperties {
                        size: (0, 0).into(),
                        subpixel: Subpixel::Unknown,
                        make: "Project-Tycho".to_string(),
                        model: item.connector.clone(),
                    },
                );
                output.change_current_state(
                    Some(mode),
                    Some(*transform),
                    Some(scale),
                    Some(origin.into()),
                );
                output.set_preferred(mode);
                let global = output.create_global::<Self>(&self.display_handle);
                self.space.map_output(&output, origin);
                let damage_tracker = OutputDamageTracker::from_output(&output);
                let display = OutputDisplayState {
                    name: item.connector.clone(),
                    vrr_mode: item.vrr,
                    allow_tearing: item.allow_tearing,
                    ..OutputDisplayState::default()
                };
                next_managed.push(ManagedOutput {
                    name: item.connector.clone(),
                    output,
                    global,
                    damage_tracker,
                    logical_rect: item.logical_rect,
                    usable_area: item.logical_rect,
                    display,
                    power_mode: OutputPowerMode::On,
                });
            }
        }

        for (removed_name, removed) in existing {
            self.space.unmap_output(&removed.output);
            self.display_handle.remove_global::<Self>(removed.global);
            self.lock_surfaces.remove(&removed_name);
            self.lock_surfaces.remove(&removed.output.name());
            self.output_power_state.notify_output_removed(&removed_name);
            if removed.output.name() != removed_name {
                self.output_power_state
                    .notify_output_removed(&removed.output.name());
            }
        }

        self.managed_outputs = next_managed;

        if sync_wlr_heads {
            let sync_entries: Vec<(ResolvedOutput, Transform, bool, bool)> = resolved
                .iter()
                .zip(self.managed_outputs.iter())
                .map(|((item, transform), managed)| {
                    let vrr_supported =
                        managed.display.vrr_support != VrrSupportState::NotSupported;
                    let adaptive_sync_enabled = vrr_supported
                        && (managed.display.vrr_enabled
                            || managed.display.vrr_mode != VrrMode::Off);
                    (
                        item.clone(),
                        *transform,
                        adaptive_sync_enabled,
                        vrr_supported,
                    )
                })
                .collect();
            let dhandle = self.display_handle.clone();
            self.wlr_output_manager_state.sync_from_resolved_outputs(
                &dhandle,
                &sync_entries,
                false,
            );
        }

        if !self.managed_outputs.is_empty() {
            self.output = self.managed_outputs[0].output.clone();
            self.damage_tracker = OutputDamageTracker::from_output(&self.output);
            self.output_display = self.managed_outputs[0].display.clone();
            let primary_rect = self.managed_outputs[0].logical_rect;
            let dim_commits = self.workspaces.set_output_rect(
                primary_rect.x,
                primary_rect.y,
                primary_rect.width,
                primary_rect.height,
            );

            let active_outputs = self.active_outputs();
            let mut layer_commits = Vec::new();
            for out in &active_outputs {
                layer_commits.extend(self.arrange_layers_and_collect_commits(out));
            }
            for (tile_id, rect) in deduplicate_commits(dim_commits.into_iter().chain(layer_commits))
            {
                self.apply_window_rect_no_z_order(tile_id, rect);
            }
            self.reapply_active_workspace_z_order();

            for managed in &self.managed_outputs {
                if let Some(lock_surface) = self
                    .lock_surfaces
                    .get(&managed.name)
                    .filter(|surface| surface.alive())
                {
                    lock_surface.with_pending_state(|state| {
                        state.size =
                            Some((managed.logical_rect.width, managed.logical_rect.height).into());
                    });
                    lock_surface.send_configure();
                }
            }

            self.refresh_keyboard_focus();
            self.sync_all_fractional_scales();
            #[cfg(feature = "xwayland")]
            self.sync_xwayland_scale();
            let new_infos = self.build_output_infos();
            if let Some(ipc) = self.ipc_server.as_mut() {
                ipc.sync_outputs_snapshot(new_infos.clone());
            }
            self.request_redraw();
            if new_infos != prev_infos {
                self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
            }
        } else {
            self.output_display.vrr_support = VrrSupportState::NotSupported;
            self.output_display.vrr_enabled = false;
            self.output_display.tearing_supported = false;
            self.output_display.tearing_active = false;
            if let Some(ipc) = self.ipc_server.as_mut() {
                ipc.sync_outputs_snapshot(Vec::new());
            }
            self.request_redraw();
            if !prev_infos.is_empty() {
                self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
            }
        }
    }

    /// Returns the live output VRR/tearing policy and hardware telemetry state.
    pub fn output_display_state(&self) -> &OutputDisplayState {
        &self.output_display
    }

    /// Updates the configured output VRR and tearing policy (and optional connector name),
    /// recalculates `tearing_active`, mirrors the state into [`IpcServer`], and broadcasts
    /// [`IpcEvent::OutputsChanged`] when the observable [`OutputDisplayState`] changes.
    pub fn set_output_display_policy(
        &mut self,
        name: Option<String>,
        vrr_mode: VrrMode,
        allow_tearing: bool,
    ) {
        let prev = self.output_display.clone();
        if let Some(connector) = name {
            self.output_display.name = connector;
        }
        self.output_display.vrr_mode = vrr_mode;
        self.output_display.allow_tearing = allow_tearing;
        self.output_display.tearing_active = self.should_tear_next_frame(
            self.output_display.allow_tearing,
            self.output_display.tearing_supported,
        );
        if let Some(primary) = self.managed_outputs.first_mut() {
            primary.display = self.output_display.clone();
        }
        let infos = self.build_output_infos();
        if let Some(ipc) = self.ipc_server.as_mut() {
            ipc.set_output_display_policy(
                self.output_display.vrr_mode,
                self.output_display.allow_tearing,
            );
            ipc.sync_output_hardware_state(
                self.output_display.name.clone(),
                self.output_display.vrr_support,
                self.output_display.vrr_enabled,
                self.output_display.tearing_supported,
                self.output_display.tearing_active,
            );
            ipc.sync_outputs_snapshot(infos);
        }
        if self.output_display != prev {
            self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
        }
    }

    /// Updates live DRM output connector name, VRR support/enabled flags, and async-flip
    /// tearing support, recalculates `tearing_active`, syncs into [`IpcServer`], and
    /// broadcasts [`IpcEvent::OutputsChanged`] when the observable state changes.
    pub fn update_output_hardware_caps(
        &mut self,
        name: impl Into<String>,
        vrr_support: VrrSupportState,
        vrr_enabled: bool,
        tearing_supported: bool,
    ) {
        let prev = self.output_display.clone();
        self.output_display.name = name.into();
        self.output_display.vrr_support = vrr_support;
        self.output_display.vrr_enabled = vrr_enabled;
        self.output_display.tearing_supported = tearing_supported;
        self.output_display.tearing_active =
            self.should_tear_next_frame(self.output_display.allow_tearing, tearing_supported);
        if let Some(primary) = self.managed_outputs.first_mut() {
            primary.display = self.output_display.clone();
        }
        let infos = self.build_output_infos();
        if let Some(ipc) = self.ipc_server.as_mut() {
            ipc.sync_output_hardware_state(
                self.output_display.name.clone(),
                self.output_display.vrr_support,
                self.output_display.vrr_enabled,
                self.output_display.tearing_supported,
                self.output_display.tearing_active,
            );
            ipc.sync_outputs_snapshot(infos);
        }
        if self.output_display != prev {
            self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
        }
    }

    pub(crate) fn clear_session_lock_interrupted_state(&mut self) {
        self.floating_drag = None;
        self.on_demand_layer_focus = None;
        self.suppressed_pointer_buttons.clear();
        self.intercepted_keycodes.clear();
        self.input_router.clear_chords();

        let mut popup_roots: Vec<WlSurface> = self
            .tile_to_window
            .values()
            .filter_map(|window| window.toplevel().map(|tl| tl.wl_surface().clone()))
            .collect();
        {
            let map = layer_map_for_output(&self.output);
            for layer in map.layers() {
                let surface = layer.wl_surface().clone();
                if !popup_roots.contains(&surface) {
                    popup_roots.push(surface);
                }
            }
        }
        for output in self.space.outputs() {
            if output == &self.output {
                continue;
            }
            let map = layer_map_for_output(output);
            for layer in map.layers() {
                let surface = layer.wl_surface().clone();
                if !popup_roots.contains(&surface) {
                    popup_roots.push(surface);
                }
            }
        }
        for root in &popup_roots {
            let popups: Vec<_> = PopupManager::popups_for_surface(root)
                .map(|(popup, _)| popup)
                .collect();
            for popup in popups {
                let _ = PopupManager::dismiss_popup(root, &popup);
            }
        }
        self.popups.cleanup();

        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.unset_grab(self);
        }

        if let Some(pointer) = self.seat.get_pointer() {
            let unset_serial = SERIAL_COUNTER.next_serial();
            pointer.unset_grab(self, unset_serial, 0);
            let location = Point::<f64, Logical>::from(self.input_router.pointer_position());
            let motion_serial = SERIAL_COUNTER.next_serial();
            pointer.motion(
                self,
                None,
                &MotionEvent {
                    location,
                    serial: motion_serial,
                    time: 0,
                },
            );
            pointer.frame(self);
        }

        self.cancel_active_touch_contacts();
    }

    fn cancel_active_touch_contacts(&mut self) {
        let cancelled_slots: Vec<(TouchSlot, WlSurface)> =
            self.active_touch_slots.drain().collect();
        if let Some(touch) = self.seat.get_touch() {
            if cancelled_slots.is_empty() {
                touch.cancel(self);
                return;
            }
            let grab = ActiveTouchCancelGrab {
                start_data: TouchGrabStartData {
                    focus: None,
                    slot: cancelled_slots[0].0,
                    location: Point::from((0.0, 0.0)),
                },
                slots: cancelled_slots,
            };
            touch.set_grab(self, grab, SERIAL_COUNTER.next_serial());
            touch.cancel(self);
            touch.unset_grab(self);
        }
    }

    /// Returns the live [`LockSurface`] for the named output when the session is locked.
    pub fn lock_surface_for_output(&self, name: &str) -> Option<&LockSurface> {
        if !self.is_session_locked() {
            return None;
        }
        if let Some(surface) = self
            .lock_surfaces
            .get(name)
            .filter(|surface| surface.alive())
        {
            return Some(surface);
        }
        let managed = self
            .managed_outputs
            .iter()
            .find(|managed| managed.name == name || managed.display.name == name)?;
        self.lock_surfaces
            .get(&managed.name)
            .filter(|surface| surface.alive())
    }

    /// Returns the live [`LockSurface`] for the primary output when the session is locked.
    pub fn active_lock_surface(&self) -> Option<&LockSurface> {
        self.lock_surface_for_output(&self.output.name())
    }

    /// Evicts disconnected [`LockSurface`] entries while keeping the session locked,
    /// clears seat focus and interrupted input state, and schedules an immediate
    /// blackout redraw when at least one dead lock surface was removed.
    pub fn cleanup_dead_lock_surfaces(&mut self) -> bool {
        let before = self.lock_surfaces.len();
        self.lock_surfaces.retain(|_, surface| surface.alive());
        if self.lock_surfaces.len() < before {
            self.clear_session_lock_interrupted_state();
            self.refresh_keyboard_focus();
            self.request_redraw();
            true
        } else {
            false
        }
    }

    /// Confirms a pending `ext-session-lock-v1` lock request by emitting `locked`
    /// and transitioning from [`SessionLockStatus::Locking`] to [`SessionLockStatus::Locked`].
    pub fn confirm_pending_session_lock(&mut self) -> bool {
        if matches!(self.session_lock_status, SessionLockStatus::Locking(_)) {
            if let SessionLockStatus::Locking(locker) =
                std::mem::replace(&mut self.session_lock_status, SessionLockStatus::Locked)
            {
                locker.lock();
                return true;
            }
        }
        false
    }

    /// Idempotently attaches an `ext-idle-notify-v1` notifier bound to `loop_handle`.
    pub fn attach_idle_notifier(&mut self, loop_handle: LoopHandle<'static, Self>) {
        if self.idle_notifier_state.is_none() {
            self.idle_notifier_state =
                Some(IdleNotifierState::new(&self.display_handle, loop_handle));
        }
    }

    /// Notifies `ext-idle-notify-v1` listeners of user activity on the compositor seat.
    pub fn notify_idle_activity(&mut self) {
        if let Some(notifier) = self.idle_notifier_state.as_mut() {
            notifier.notify_activity(&self.seat);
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
        if let Some(tile_id) = self.tile_id_for_wl_surface(surface) {
            if let Some(window) = self.tile_to_window.get(&tile_id) {
                return Some(window.clone());
            }
        }
        #[cfg(feature = "xwayland")]
        if let Some(window) = self
            .xwayland_runtime
            .override_redirect_window_for_surface(surface)
        {
            return Some(window);
        }
        None
    }

    pub(crate) fn queue_pending_toplevel(&mut self, surface: ToplevelSurface) {
        self.pending_toplevels.insert(
            surface.wl_surface().id(),
            PendingToplevel {
                surface,
                requested_fullscreen: None,
            },
        );
    }

    pub(crate) fn set_pending_toplevel_fullscreen(
        &mut self,
        surface: &ToplevelSurface,
        fullscreen: bool,
    ) {
        if let Some(pending) = self.pending_toplevels.get_mut(&surface.wl_surface().id()) {
            pending.requested_fullscreen = Some(fullscreen);
        }
    }

    pub(crate) fn take_pending_toplevel(
        &mut self,
        surface: &WlSurface,
    ) -> Option<(ToplevelSurface, Option<bool>)> {
        self.pending_toplevels
            .remove(&surface.id())
            .map(|pending| (pending.surface, pending.requested_fullscreen))
    }

    pub(crate) fn is_pending_toplevel(&self, surface: &ToplevelSurface) -> bool {
        self.pending_toplevels
            .contains_key(&surface.wl_surface().id())
    }

    fn exclusive_layer_surface(&self) -> Option<WlSurface> {
        [Layer::Overlay, Layer::Top].into_iter().find_map(|layer| {
            self.managed_outputs.iter().find_map(|managed| {
                let map = layer_map_for_output(&managed.output);
                let found = map
                    .layers_on(layer)
                    .rev()
                    .find(|surface| {
                        surface.cached_state().keyboard_interactivity
                            == KeyboardInteractivity::Exclusive
                    })
                    .map(|surface| surface.wl_surface().clone());
                found
            })
        })
    }

    /// Maps a newly created `xdg_toplevel` using [`WorkspaceSet::map_window`],
    /// commits its instant-snap size and decoration state, and places the
    /// [`Window`] into [`Space`] with zero animation timers.
    pub fn map_toplevel(&mut self, surface: ToplevelSurface) -> TileId {
        self.map_toplevel_with_fullscreen(surface, None)
    }

    pub(crate) fn map_toplevel_with_fullscreen(
        &mut self,
        surface: ToplevelSurface,
        requested_fullscreen: Option<bool>,
    ) -> TileId {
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

        let mut commits = self
            .workspaces
            .map_window(tile_id, &app_id, title.as_deref());
        if let Some(want_fullscreen) = requested_fullscreen {
            if let Ok(fs_commits) = self.workspaces.set_fullscreen(tile_id, want_fullscreen) {
                commits.extend(fs_commits);
            }
        }
        let deduped_commits = deduplicate_commits(commits);
        let initial_rect = deduped_commits
            .iter()
            .find(|(id, _)| *id == tile_id)
            .map(|(_, rect)| *rect)
            .unwrap_or_else(|| self.workspaces.usable_area());

        let is_fullscreen = matches!(
            self.workspaces.window_mode(tile_id),
            Some(WindowMode::Fullscreen { .. })
        );
        let mapped_on_active_workspace =
            self.workspaces.window_workspace(tile_id) == Some(self.workspaces.active_workspace());
        if mapped_on_active_workspace {
            self.on_demand_layer_focus = None;
        }
        let should_be_activated = !self.is_session_locked()
            && self.exclusive_layer_surface().is_none()
            && mapped_on_active_workspace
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
        for (moved_id, rect) in deduped_commits {
            if moved_id != tile_id {
                self.apply_window_rect_no_z_order(moved_id, rect);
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
            self.floating_z_order.retain(|&id| id != tile_id);
            if let Some(window) = self.tile_to_window.remove(&tile_id) {
                self.space.unmap_elem(&window);
            }
            let _ = self.workspaces.unmap_window(tile_id);
            self.refresh_keyboard_focus();
            self.broadcast_focus_changed();
            self.request_redraw();
        }
    }

    fn active_workspace_windows_back_to_front(&self) -> Vec<(TileId, Window)> {
        let active_ws = self.workspaces.active_workspace();
        let focused = self.workspaces.focused_window();
        let mut active: Vec<(TileId, Window)> = self
            .tile_to_window
            .iter()
            .filter(|(&id, _)| self.workspaces.window_workspace(id) == Some(active_ws))
            .map(|(&id, window)| (id, window.clone()))
            .collect();

        active.sort_by_key(|(tile_id, _)| {
            let tier: u8 = match self.workspaces.window_mode(*tile_id) {
                Some(WindowMode::Tiled) | None => 0,
                Some(WindowMode::Floating(_)) => 1,
                Some(WindowMode::Fullscreen { .. }) => 2,
            };
            let is_focused = focused == Some(*tile_id);
            let float_rank = if tier == 1 {
                self.floating_z_order.iter().position(|&id| id == *tile_id)
            } else {
                None
            };
            (tier, is_focused, float_rank, tile_id.0)
        });

        active
    }

    pub(crate) fn reapply_active_workspace_z_order(&mut self) {
        for (_, window) in self.active_workspace_windows_back_to_front() {
            self.space.raise_element(&window, false);
        }
        #[cfg(feature = "xwayland")]
        for window in self.xwayland_runtime.override_redirect_windows_in_order() {
            self.space.raise_element(&window, false);
        }
    }

    pub(crate) fn clear_stale_floating_drag(&mut self) {
        if let Some(drag) = self.floating_drag {
            let still_active_floating = self.workspaces.window_workspace(drag.tile_id)
                == Some(self.workspaces.active_workspace())
                && matches!(
                    self.workspaces.window_mode(drag.tile_id),
                    Some(WindowMode::Floating(_))
                );
            if !still_active_floating {
                self.floating_drag = None;
            }
        }
    }

    pub(crate) fn apply_window_rect_no_z_order(&mut self, tile_id: TileId, rect: PixelRect) {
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
            #[cfg(feature = "xwayland")]
            if let Some(x11) = window.x11_surface() {
                let x11_rect = smithay::utils::Rectangle::<i32, Logical>::new(
                    (rect.x, rect.y).into(),
                    (rect.width as i32, rect.height as i32).into(),
                );
                let _ = x11.configure(x11_rect);
                let _ = x11.set_fullscreen(is_fullscreen);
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

    /// Applies an instant-snap [`PixelRect`] to a tracked window in [`Space`] and
    /// sends its updated `xdg_toplevel` configure without animation timers.
    pub fn apply_window_rect(&mut self, tile_id: TileId, rect: PixelRect) {
        self.apply_window_rect_no_z_order(tile_id, rect);
        if self.workspaces.window_workspace(tile_id) == Some(self.workspaces.active_workspace()) {
            self.reapply_active_workspace_z_order();
        }
    }

    /// Synchronizes [`Space`] so it contains only windows belonging to the active
    /// workspace, positioned at their committed `(rect.x, rect.y)` coordinates in
    /// deterministic `Tiled -> Floating -> Fullscreen` back-to-front z-order.
    pub fn sync_active_workspace_space(&mut self) {
        let active_ws = self.workspaces.active_workspace();
        let inactive: Vec<Window> = self
            .tile_to_window
            .iter()
            .filter(|(&id, _)| self.workspaces.window_workspace(id) != Some(active_ws))
            .map(|(_, window)| window.clone())
            .collect();

        for window in inactive {
            self.space.unmap_elem(&window);
        }

        for (tile_id, window) in self.active_workspace_windows_back_to_front() {
            let rect = self
                .workspaces
                .window_rect(tile_id)
                .unwrap_or_else(|| self.workspaces.usable_area());
            self.space
                .map_element(window, Point::<i32, Logical>::from((rect.x, rect.y)), false);
        }
        self.reapply_active_workspace_z_order();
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
        if let Some(primary) = self.managed_outputs.first_mut() {
            primary.usable_area = self.workspaces.usable_area();
        }
        self.sync_ipc_outputs_snapshot();
        for &(tile_id, _, rect) in &commits {
            self.apply_window_rect_no_z_order(tile_id, rect);
        }
        if !commits.is_empty() {
            self.reapply_active_workspace_z_order();
        }
        commits
    }

    fn arrange_layers_and_collect_commits(
        &mut self,
        output: &Output,
    ) -> Vec<(TileId, u32, PixelRect)> {
        let zone = {
            let mut map = layer_map_for_output(output);
            map.arrange();
            map.non_exclusive_zone()
        };
        let out_name = output.name();
        let (fallback_w, fallback_h, origin_x, origin_y) = self
            .managed_outputs
            .iter()
            .find(|managed| managed.name == out_name)
            .map(|managed| {
                (
                    managed.logical_rect.width,
                    managed.logical_rect.height,
                    managed.logical_rect.x,
                    managed.logical_rect.y,
                )
            })
            .unwrap_or_else(|| {
                let (w, h) = self.workspaces.output_dimensions();
                let (ox, oy) = self.workspaces.output_origin();
                (w, h, ox, oy)
            });
        let usable_w = u32::try_from(zone.size.w).unwrap_or(fallback_w).max(1);
        let usable_h = u32::try_from(zone.size.h).unwrap_or(fallback_h).max(1);
        let usable_rect = PixelRect {
            x: origin_x.saturating_add(zone.loc.x),
            y: origin_y.saturating_add(zone.loc.y),
            width: usable_w,
            height: usable_h,
        };
        if let Some(managed) = self
            .managed_outputs
            .iter_mut()
            .find(|managed| managed.name == out_name)
        {
            managed.usable_area = usable_rect;
        }
        let commits = if out_name == self.output.name() {
            self.workspaces
                .set_usable_area(usable_rect.x, usable_rect.y, usable_w, usable_h)
        } else {
            Vec::new()
        };
        self.sync_ipc_outputs_snapshot();
        commits
    }

    /// Arranges `zwlr_layer_shell_v1` surfaces on `output`, reads its
    /// `non_exclusive_zone()`, updates [`WorkspaceSet`] usable area, commits
    /// instant-snap tile geometry, and refreshes keyboard focus for exclusive
    /// `Overlay` / `Top` layer surfaces.
    pub fn arrange_layers_and_resnap(&mut self, output: &Output) -> Vec<(TileId, u32, PixelRect)> {
        let commits = self.arrange_layers_and_collect_commits(output);
        for &(tile_id, _, rect) in &commits {
            self.apply_window_rect_no_z_order(tile_id, rect);
        }
        if !commits.is_empty() {
            self.reapply_active_workspace_z_order();
        }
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
        if self.is_session_locked() {
            for window in self.tile_to_window.values() {
                if let Some(toplevel) = window.toplevel() {
                    let changed = toplevel.with_pending_state(|state| {
                        let was_activated = state.states.contains(xdg_toplevel::State::Activated);
                        state.states.unset(xdg_toplevel::State::Activated);
                        was_activated
                    });
                    if changed {
                        toplevel.send_configure();
                    }
                }
                #[cfg(feature = "xwayland")]
                if let Some(x11) = window.x11_surface() {
                    let _ = x11.set_activated(false);
                }
            }
            let target = self
                .active_lock_surface()
                .map(|surface| surface.wl_surface().clone());
            if let Some(keyboard) = self.seat.get_keyboard() {
                keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
            }
            self.seat.text_input().leave();
            self.seat.text_input().set_focus(None);
            set_data_device_focus(&self.display_handle, &self.seat, None);
            set_primary_focus(&self.display_handle, &self.seat, None);
            return;
        }

        if let Some(surface) = self.on_demand_layer_focus.as_ref() {
            let still_valid = self.managed_outputs.iter().any(|managed| {
                let map = layer_map_for_output(&managed.output);
                map.layer_for_surface(surface, WindowSurfaceType::ALL)
                    .is_some_and(|layer| {
                        layer.cached_state().keyboard_interactivity
                            == KeyboardInteractivity::OnDemand
                    })
            });
            if !still_valid {
                self.on_demand_layer_focus = None;
            }
        }

        let exclusive_layer_surface = self.exclusive_layer_surface();
        let on_demand_layer_surface = if exclusive_layer_surface.is_none() {
            self.on_demand_layer_focus.clone()
        } else {
            None
        };
        let active_ws = self.workspaces.active_workspace();
        let active_focused =
            if exclusive_layer_surface.is_none() && on_demand_layer_surface.is_none() {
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
            #[cfg(feature = "xwayland")]
            if let Some(x11) = window.x11_surface() {
                let _ = x11.set_activated(should_activate);
            }
        }

        let target = exclusive_layer_surface
            .or(on_demand_layer_surface)
            .or_else(|| {
                let focused = active_focused?;
                let window = self.tile_to_window.get(&focused)?;
                self.wl_surface_for_window(window)
            });

        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
        }
    }

    /// Requests a graceful close for the window associated with `tile_id`
    /// (`xdg_toplevel::send_close` for Wayland surfaces, `X11Surface::close` for
    /// XWayland) without forcibly destroying client resources before the client unmaps.
    pub fn close_window(&mut self, tile_id: TileId) -> bool {
        let Some(window) = self.tile_to_window.get(&tile_id).cloned() else {
            return false;
        };
        if let Some(toplevel) = window.toplevel() {
            toplevel.send_close();
            let _ = self.display_handle.flush_clients();
            return true;
        }
        #[cfg(feature = "xwayland")]
        if let Some(x11) = window.x11_surface() {
            let _ = x11.close();
            return true;
        }
        false
    }

    fn spawn_detached_command(&self, program: &str, args: &[String]) {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(wayland_display) = self.wayland_display.as_deref() {
            cmd.env("WAYLAND_DISPLAY", wayland_display);
        }
        if let Some(ipc) = self.ipc_server.as_ref() {
            cmd.env(crate::ipc::IPC_SOCKET_ENV, ipc.socket_path());
        }
        if let Some(x11_display) = self.xwayland_display() {
            cmd.env("DISPLAY", format!(":{x11_display}"));
        }
        match cmd.spawn() {
            Ok(mut child) => {
                let _ = std::thread::Builder::new()
                    .name("tycho-reap".to_string())
                    .spawn(move || {
                        let _ = child.wait();
                    });
            }
            Err(err) => {
                tracing::warn!(
                    program = %program,
                    args = ?args,
                    error = %err,
                    "failed to spawn keybind command"
                );
            }
        }
    }

    /// Dispatches a unified [`CompositorAction`] from keyboard input (`winit` / `drm`)
    /// or IPC, immediately committing instant-snap window geometry and broadcasting
    /// [`IpcEvent::WorkspaceChanged`] / [`IpcEvent::FocusChanged`] to subscribers.
    pub fn apply_action(&mut self, action: CompositorAction) -> Vec<(TileId, u32, PixelRect)> {
        if self.is_session_locked() {
            return Vec::new();
        }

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
            CompositorAction::FocusNext { reverse } => {
                let _ = self.workspaces.focus_next(reverse);
                Vec::new()
            }
            CompositorAction::FocusDirection(direction) => {
                let _ = self.workspaces.focus_direction(direction);
                Vec::new()
            }
            CompositorAction::CloseFocused => {
                if let Some(tile_id) = self.workspaces.focused_window() {
                    let _ = self.close_window(tile_id);
                }
                return Vec::new();
            }
            CompositorAction::MoveToWorkspace(target_ws) => self
                .workspaces
                .move_active_to_workspace(target_ws)
                .unwrap_or_default(),
            CompositorAction::SpawnCommand { program, args } => {
                self.spawn_detached_command(&program, &args);
                return Vec::new();
            }
            CompositorAction::ExitSession => {
                self.running = false;
                return Vec::new();
            }
        };

        let active_workspace = self.workspaces.active_workspace();
        let focus_changed = self.workspaces.focused_window() != prev_focused;
        self.clear_stale_floating_drag();
        if active_workspace != prev_workspace || focus_changed || !commits.is_empty() {
            self.on_demand_layer_focus = None;
        }
        if focus_changed {
            if let Some(tile_id) = self.workspaces.focused_window() {
                if matches!(
                    self.workspaces.window_mode(tile_id),
                    Some(WindowMode::Floating(_))
                ) {
                    self.floating_z_order.retain(|&id| id != tile_id);
                    self.floating_z_order.push(tile_id);
                }
            }
        }

        for &(tile_id, _, rect) in &commits {
            self.apply_window_rect_no_z_order(tile_id, rect);
        }

        self.sync_active_workspace_space();
        self.refresh_keyboard_focus();
        self.request_redraw();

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
        self.handle_key_event_with_raw(keysym, None, pressed, modifiers)
    }

    /// Feeds a key event (with optional unmodified/raw keysym fallback) through
    /// [`InputRouter`], broadcasts any modifier lock event, and immediately
    /// executes any resulting [`CompositorAction`].
    pub fn handle_key_event_with_raw(
        &mut self,
        keysym: Keysym,
        raw_keysym: Option<Keysym>,
        pressed: bool,
        modifiers: ModifierState,
    ) -> Vec<(TileId, u32, PixelRect)> {
        let outcome = self
            .input_router
            .handle_key_with_raw(keysym, raw_keysym, pressed, modifiers);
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
        self.notify_idle_activity();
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
                if state.is_session_locked() {
                    if let Some(ipc_event) = state.input_router.update_modifiers(mod_state) {
                        state.broadcast_ipc_event(&ipc_event);
                    }
                    return FilterResult::Forward;
                }
                let raw_sym = handle.raw_syms().first().copied();
                let outcome = state.input_router.handle_key_with_raw(
                    handle.modified_sym(),
                    raw_sym,
                    pressed,
                    mod_state,
                );
                if let Some(ipc_event) = outcome.ipc_event {
                    state.broadcast_ipc_event(&ipc_event);
                }
                if pressed {
                    if outcome.consumed {
                        state.intercepted_keycodes.insert(key_code);
                        FilterResult::Intercept(outcome.action)
                    } else {
                        FilterResult::Forward
                    }
                } else {
                    let was_intercepted = state.intercepted_keycodes.remove(&key_code);
                    if outcome.consumed || was_intercepted {
                        FilterResult::Intercept(outcome.action)
                    } else {
                        FilterResult::Forward
                    }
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

    /// Applies virtual keyboard modifier masks and layout group to the seat XKB state,
    /// broadcasts `wl_keyboard.modifiers` to the focused client, and synchronizes
    /// [`InputRouter`] modifier state (broadcasting any lock-change IPC event).
    pub fn apply_virtual_keyboard_modifiers(
        &mut self,
        mods_depressed: u32,
        mods_latched: u32,
        mods_locked: u32,
        group: u32,
    ) {
        self.notify_idle_activity();
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };

        let Some((new_mods, effective_group)) = keyboard.with_xkb_state(self, |ctx| {
            let Ok(xkb) = ctx.xkb().lock() else {
                return None;
            };
            // SAFETY: `keymap` does not outlive the `xkb` MutexGuard, and `temp_state`
            // is dropped before the guard is released.
            let keymap = unsafe { xkb.keymap() };
            let num_layouts = keymap.num_layouts();
            let effective_group = if num_layouts == 0 {
                0
            } else {
                group.min(num_layouts - 1)
            };
            let mut temp_state = xkb::State::new(keymap);
            temp_state.update_mask(
                mods_depressed,
                mods_latched,
                mods_locked,
                0,
                0,
                effective_group,
            );
            let mut new_mods = ModifiersState::default();
            new_mods.update_with(&temp_state);
            Some((new_mods, effective_group))
        }) else {
            return;
        };

        let _ = keyboard.set_modifier_state(new_mods);

        keyboard.with_xkb_state(self, |ctx| {
            if let Ok(xkb) = ctx.xkb().lock() {
                // SAFETY: `live_state` is dropped before the `xkb` MutexGuard is
                // released, so its ref-count does not outlive `Xkb`.
                let mut live_state = unsafe { xkb.state().clone() };
                live_state.update_mask(
                    mods_depressed,
                    mods_latched,
                    mods_locked,
                    0,
                    0,
                    effective_group,
                );
            }
        });

        if let Some(focus) = keyboard.current_focus() {
            let seat = self.seat.clone();
            KeyboardTarget::modifiers(&focus, &seat, self, new_mods, SERIAL_COUNTER.next_serial());
        }

        let router_mods = ModifierState {
            logo: new_mods.logo,
            shift: new_mods.shift,
            ctrl: new_mods.ctrl,
            alt: new_mods.alt,
            caps_lock: new_mods.caps_lock,
            num_lock: new_mods.num_lock,
        };
        if let Some(ipc_event) = self.input_router.update_modifiers(router_mods) {
            self.broadcast_ipc_event(&ipc_event);
        }
    }

    fn layer_surface_under_in_layers(
        &self,
        pos: Point<f64, Logical>,
        layers: &[Layer],
    ) -> Option<(WlSurface, Point<f64, Logical>, KeyboardInteractivity)> {
        for &layer_kind in layers {
            for managed in &self.managed_outputs {
                let origin =
                    Point::<i32, Logical>::from((managed.logical_rect.x, managed.logical_rect.y));
                let map = layer_map_for_output(&managed.output);
                for layer in map.layers_on(layer_kind).rev() {
                    if let Some(geo) = map.layer_geometry(layer) {
                        let global_loc = origin + geo.loc;
                        let rel = pos - global_loc.to_f64();
                        if let Some((surface, surf_loc)) =
                            layer.surface_under(rel, WindowSurfaceType::ALL)
                        {
                            let interactivity = layer.cached_state().keyboard_interactivity;
                            return Some((
                                surface,
                                (global_loc + surf_loc).to_f64(),
                                interactivity,
                            ));
                        }
                    }
                }
            }
        }
        None
    }

    fn focus_on_demand_layer_surface(&mut self, surface: WlSurface) {
        if self.exclusive_layer_surface().is_some() {
            return;
        }
        self.on_demand_layer_focus = Some(surface);
        self.refresh_keyboard_focus();
    }

    pub(crate) fn surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        if self.is_session_locked() {
            for managed in &self.managed_outputs {
                if let Some(lock_surface) = self.lock_surface_for_output(&managed.name) {
                    let out_origin = Point::<i32, Logical>::from((
                        managed.logical_rect.x,
                        managed.logical_rect.y,
                    ));
                    let rel = pos - out_origin.to_f64();
                    if let Some((surface, loc)) = under_from_surface_tree(
                        lock_surface.wl_surface(),
                        rel,
                        (0, 0),
                        WindowSurfaceType::ALL,
                    ) {
                        return Some((surface, (out_origin + loc).to_f64()));
                    }
                }
            }
            return None;
        }
        if let Some((surface, loc, _)) =
            self.layer_surface_under_in_layers(pos, &[Layer::Overlay, Layer::Top])
        {
            return Some((surface, loc));
        }
        if let Some((window, window_loc)) = self.space.element_under(pos) {
            let rel = pos - window_loc.to_f64();
            if let Some((surface, surf_loc)) = window.surface_under(rel, WindowSurfaceType::ALL) {
                return Some((surface, (window_loc + surf_loc).to_f64()));
            }
        }
        if let Some((surface, loc, _)) =
            self.layer_surface_under_in_layers(pos, &[Layer::Bottom, Layer::Background])
        {
            return Some((surface, loc));
        }
        None
    }

    /// Returns the active [`CursorImageStatus`], falling back to
    /// [`CursorImageStatus::default_named`] if a client cursor surface is no longer alive.
    pub fn cursor_status(&self) -> CursorImageStatus {
        match &self.cursor_status {
            CursorImageStatus::Surface(surface) if !surface.is_alive() => {
                CursorImageStatus::default_named()
            }
            other => other.clone(),
        }
    }

    /// Updates the tracked [`CursorImageStatus`], reverting dead client cursor surfaces
    /// to [`CursorImageStatus::default_named`], and schedules a compositor redraw.
    pub fn set_cursor_status(&mut self, image: CursorImageStatus) {
        let resolved = match image {
            CursorImageStatus::Surface(surface) if !surface.is_alive() => {
                CursorImageStatus::default_named()
            }
            other => other,
        };
        self.cursor_status = resolved;
        self.request_redraw();
    }

    /// Validates cursor surface liveness in place (reverting dead client surfaces to
    /// [`CursorImageStatus::default_named`]) and returns the live [`CursorImageStatus`].
    pub fn refresh_cursor_status(&mut self) -> CursorImageStatus {
        if let CursorImageStatus::Surface(surface) = &self.cursor_status {
            if !surface.is_alive() {
                self.cursor_status = CursorImageStatus::default_named();
            }
        }
        self.cursor_status.clone()
    }

    /// Returns the pre-initialized default software pointer cursor buffer (`24×24` ARGB8888).
    pub fn default_cursor_buffer(&self) -> &MemoryRenderBuffer {
        &self.default_cursor_buffer
    }

    /// Processes absolute logical pointer motion, updating any active floating
    /// window Sticky-drag grab and forwarding [`MotionEvent`] + `frame` through
    /// the seat pointer.
    pub fn handle_pointer_motion_logical(&mut self, pos: (f64, f64), time_msec: u32) {
        self.notify_idle_activity();
        let prev_pos = self.input_router.pointer_position();
        self.input_router.handle_pointer_motion(pos.0, pos.1);
        let new_pos = self.input_router.pointer_position();
        if new_pos != prev_pos && !matches!(self.cursor_status(), CursorImageStatus::Hidden) {
            self.request_redraw();
        }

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
            return;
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

    /// Processes relative pointer motion by allowing movement across all active
    /// managed output logical rectangles (clamping to the nearest point inside an
    /// active output when outside all of them, or falling back to
    /// `0..output_dimensions` when no outputs are active) and delegating to
    /// [`Self::handle_pointer_motion_logical`].
    pub fn handle_pointer_motion_delta(&mut self, delta: (f64, f64), time_msec: u32) {
        let (x, y) = self.input_router.pointer_position();
        let cand_x = x + delta.0;
        let cand_y = y + delta.1;
        let (next_x, next_y) = if self.managed_outputs.is_empty() {
            let (output_w, output_h) = self.workspaces.output_dimensions();
            (
                cand_x.clamp(0.0, output_w as f64),
                cand_y.clamp(0.0, output_h as f64),
            )
        } else {
            let inside_any = self.managed_outputs.iter().any(|managed| {
                let r = managed.logical_rect;
                let min_x = f64::from(r.x);
                let min_y = f64::from(r.y);
                let max_x = min_x + f64::from(r.width);
                let max_y = min_y + f64::from(r.height);
                cand_x >= min_x && cand_x <= max_x && cand_y >= min_y && cand_y <= max_y
            });
            if inside_any {
                (cand_x, cand_y)
            } else {
                let mut best = (cand_x, cand_y);
                let mut best_dist_sq = f64::INFINITY;
                for managed in &self.managed_outputs {
                    let r = managed.logical_rect;
                    let min_x = f64::from(r.x);
                    let min_y = f64::from(r.y);
                    let max_x = min_x + f64::from(r.width);
                    let max_y = min_y + f64::from(r.height);
                    let cx = cand_x.clamp(min_x, max_x);
                    let cy = cand_y.clamp(min_y, max_y);
                    let dx = cand_x - cx;
                    let dy = cand_y - cy;
                    let dist_sq = dx * dx + dy * dy;
                    if dist_sq < best_dist_sq {
                        best_dist_sq = dist_sq;
                        best = (cx, cy);
                    }
                }
                best
            }
        };
        self.handle_pointer_motion_logical((next_x, next_y), time_msec);
    }

    /// Processes a physical pointer axis (scroll wheel / touchpad) event from any
    /// Smithay [`InputBackend`], constructing an [`AxisFrame`] and forwarding it to
    /// the seat pointer via [`Self::handle_pointer_axis_frame`].
    pub fn handle_pointer_axis<B: InputBackend>(&mut self, event: &B::PointerAxisEvent) {
        self.notify_idle_activity();
        let source = event.source();
        let mut frame = AxisFrame::new(event.time_msec()).source(source);
        let mut has_axis_data = false;

        for axis in [Axis::Horizontal, Axis::Vertical] {
            let rel_dir = event.relative_direction(axis);
            frame = frame.relative_direction(axis, rel_dir);

            let v120 = event.amount_v120(axis);
            let amount = event
                .amount(axis)
                .or_else(|| v120.map(|value| value * 15.0 / 120.0));
            let is_finger_stop = source == AxisSource::Finger && amount == Some(0.0);
            let has_value = amount.is_some_and(|value| value != 0.0);
            let has_v120 = v120.is_some_and(|value| value != 0.0);

            if has_value || has_v120 || is_finger_stop {
                has_axis_data = true;
                if let Some(val) = amount {
                    frame = frame.value(axis, val);
                }
                if let Some(step) = v120.filter(|value| *value != 0.0) {
                    frame = frame.v120(axis, step as i32);
                }
                if is_finger_stop {
                    frame = frame.stop(axis);
                }
            }
        }

        if has_axis_data {
            self.handle_pointer_axis_frame(frame);
        }
    }

    /// Forwards a pre-built [`AxisFrame`] followed by a pointer `frame` event to
    /// the active seat pointer (including to a focused lock surface while locked).
    pub fn handle_pointer_axis_frame(&mut self, frame: AxisFrame) {
        self.notify_idle_activity();
        if let Some(pointer) = self.seat.get_pointer() {
            pointer.axis(self, frame);
            pointer.frame(self);
        }
    }

    /// Processes a pointer button press or release: hit-tests active-workspace
    /// surfaces (`Overlay`/`Top` layer surfaces first, then [`Space`]), updates
    /// window focus and z-order on click, starts/ends `Meta`-drag grabs for
    /// floating windows, and forwards [`ButtonEvent`] + `frame` through the seat
    /// pointer.
    pub fn handle_pointer_button(&mut self, button_code: u32, state: ButtonState, time_msec: u32) {
        self.notify_idle_activity();
        let pressed = state == ButtonState::Pressed;
        self.input_router
            .handle_pointer_button(button_code, pressed);

        if self.is_session_locked() {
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
            return;
        }

        let mut suppress_client_button = false;

        if pressed {
            self.clear_stale_floating_drag();
            let popup_grabbed = self
                .seat
                .get_pointer()
                .is_some_and(|pointer| pointer.is_grabbed())
                && self
                    .seat
                    .get_keyboard()
                    .is_some_and(|keyboard| keyboard.is_grabbed());
            if self.floating_drag.is_some() {
                suppress_client_button = true;
                self.suppressed_pointer_buttons.insert(button_code);
            } else if !popup_grabbed {
                let pos_tuple = self.input_router.pointer_position();
                let pos = Point::<f64, Logical>::from(pos_tuple);
                if let Some((layer_surface, _, interactivity)) =
                    self.layer_surface_under_in_layers(pos, &[Layer::Overlay, Layer::Top])
                {
                    if interactivity == KeyboardInteractivity::OnDemand {
                        self.focus_on_demand_layer_surface(layer_surface);
                    }
                } else if let Some(window) = self
                    .space
                    .element_under(pos)
                    .map(|(window, _)| window.clone())
                {
                    if let Some(tile_id) = self.tile_id_for_window(&window) {
                        self.on_demand_layer_focus = None;
                        let focus_changed = self.workspaces.focus_window(tile_id);
                        if matches!(
                            self.workspaces.window_mode(tile_id),
                            Some(WindowMode::Floating(_))
                        ) {
                            self.floating_z_order.retain(|&id| id != tile_id);
                            self.floating_z_order.push(tile_id);
                        }
                        self.space.raise_element(&window, false);
                        self.reapply_active_workspace_z_order();
                        self.request_redraw();
                        self.refresh_keyboard_focus();
                        if focus_changed {
                            self.broadcast_focus_changed();
                        }
                        if button_code == BTN_LEFT && self.input_router.modifiers().logo {
                            if let Some(WindowMode::Floating(rect)) =
                                self.workspaces.window_mode(tile_id)
                            {
                                self.floating_drag = Some(FloatingDragState {
                                    tile_id,
                                    start_pointer: pos_tuple,
                                    start_rect: rect,
                                });
                                suppress_client_button = true;
                                self.suppressed_pointer_buttons.insert(button_code);
                            }
                        }
                    }
                } else if let Some((layer_surface, _, interactivity)) =
                    self.layer_surface_under_in_layers(pos, &[Layer::Bottom, Layer::Background])
                {
                    if interactivity == KeyboardInteractivity::OnDemand {
                        self.focus_on_demand_layer_surface(layer_surface);
                    }
                }
            }
        } else {
            if let Some(drag) = self.floating_drag {
                if button_code == BTN_LEFT || !self.input_router.is_pointer_dragging() {
                    self.floating_drag = None;
                    if self.input_router.snap_mode() == SnapMode::MagneticAll {
                        let _ = self.workspaces.auto_bond_floating(drag.tile_id);
                    } else {
                        let _ = self.workspaces.unbond_floating_if_detached(drag.tile_id);
                    }
                }
            }
            suppress_client_button = self.suppressed_pointer_buttons.remove(&button_code);
        }

        if !suppress_client_button {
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
    }

    /// Processes a touch-down contact at logical `pos`: hit-tests active-workspace
    /// surfaces (`Overlay`/`Top` layer surfaces first, then [`Space`]), focuses and
    /// raises any hit [`Space`] window when not intercepted by an `Overlay`/`Top`
    /// layer surface, marks redraw, and forwards [`DownEvent`] through the seat touch
    /// handle.
    pub fn handle_touch_down(&mut self, slot: TouchSlot, pos: (f64, f64), time_msec: u32) {
        self.notify_idle_activity();
        let location = Point::<f64, Logical>::from(pos);
        if !self.is_session_locked() {
            if let Some((layer_surface, _, interactivity)) =
                self.layer_surface_under_in_layers(location, &[Layer::Overlay, Layer::Top])
            {
                if interactivity == KeyboardInteractivity::OnDemand {
                    self.focus_on_demand_layer_surface(layer_surface);
                }
            } else if let Some(window) = self
                .space
                .element_under(location)
                .map(|(window, _)| window.clone())
            {
                if let Some(tile_id) = self.tile_id_for_window(&window) {
                    self.on_demand_layer_focus = None;
                    let focus_changed = self.workspaces.focus_window(tile_id);
                    if matches!(
                        self.workspaces.window_mode(tile_id),
                        Some(WindowMode::Floating(_))
                    ) {
                        self.floating_z_order.retain(|&id| id != tile_id);
                        self.floating_z_order.push(tile_id);
                    }
                    self.space.raise_element(&window, false);
                    self.reapply_active_workspace_z_order();
                    self.refresh_keyboard_focus();
                    if focus_changed {
                        self.broadcast_focus_changed();
                    }
                }
            } else if let Some((layer_surface, _, interactivity)) =
                self.layer_surface_under_in_layers(location, &[Layer::Bottom, Layer::Background])
            {
                if interactivity == KeyboardInteractivity::OnDemand {
                    self.focus_on_demand_layer_surface(layer_surface);
                }
            }
        }

        self.request_redraw();

        let under = self.surface_under(location);
        if let Some((surface, _)) = &under {
            self.active_touch_slots.insert(slot, surface.clone());
        } else {
            self.active_touch_slots.remove(&slot);
        }
        if let Some(touch) = self.seat.get_touch() {
            let serial = SERIAL_COUNTER.next_serial();
            touch.down(
                self,
                under,
                &DownEvent {
                    slot,
                    location,
                    serial,
                    time: time_msec,
                },
            );
        }
    }

    /// Processes a touch-motion update for `slot` at logical `pos` through the
    /// unified seat touch handle.
    pub fn handle_touch_motion(&mut self, slot: TouchSlot, pos: (f64, f64), time_msec: u32) {
        self.notify_idle_activity();
        let location = Point::<f64, Logical>::from(pos);
        let under = self.surface_under(location);
        if let Some(touch) = self.seat.get_touch() {
            touch.motion(
                self,
                under,
                &TouchMotionEvent {
                    slot,
                    location,
                    time: time_msec,
                },
            );
        }
    }

    /// Processes a touch-up release for `slot` through the unified seat touch handle.
    pub fn handle_touch_up(&mut self, slot: TouchSlot, time_msec: u32) {
        self.notify_idle_activity();
        self.active_touch_slots.remove(&slot);
        if let Some(touch) = self.seat.get_touch() {
            let serial = SERIAL_COUNTER.next_serial();
            touch.up(
                self,
                &UpEvent {
                    slot,
                    serial,
                    time: time_msec,
                },
            );
        }
    }

    /// Commits a touch event frame on the unified seat touch handle.
    pub fn handle_touch_frame(&mut self) {
        if let Some(touch) = self.seat.get_touch() {
            touch.frame(self);
        }
    }

    /// Cancels all active touch contacts on the unified seat touch handle.
    pub fn handle_touch_cancel(&mut self) {
        self.cancel_active_touch_contacts();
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
        if mode == SnapMode::MagneticAll {
            let _ = self.workspaces.auto_bond_floating(tile_id);
        } else {
            let _ = self.workspaces.unbond_floating_if_detached(tile_id);
        }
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
            self.apply_window_rect_no_z_order(id, rect);
        }
        if !commits.is_empty() {
            self.reapply_active_workspace_z_order();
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
    /// updates [`WorkspaceSet`] logical output dimensions, re-arranges
    /// layer-shell exclusive zones, and commits deduplicated usable-area
    /// geometry so each affected window receives at most one configure.
    pub fn resize_output(&mut self, width: u32, height: u32, scale_factor: f64) {
        let clamped_w = width.max(1);
        let clamped_h = height.max(1);
        let effective_scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let mode = OutputMode {
            size: (clamped_w as i32, clamped_h as i32).into(),
            refresh: DEFAULT_REFRESH_MHZ,
        };
        let scale = Scale::Fractional(effective_scale);
        self.output
            .change_current_state(Some(mode), None, Some(scale), None);
        self.output.set_preferred(mode);
        self.damage_tracker = OutputDamageTracker::from_output(&self.output);

        let logical_w = ((clamped_w as f64) / effective_scale).round().max(1.0) as u32;
        let logical_h = ((clamped_h as f64) / effective_scale).round().max(1.0) as u32;

        if let Some(primary) = self.managed_outputs.first_mut() {
            primary.logical_rect.width = logical_w;
            primary.logical_rect.height = logical_h;
            primary.damage_tracker = OutputDamageTracker::from_output(&self.output);
            let head_name = primary.name.clone();
            let dhandle = self.display_handle.clone();
            self.wlr_output_manager_state.update_head_mode_and_scale(
                &dhandle,
                &head_name,
                (clamped_w, clamped_h),
                DEFAULT_REFRESH_MHZ as u32,
                effective_scale,
            );
        }

        let dim_commits = self.workspaces.set_output_dimensions(logical_w, logical_h);
        let output = self.output.clone();
        let layer_commits = self.arrange_layers_and_collect_commits(&output);

        for (tile_id, rect) in deduplicate_commits(dim_commits.into_iter().chain(layer_commits)) {
            self.apply_window_rect_no_z_order(tile_id, rect);
        }
        self.reapply_active_workspace_z_order();
        if let Some(lock_surface) = self.active_lock_surface() {
            lock_surface.with_pending_state(|state| {
                state.size = Some((logical_w, logical_h).into());
            });
            lock_surface.send_configure();
        }
        self.refresh_keyboard_focus();
        self.sync_all_fractional_scales();
        #[cfg(feature = "xwayland")]
        self.sync_xwayland_scale();
        self.request_redraw();
        self.broadcast_ipc_event(&IpcEvent::OutputsChanged);
    }

    pub(crate) fn track_fractional_scale_surface(&mut self, surface: &WlSurface) {
        self.fractional_scale_surfaces
            .retain(|_, weak| weak.upgrade().is_ok());
        self.fractional_scale_surfaces
            .insert(surface.id(), surface.downgrade());
    }

    fn scale_for_surface(&self, surface: &WlSurface) -> f64 {
        for managed in &self.managed_outputs {
            if self
                .lock_surface_for_output(&managed.name)
                .is_some_and(|lock| lock.wl_surface() == surface)
            {
                return managed.output.current_scale().fractional_scale();
            }
            let layer_map = layer_map_for_output(&managed.output);
            if layer_map
                .layer_for_surface(surface, WindowSurfaceType::ALL)
                .is_some()
            {
                return managed.output.current_scale().fractional_scale();
            }
        }
        self.output.current_scale().fractional_scale()
    }

    /// Propagates the target output's current fractional scale to `surface` via
    /// `wp_fractional_scale_v1`.
    pub fn sync_surface_fractional_scale(&self, surface: &WlSurface) {
        let scale = self.scale_for_surface(surface);
        with_states(surface, |states| {
            with_fractional_scale(states, |fractional_scale| {
                fractional_scale.set_preferred_scale(scale);
            });
        });
    }

    /// Propagates each active output's current fractional scale to all tracked
    /// `wp_fractional_scale_v1` surfaces, mapped windows, layer surfaces, and lock surfaces.
    pub fn sync_all_fractional_scales(&self) {
        let primary_scale = self.output.current_scale().fractional_scale();
        for weak in self.fractional_scale_surfaces.values() {
            if let Ok(surface) = weak.upgrade() {
                self.sync_surface_fractional_scale(&surface);
            }
        }
        for window in self.tile_to_window.values() {
            if let Some(surface) = self.wl_surface_for_window(window) {
                with_surface_tree_downward(
                    &surface,
                    (),
                    |_, _, _| TraversalAction::DoChildren(()),
                    |_, states, _| {
                        with_fractional_scale(states, |fractional_scale| {
                            fractional_scale.set_preferred_scale(primary_scale);
                        });
                    },
                    |_, _, _| true,
                );
            }
        }
        for managed in &self.managed_outputs {
            let scale = managed.output.current_scale().fractional_scale();
            let layer_map = layer_map_for_output(&managed.output);
            for layer in layer_map.layers() {
                with_surface_tree_downward(
                    layer.wl_surface(),
                    (),
                    |_, _, _| TraversalAction::DoChildren(()),
                    |_, states, _| {
                        with_fractional_scale(states, |fractional_scale| {
                            fractional_scale.set_preferred_scale(scale);
                        });
                    },
                    |_, _, _| true,
                );
            }
            if let Some(lock_surface) = self.lock_surface_for_output(&managed.name) {
                with_surface_tree_downward(
                    lock_surface.wl_surface(),
                    (),
                    |_, _, _| TraversalAction::DoChildren(()),
                    |_, states, _| {
                        with_fractional_scale(states, |fractional_scale| {
                            fractional_scale.set_preferred_scale(scale);
                        });
                    },
                    |_, _, _| true,
                );
            }
        }
    }

    /// Advertises `zwp_linux_dmabuf_v1` with `formats` and stores the resulting
    /// [`DmabufGlobal`] on `self.dmabuf_global`.
    pub fn init_dmabuf_global(&mut self, formats: Vec<DrmFormat>) -> DmabufGlobal {
        if let Some(old) = self.dmabuf_global.take() {
            self.dmabuf_state
                .destroy_global::<Self>(&self.display_handle, old);
        }
        self.dmabuf_formats = formats.iter().copied().collect();
        let global = self
            .dmabuf_state
            .create_global::<Self>(&self.display_handle, formats);
        self.dmabuf_global = Some(global);
        global
    }

    /// Returns `true` when `zwp_linux_dmabuf_v1` is active and advertises `format`.
    pub fn supports_dmabuf_format(&self, format: DrmFormat) -> bool {
        self.dmabuf_global.is_some() && self.dmabuf_formats.contains(&format)
    }

    /// Returns `true` when `zwp_linux_dmabuf_v1` is active and advertises any modifier for `code`.
    pub fn supports_dmabuf_fourcc(&self, code: Fourcc) -> bool {
        self.dmabuf_global.is_some() && self.dmabuf_formats.iter().any(|format| format.code == code)
    }

    /// Installs an optional GPU renderer DMA-BUF import validator invoked by
    /// `DmabufHandler::dmabuf_imported` before acknowledging client buffers.
    pub fn set_dmabuf_validator(&mut self, validator: impl FnMut(&Dmabuf) -> bool + 'static) {
        self.dmabuf_validator = Some(Box::new(validator));
    }

    pub(crate) fn validate_dmabuf_import(&mut self, dmabuf: &Dmabuf) -> bool {
        if let Some(validator) = self.dmabuf_validator.as_mut() {
            validator(dmabuf)
        } else {
            true
        }
    }

    /// Returns `true` while any IPC client has buffered partial input or pending
    /// outbound bytes requiring non-blocking flushing.
    pub fn has_active_ipc_clients(&self) -> bool {
        self.ipc_server
            .as_ref()
            .is_some_and(IpcServer::has_active_clients)
    }

    /// Registers the [`IpcServer`] listening socket FD (and dynamically tracks
    /// accepted client FDs) with `loop_handle` so idle event loops sleep
    /// without periodic IPC polling.
    pub fn attach_ipc_event_source(
        &mut self,
        loop_handle: LoopHandle<'static, Self>,
    ) -> Result<(), CompositorInitError> {
        let Some(ipc) = self.ipc_server.as_ref() else {
            return Ok(());
        };
        let listener_fd = ipc
            .listener_fd()
            .try_clone_to_owned()
            .map_err(|err| CompositorInitError::EventSource(err.to_string()))?;
        loop_handle
            .insert_source(
                Generic::new(listener_fd, Interest::READ, CalloopMode::Level),
                |_, _, state| {
                    state.poll_ipc();
                    Ok(PostAction::Continue)
                },
            )
            .map_err(|err| CompositorInitError::EventSource(err.to_string()))?;
        self.ipc_loop_handle = Some(loop_handle);
        self.sync_ipc_client_sources();
        Ok(())
    }

    fn sync_ipc_client_sources(&mut self) {
        let Some(loop_handle) = self.ipc_loop_handle.clone() else {
            return;
        };
        let active_fds: Vec<(u64, Result<std::os::fd::OwnedFd, std::io::Error>)> =
            match self.ipc_server.as_ref() {
                Some(ipc) => ipc
                    .client_fds()
                    .into_iter()
                    .map(|(id, fd)| (id, fd.try_clone_to_owned()))
                    .collect(),
                None => Vec::new(),
            };

        let active_ids: HashSet<u64> = active_fds.iter().map(|(id, _)| *id).collect();
        let stale_ids: Vec<u64> = self
            .ipc_client_tokens
            .keys()
            .copied()
            .filter(|id| !active_ids.contains(id))
            .collect();
        for stale_id in stale_ids {
            if let Some(token) = self.ipc_client_tokens.remove(&stale_id) {
                loop_handle.remove(token);
            }
        }

        for (client_id, owned_fd_res) in active_fds {
            if self.ipc_client_tokens.contains_key(&client_id) {
                continue;
            }
            if let Ok(owned_fd) = owned_fd_res {
                if let Ok(token) = loop_handle.insert_source(
                    Generic::new(owned_fd, Interest::READ, CalloopMode::Level),
                    |_, _, state| {
                        state.poll_ipc();
                        Ok(PostAction::Continue)
                    },
                ) {
                    self.ipc_client_tokens.insert(client_id, token);
                }
            }
        }
    }

    /// Returns `true` when at least one immediate (non-damage-gated)
    /// `zwlr_screencopy_frame_v1` capture is queued.
    pub fn has_immediate_screencopy(&self) -> bool {
        self.screencopy_state.has_immediate()
    }

    /// Fulfills queued `zwlr_screencopy_frame_v1` captures by software-compositing
    /// committed `wl_shm` surfaces into the client's `wl_shm` target buffer.
    pub fn fulfill_pending_screencopies_software(&mut self, damaged: bool) {
        crate::capture::fulfill_pending_screencopies_software_impl(self, damaged);
    }

    /// Fulfills queued `zwlr_screencopy_frame_v1` captures using [`GlowRenderer`]
    /// (`Bind<Dmabuf>` for DMA-BUF targets and offscreen `GlesRenderbuffer` +
    /// `ExportMem::copy_framebuffer` for SHM targets).
    #[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
    pub fn fulfill_pending_screencopies_glow(
        &mut self,
        renderer: &mut smithay::backend::renderer::glow::GlowRenderer,
        damaged: bool,
    ) {
        crate::capture::fulfill_pending_screencopies_glow_impl(self, renderer, damaged);
    }

    /// Polls the optional [`IpcServer`] once, synchronizes any IPC-mutated
    /// window geometries into [`Space`] and `xdg_toplevel` configures, and stops
    /// the event loop if `ExitSession` was requested.
    pub fn poll_ipc(&mut self) {
        let Some(mut ipc) = self.ipc_server.take() else {
            return;
        };

        let pre_poll_tearing_states: Vec<bool> = self
            .managed_outputs
            .iter()
            .map(|managed| {
                self.should_tear_next_frame(
                    managed.display.allow_tearing,
                    managed.display.tearing_supported,
                )
            })
            .collect();
        let tearing_changed_pre_poll = if self.managed_outputs.is_empty() {
            let pre_poll = self.should_tear_next_frame(
                self.output_display.allow_tearing,
                self.output_display.tearing_supported,
            );
            pre_poll != self.output_display.tearing_active
        } else {
            self.managed_outputs
                .iter()
                .zip(pre_poll_tearing_states.iter())
                .any(|(managed, &next)| managed.display.tearing_active != next)
        };
        if !ipc.has_pending_activity() && !tearing_changed_pre_poll {
            self.ipc_server = Some(ipc);
            self.sync_ipc_client_sources();
            return;
        }

        let prev_workspace = self.workspaces.active_workspace();
        let prev_focused = self.workspaces.focused_window();
        let before_windows: Vec<_> = self
            .tile_to_window
            .keys()
            .copied()
            .map(|id| {
                (
                    id,
                    self.workspaces.window_workspace(id),
                    self.workspaces.window_rect(id),
                    self.workspaces.window_mode(id),
                )
            })
            .collect();

        if self.managed_outputs.is_empty() {
            self.output_display.tearing_active = self.should_tear_next_frame(
                self.output_display.allow_tearing,
                self.output_display.tearing_supported,
            );
        } else {
            for (managed, next_tearing) in
                self.managed_outputs.iter_mut().zip(pre_poll_tearing_states)
            {
                managed.display.tearing_active = next_tearing;
            }
            self.output_display = self.managed_outputs[0].display.clone();
        }
        let mods = self.input_router.modifiers();
        ipc.sync_runtime_flags(mods.caps_lock, mods.num_lock, self.is_session_locked());
        ipc.sync_outputs_snapshot(self.build_output_infos());
        let _ = ipc.poll_once_deferred_reload(&mut self.workspaces);
        let input_reloads = ipc.take_pending_input_reloads();
        for (client_id, path) in input_reloads {
            let response = match crate::input::resolve_effective_input_config(
                path.as_deref().map(std::path::Path::new),
            )
            .map_err(|err| err.to_string())
            .and_then(|cfg| self.apply_input_config(cfg))
            {
                Ok(()) => IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Ack,
                },
                Err(message) => IpcResponse::Error {
                    version: IPC_PROTOCOL_VERSION,
                    code: "invalid_input_config".to_string(),
                    message,
                },
            };
            ipc.complete_deferred_response(client_id, response);
        }
        if ipc.exit_requested() {
            self.running = false;
        }
        let mut display_policy_changed = false;
        let policy_updates = ipc.take_pending_output_policy_updates();
        for (name, vrr_mode, allow_tearing) in policy_updates {
            if let Some(managed) = self
                .managed_outputs
                .iter_mut()
                .find(|managed| managed.name == name || managed.display.name == name)
            {
                if managed.display.vrr_mode != vrr_mode
                    || managed.display.allow_tearing != allow_tearing
                {
                    managed.display.vrr_mode = vrr_mode;
                    managed.display.allow_tearing = allow_tearing;
                    display_policy_changed = true;
                }
            }
        }
        if !self.managed_outputs.is_empty() {
            self.output_display = self.managed_outputs[0].display.clone();
        } else {
            let ipc_display = ipc.output_display_state();
            if ipc_display.vrr_mode != self.output_display.vrr_mode
                || ipc_display.allow_tearing != self.output_display.allow_tearing
            {
                self.output_display.vrr_mode = ipc_display.vrr_mode;
                self.output_display.allow_tearing = ipc_display.allow_tearing;
                display_policy_changed = true;
            }
        }

        let mut tearing_changed_post_poll = false;
        if self.managed_outputs.is_empty() {
            let updated_tearing_active = self.should_tear_next_frame(
                self.output_display.allow_tearing,
                self.output_display.tearing_supported,
            );
            if updated_tearing_active != self.output_display.tearing_active {
                self.output_display.tearing_active = updated_tearing_active;
                tearing_changed_post_poll = true;
            }
        } else {
            for idx in 0..self.managed_outputs.len() {
                let allow_tearing = self.managed_outputs[idx].display.allow_tearing;
                let tearing_supported = self.managed_outputs[idx].display.tearing_supported;
                let updated = self.should_tear_next_frame(allow_tearing, tearing_supported);
                if updated != self.managed_outputs[idx].display.tearing_active {
                    self.managed_outputs[idx].display.tearing_active = updated;
                    tearing_changed_post_poll = true;
                }
            }
            self.output_display = self.managed_outputs[0].display.clone();
        }
        ipc.sync_outputs_snapshot(self.build_output_infos());
        let tearing_active_changed = tearing_changed_pre_poll || tearing_changed_post_poll;
        if tearing_active_changed && !display_policy_changed {
            ipc.broadcast_event(&IpcEvent::OutputsChanged);
        }
        let focus_requested = ipc.take_focus_window_requested();
        let close_windows = ipc.take_pending_close_windows();
        let touch_actions = ipc.take_pending_touch_actions();
        self.ipc_server = Some(ipc);
        self.sync_ipc_client_sources();
        if display_policy_changed || tearing_active_changed {
            self.request_redraw();
        }

        let mut geometry_changed = false;
        for (tile_id, prev_ws, prev_rect, prev_mode) in before_windows {
            let current_ws = self.workspaces.window_workspace(tile_id);
            let current_rect = self.workspaces.window_rect(tile_id);
            let current_mode = self.workspaces.window_mode(tile_id);
            if current_ws != prev_ws || current_rect != prev_rect || current_mode != prev_mode {
                if let Some(rect) = current_rect {
                    self.apply_window_rect_no_z_order(tile_id, rect);
                    geometry_changed = true;
                }
            }
        }

        let workspace_changed = self.workspaces.active_workspace() != prev_workspace;
        let focus_changed = self.workspaces.focused_window() != prev_focused;

        self.clear_stale_floating_drag();
        if workspace_changed || focus_changed || focus_requested || geometry_changed {
            self.on_demand_layer_focus = None;
        }
        if focus_changed || focus_requested {
            if let Some(tile_id) = self.workspaces.focused_window() {
                if matches!(
                    self.workspaces.window_mode(tile_id),
                    Some(WindowMode::Floating(_))
                ) {
                    self.floating_z_order.retain(|&id| id != tile_id);
                    self.floating_z_order.push(tile_id);
                }
            }
        }

        if workspace_changed || geometry_changed {
            self.sync_active_workspace_space();
        } else if focus_changed || focus_requested {
            self.reapply_active_workspace_z_order();
        }
        if geometry_changed || workspace_changed || focus_changed || focus_requested {
            self.refresh_keyboard_focus();
            self.request_redraw();
        }

        for tile_id in close_windows {
            let _ = self.close_window(tile_id);
        }

        for action in touch_actions {
            match action {
                TouchAction::Down {
                    slot,
                    x,
                    y,
                    time_msec,
                } => self.handle_touch_down(TouchSlot::from(Some(slot)), (x, y), time_msec),
                TouchAction::Motion {
                    slot,
                    x,
                    y,
                    time_msec,
                } => self.handle_touch_motion(TouchSlot::from(Some(slot)), (x, y), time_msec),
                TouchAction::Up { slot, time_msec } => {
                    self.handle_touch_up(TouchSlot::from(Some(slot)), time_msec);
                }
                TouchAction::Frame => self.handle_touch_frame(),
                TouchAction::Cancel => self.handle_touch_cancel(),
            }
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
    let mut state = TychoCompositorState::new(display_handle, width, height, Some(ipc_server));
    state.attach_idle_notifier(event_loop.handle());
    state.attach_ipc_event_source(event_loop.handle())?;

    let listening_socket = ListeningSocketSource::new_auto()?;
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
pub(crate) static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};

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
        let _guard = TEST_ENV_LOCK.lock().expect("env mutex poisoned");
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
            received_motions: Vec<(f64, f64)>,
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
                match event {
                    wl_pointer::Event::Button {
                        button,
                        state: btn_state,
                        ..
                    } => {
                        state.received_buttons.push((button, u32::from(btn_state)));
                    }
                    wl_pointer::Event::Motion {
                        surface_x,
                        surface_y,
                        ..
                    } => {
                        state.received_motions.push((surface_x, surface_y));
                    }
                    _ => {}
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
        assert!(state.process_seat_key_input(Keycode::new(XKB_UP), KeyState::Released, 4));
        assert!(state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Released, 5));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Released, 6));

        // Meta + Up press & release must suppress orphan Up release.
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Pressed, 7));
        assert!(state.process_seat_key_input(Keycode::new(XKB_UP), KeyState::Pressed, 8));
        assert!(state.process_seat_key_input(Keycode::new(XKB_UP), KeyState::Released, 9));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Released, 10));

        // Meta-first chord release: release Super_L BEFORE W -> W release must still be intercepted.
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Pressed, 11));
        assert!(state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Pressed, 12));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Released, 13));
        assert!(state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Released, 14));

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
            "Meta + W + Up chord keys and releases must not leak to client; received: {:?}",
            client.received_keys
        );

        // Plain `a` press & release MUST be delivered to the focused client.
        assert!(!state.process_seat_key_input(Keycode::new(XKB_A), KeyState::Pressed, 15));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_A), KeyState::Released, 16));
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

        // Meta + right-click (0x111) must NOT start floating_drag.
        const BTN_RIGHT: u32 = 0x111;
        state.handle_pointer_button(BTN_RIGHT, ButtonState::Pressed, 23);
        assert!(
            state.floating_drag.is_none(),
            "Meta + right-click (0x111) must not initiate floating_drag"
        );
        state.handle_pointer_button(BTN_RIGHT, ButtonState::Released, 24);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(
            client.received_buttons.contains(&(BTN_RIGHT, 1)),
            "non-BTN_LEFT click must still reach client"
        );

        // Clear recorded client pointer events before starting Meta + BTN_LEFT drag.
        client.received_buttons.clear();
        client.received_motions.clear();

        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 25);
        assert!(state.floating_drag.is_some());

        // Drag so proposed x = 8 (within 16px magnetic threshold of left output edge x = 0).
        let target_dx = 8 - float_start.x;
        state.handle_pointer_motion_delta((f64::from(target_dx), 0.0), 26);
        let snapped_rect = state
            .workspaces
            .window_rect(tile1)
            .expect("floating tile1 must have a rect after drag");
        assert_eq!(
            snapped_rect.x, 0,
            "Meta + Shift pointer drag within 16px of left edge must magnetically snap x to 0; got {snapped_rect:?}"
        );

        // Release pointer button -> ends floating drag grab; subsequent motion must not move tile1.
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 27);
        assert!(state.floating_drag.is_none());
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(
            client.received_buttons.is_empty(),
            "Meta + BTN_LEFT drag press/release must not forward button events to client; got {:?}",
            client.received_buttons
        );
        assert!(
            client.received_motions.is_empty(),
            "Meta + BTN_LEFT drag must not forward pointer motion to client; got {:?}",
            client.received_motions
        );

        state.handle_pointer_motion_delta((100.0, 50.0), 28);
        assert_eq!(
            state.workspaces.window_rect(tile1),
            Some(snapped_rect),
            "floating window must stay stationary after pointer button release"
        );

        // Starting a Meta + BTN_LEFT drag and switching workspace cancels floating_drag cleanly.
        let drag2_x = f64::from(snapped_rect.x) + 20.0;
        let drag2_y = f64::from(snapped_rect.y) + 20.0;
        state.handle_pointer_motion_logical((drag2_x, drag2_y), 29);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 30);
        assert!(
            state.floating_drag.is_some(),
            "Meta + BTN_LEFT on floating window must start drag"
        );
        let _ = state.apply_action(CompositorAction::SwitchWorkspace(2));
        assert!(
            state.floating_drag.is_none(),
            "switching workspaces must cancel active floating_drag"
        );

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn workspace_sync_preserves_tiled_floating_fullscreen_z_order() {
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, QueueHandle};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        #[derive(Default)]
        struct ZOrderTestClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for ZOrderTestClient {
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
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for ZOrderTestClient {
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

        impl Dispatch<wl_compositor::WlCompositor, ()> for ZOrderTestClient {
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

        impl Dispatch<wl_shm::WlShm, ()> for ZOrderTestClient {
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

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for ZOrderTestClient {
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

        impl Dispatch<wl_buffer::WlBuffer, ()> for ZOrderTestClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for ZOrderTestClient {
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

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for ZOrderTestClient {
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

        impl Dispatch<xdg_surface::XdgSurface, ()> for ZOrderTestClient {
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

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for ZOrderTestClient {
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
            event_queue: &mut wayland_client::EventQueue<ZOrderTestClient>,
            client: &mut ZOrderTestClient,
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

        let dir = unique_temp_dir("z-order-sync");
        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1200, 600, None);
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert Wayland client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<ZOrderTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = ZOrderTestClient::default();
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
        let shm = client.shm.clone().expect("wl_shm must be bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base must be bound");

        let buf_w = 1200i32;
        let buf_h = 600i32;
        let stride = buf_w * 4;
        let buf_size = (stride * buf_h) as usize;
        let shm_path = dir.join("shm-zorder.bin");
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
        let buf3 = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());

        // Map three windows on workspace 1: tile1 (Tiled), tile2 (Floating), tile3 (Fullscreen).
        let s1 = compositor.create_surface(&qh, ());
        let x1 = wm_base.get_xdg_surface(&s1, &qh, ());
        let t1 = x1.get_toplevel(&qh, ());
        t1.set_app_id("org.example.tiled".to_string());
        s1.commit();

        let s2 = compositor.create_surface(&qh, ());
        let x2 = wm_base.get_xdg_surface(&s2, &qh, ());
        let t2 = x2.get_toplevel(&qh, ());
        t2.set_app_id("org.example.floating".to_string());
        s2.commit();

        let s3 = compositor.create_surface(&qh, ());
        let x3 = wm_base.get_xdg_surface(&s3, &qh, ());
        let t3 = x3.get_toplevel(&qh, ());
        t3.set_app_id("org.example.fullscreen".to_string());
        s3.commit();

        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        s1.attach(Some(&buf1), 0, 0);
        s1.commit();
        s2.attach(Some(&buf2), 0, 0);
        s2.commit();
        s3.attach(Some(&buf3), 0, 0);
        s3.commit();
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
        let tile3 = TileId(3);

        // Toggle tile2 -> Floating, tile3 -> Fullscreen; keep tile1 -> Tiled.
        assert!(state.workspaces.focus_window(tile2));
        let _ = state.apply_action(CompositorAction::ToggleFloating);
        assert!(matches!(
            state.workspaces.window_mode(tile2),
            Some(WindowMode::Floating(_))
        ));

        assert!(state.workspaces.focus_window(tile3));
        let _ = state.apply_action(CompositorAction::ToggleFullscreen);
        assert!(matches!(
            state.workspaces.window_mode(tile3),
            Some(WindowMode::Fullscreen { .. })
        ));
        assert!(matches!(
            state.workspaces.window_mode(tile1),
            Some(WindowMode::Tiled)
        ));

        // Switch away to workspace 2 and back to workspace 1.
        let _ = state.apply_action(CompositorAction::SwitchWorkspace(2));
        assert_eq!(state.space.elements().len(), 0);
        let _ = state.apply_action(CompositorAction::SwitchWorkspace(1));

        // Resize the tiled window via apply_window_rect; it must NOT bury Floating or Fullscreen.
        let tiled_rect = state
            .workspaces
            .window_rect(tile1)
            .expect("tile1 must have a rect");
        state.apply_window_rect(
            tile1,
            PixelRect {
                width: tiled_rect.width.saturating_sub(20),
                ..tiled_rect
            },
        );

        let z_order: Vec<TileId> = state
            .space
            .elements()
            .filter_map(|w| {
                w.toplevel()
                    .and_then(|toplevel| state.tile_id_for_surface(toplevel))
            })
            .collect();
        assert_eq!(
            z_order,
            vec![tile1, tile2, tile3],
            "Space back-to-front order must place Tiled below Floating and Floating below Fullscreen"
        );

        // Clicking an already-focused window must still mark needs_redraw() == true.
        state.space.refresh();
        let _ = state.take_needs_redraw();
        assert!(!state.needs_redraw());
        assert_eq!(state.workspaces.focused_window(), Some(tile3));
        state.handle_pointer_motion_logical((50.0, 50.0), 10);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 11);
        assert!(
            state.needs_redraw(),
            "clicking an already-focused Space window must set needs_redraw() == true"
        );

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn already_mapped_z_order_and_ipc_float_raise_remain_deterministic() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, QueueHandle};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        use crate::ipc::{IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION};

        #[derive(Default)]
        struct IpcZOrderClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for IpcZOrderClient {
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
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for IpcZOrderClient {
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

        impl Dispatch<wl_compositor::WlCompositor, ()> for IpcZOrderClient {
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

        impl Dispatch<wl_shm::WlShm, ()> for IpcZOrderClient {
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

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for IpcZOrderClient {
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

        impl Dispatch<wl_buffer::WlBuffer, ()> for IpcZOrderClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for IpcZOrderClient {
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

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for IpcZOrderClient {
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

        impl Dispatch<xdg_surface::XdgSurface, ()> for IpcZOrderClient {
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

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for IpcZOrderClient {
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
            event_queue: &mut wayland_client::EventQueue<IpcZOrderClient>,
            client: &mut IpcZOrderClient,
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

        let dir = unique_temp_dir("z-order-ipc-float");
        let sock_path = dir.join("tycho.sock");
        let ipc_server = IpcServer::bind(&sock_path).expect("failed to bind IpcServer");

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1200, 600, Some(ipc_server));
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert Wayland client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<IpcZOrderClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = IpcZOrderClient::default();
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
        let shm = client.shm.clone().expect("wl_shm must be bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base must be bound");

        let buf_w = 1200i32;
        let buf_h = 600i32;
        let stride = buf_w * 4;
        let buf_size = (stride * buf_h) as usize;
        let shm_path = dir.join("shm-zorder-ipc.bin");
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
        let buf3 = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());
        let buf4 = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());
        let buf5 = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());

        // Part A: Map Fullscreen (tile1) and Floating (tile2) on workspace 1 first,
        // then map a new Tiled window (tile3) onto workspace 1 without switching workspaces.
        let s1 = compositor.create_surface(&qh, ());
        let x1 = wm_base.get_xdg_surface(&s1, &qh, ());
        let t1 = x1.get_toplevel(&qh, ());
        t1.set_app_id("org.example.fullscreen".to_string());
        s1.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        s1.attach(Some(&buf1), 0, 0);
        s1.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        let tile_fs = TileId(1);
        let _ = state.apply_action(CompositorAction::ToggleFullscreen);
        assert!(matches!(
            state.workspaces.window_mode(tile_fs),
            Some(WindowMode::Fullscreen { .. })
        ));

        let s2 = compositor.create_surface(&qh, ());
        let x2 = wm_base.get_xdg_surface(&s2, &qh, ());
        let t2 = x2.get_toplevel(&qh, ());
        t2.set_app_id("org.example.floating".to_string());
        s2.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        s2.attach(Some(&buf2), 0, 0);
        s2.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        let tile_float = TileId(2);
        let _ = state.apply_action(CompositorAction::ToggleFloating);
        assert!(matches!(
            state.workspaces.window_mode(tile_float),
            Some(WindowMode::Floating(_))
        ));

        // Now map a brand-new Tiled window onto workspace 1 without switching workspaces.
        let s3 = compositor.create_surface(&qh, ());
        let x3 = wm_base.get_xdg_surface(&s3, &qh, ());
        let t3 = x3.get_toplevel(&qh, ());
        t3.set_app_id("org.example.tiled".to_string());
        s3.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        s3.attach(Some(&buf3), 0, 0);
        s3.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        let tile_tiled = TileId(3);
        assert!(matches!(
            state.workspaces.window_mode(tile_tiled),
            Some(WindowMode::Tiled)
        ));

        let z_order_ws1: Vec<TileId> = state
            .space
            .elements()
            .filter_map(|w| {
                w.toplevel()
                    .and_then(|toplevel| state.tile_id_for_surface(toplevel))
            })
            .collect();
        assert_eq!(
            z_order_ws1,
            vec![tile_tiled, tile_float, tile_fs],
            "newly mapped Tiled window must not render above already-mapped Floating or Fullscreen windows"
        );

        // Part B: Switch to workspace 2, map two overlapping Floating windows, and focus the
        // lower floating window via IPC FocusWindow.
        let _ = state.apply_action(CompositorAction::SwitchWorkspace(2));

        let s4 = compositor.create_surface(&qh, ());
        let x4 = wm_base.get_xdg_surface(&s4, &qh, ());
        let t4 = x4.get_toplevel(&qh, ());
        t4.set_app_id("org.example.float-a".to_string());
        s4.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        s4.attach(Some(&buf4), 0, 0);
        s4.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        let float_a = TileId(4);
        let _ = state.apply_action(CompositorAction::ToggleFloating);

        let s5 = compositor.create_surface(&qh, ());
        let x5 = wm_base.get_xdg_surface(&s5, &qh, ());
        let t5 = x5.get_toplevel(&qh, ());
        t5.set_app_id("org.example.float-b".to_string());
        s5.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        s5.attach(Some(&buf5), 0, 0);
        s5.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        let float_b = TileId(5);
        let _ = state.apply_action(CompositorAction::ToggleFloating);

        let z_before: Vec<TileId> = state
            .space
            .elements()
            .filter_map(|w| {
                w.toplevel()
                    .and_then(|toplevel| state.tile_id_for_surface(toplevel))
            })
            .collect();
        assert_eq!(
            z_before,
            vec![float_a, float_b],
            "float_b should initially be stacked above float_a"
        );

        let mut ipc_client =
            UnixStream::connect(&sock_path).expect("failed to connect to IpcServer");
        ipc_client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("failed to set IPC read timeout");
        let mut ipc_reader =
            BufReader::new(ipc_client.try_clone().expect("failed to clone IPC stream"));

        let send_ipc = |stream: &mut UnixStream,
                        reader: &mut BufReader<UnixStream>,
                        state: &mut TychoCompositorState,
                        cmd: IpcCommand|
         -> IpcResponse {
            let line = serde_json::to_string(&IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: cmd,
            })
            .expect("failed to serialize IPC request");
            writeln!(stream, "{line}").expect("failed to write IPC request");
            stream.flush().expect("failed to flush IPC request");
            for _ in 0..50 {
                state.poll_ipc();
                let mut resp_line = String::new();
                if reader.read_line(&mut resp_line).is_ok() && !resp_line.is_empty() {
                    return serde_json::from_str(resp_line.trim())
                        .expect("failed to parse IPC response");
                }
                thread::sleep(Duration::from_millis(2));
            }
            panic!("IPC response did not arrive");
        };

        let resp_ok = send_ipc(
            &mut ipc_client,
            &mut ipc_reader,
            &mut state,
            IpcCommand::FocusWindow {
                window_id: float_a.0,
            },
        );
        assert_eq!(
            resp_ok,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            }
        );

        let z_after: Vec<TileId> = state
            .space
            .elements()
            .filter_map(|w| {
                w.toplevel()
                    .and_then(|toplevel| state.tile_id_for_surface(toplevel))
            })
            .collect();
        assert_eq!(
            z_after,
            vec![float_b, float_a],
            "IPC FocusWindow must promote the focused floating window to the top of Space"
        );

        // Unknown window_id and inactive-workspace window_id must both return IpcResponse::Error.
        let resp_unknown = send_ipc(
            &mut ipc_client,
            &mut ipc_reader,
            &mut state,
            IpcCommand::FocusWindow { window_id: 9999 },
        );
        assert!(
            matches!(resp_unknown, IpcResponse::Error { .. }),
            "unknown FocusWindow must return IpcResponse::Error, got {resp_unknown:?}"
        );

        let resp_inactive = send_ipc(
            &mut ipc_client,
            &mut ipc_reader,
            &mut state,
            IpcCommand::FocusWindow {
                window_id: tile_fs.0,
            },
        );
        assert!(
            matches!(resp_inactive, IpcResponse::Error { .. }),
            "inactive-workspace FocusWindow must return IpcResponse::Error, got {resp_inactive:?}"
        );

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn floating_drag_tracks_suppressed_pointer_buttons_across_chords_and_cancel() {
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm,
            wl_shm_pool, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        const BTN_RIGHT: u32 = 0x111;

        #[derive(Default)]
        struct DragButtonClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            seat: Option<wl_seat::WlSeat>,
            pointer: Option<wl_pointer::WlPointer>,
            received_buttons: Vec<(u32, u32)>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for DragButtonClient {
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

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for DragButtonClient {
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

        impl Dispatch<wl_compositor::WlCompositor, ()> for DragButtonClient {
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

        impl Dispatch<wl_shm::WlShm, ()> for DragButtonClient {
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

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for DragButtonClient {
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

        impl Dispatch<wl_buffer::WlBuffer, ()> for DragButtonClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for DragButtonClient {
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

        impl Dispatch<wl_seat::WlSeat, ()> for DragButtonClient {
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
                    if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                        state.pointer = Some(seat.get_pointer(qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_pointer::WlPointer, ()> for DragButtonClient {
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

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for DragButtonClient {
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

        impl Dispatch<xdg_surface::XdgSurface, ()> for DragButtonClient {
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

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for DragButtonClient {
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
            event_queue: &mut wayland_client::EventQueue<DragButtonClient>,
            client: &mut DragButtonClient,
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

        let dir = unique_temp_dir("drag-suppressed-buttons");
        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1200, 600, None);
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert Wayland client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<DragButtonClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = DragButtonClient::default();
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
        let shm = client.shm.clone().expect("wl_shm must be bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base must be bound");

        let buf_w = 1200i32;
        let buf_h = 600i32;
        let stride = buf_w * 4;
        let buf_size = (stride * buf_h) as usize;
        let shm_path = dir.join("shm-drag.bin");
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
        let buf = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());

        let s1 = compositor.create_surface(&qh, ());
        let x1 = wm_base.get_xdg_surface(&s1, &qh, ());
        let t1 = x1.get_toplevel(&qh, ());
        t1.set_app_id("org.example.float-drag".to_string());
        s1.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        s1.attach(Some(&buf), 0, 0);
        s1.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        state.space.refresh();

        let tile1 = TileId(1);
        let _ = state.apply_action(CompositorAction::ToggleFloating);
        let float_rect = state
            .workspaces
            .window_rect(tile1)
            .expect("floating window must have rect");
        let inside_x = (float_rect.x + 20) as f64;
        let inside_y = (float_rect.y + 20) as f64;

        // Move pointer inside floating window so client receives pointer enter.
        state.handle_pointer_motion_logical((inside_x, inside_y), 1);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        client.received_buttons.clear();

        // (a) Multi-button chord: press BTN_RIGHT (forwarded), hold Meta + press BTN_LEFT (drag
        //     starts, BTN_LEFT suppressed), release BTN_RIGHT (forwarded, drag stays active),
        //     release BTN_LEFT (suppressed, drag ends).
        const XKB_SUPER_L: u32 = 133;
        state.handle_pointer_button(BTN_RIGHT, ButtonState::Pressed, 10);
        let _ = state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Pressed, 10);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 11);
        assert!(
            state.floating_drag.is_some(),
            "Meta + BTN_LEFT on floating window must start floating_drag"
        );

        state.handle_pointer_button(BTN_RIGHT, ButtonState::Released, 12);
        assert!(
            state.floating_drag.is_some(),
            "releasing BTN_RIGHT while BTN_LEFT is still held must keep floating_drag active"
        );
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(
            client.received_buttons,
            vec![(BTN_RIGHT, 1), (BTN_RIGHT, 0)],
            "client must receive BTN_RIGHT press and release without BTN_LEFT leaking"
        );

        client.received_buttons.clear();
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 13);
        assert!(
            state.floating_drag.is_none(),
            "releasing BTN_LEFT must end floating_drag"
        );
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(
            client.received_buttons.is_empty(),
            "BTN_LEFT release after drag must be suppressed, got {:?}",
            client.received_buttons
        );

        // (b) Cancelled drag: start Meta + BTN_LEFT drag, cancel via SwitchWorkspace(2) and
        //     switch back to workspace 1, then release BTN_LEFT -> zero orphan release delivered.
        state.handle_pointer_motion_logical((inside_x, inside_y), 20);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 21);
        assert!(
            state.floating_drag.is_some(),
            "Meta + BTN_LEFT must start second floating_drag"
        );

        let _ = state.apply_action(CompositorAction::SwitchWorkspace(2));
        assert!(
            state.floating_drag.is_none(),
            "SwitchWorkspace(2) must cancel floating_drag"
        );
        let _ = state.apply_action(CompositorAction::SwitchWorkspace(1));
        state.handle_pointer_motion_logical((inside_x, inside_y), 22);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        client.received_buttons.clear();

        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 23);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(
            client.received_buttons.is_empty(),
            "releasing BTN_LEFT after cancelled drag must not deliver an orphan release to client, got {:?}",
            client.received_buttons
        );

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ipc_same_window_focus_and_action_clear_on_demand_layer_focus() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, QueueHandle};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
        use wayland_protocols_wlr::layer_shell::v1::client::{
            zwlr_layer_shell_v1, zwlr_layer_surface_v1,
        };

        use crate::ipc::{IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION};

        #[derive(Default)]
        struct OnDemandIpcClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
            toplevel_states: Vec<Vec<u32>>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for OnDemandIpcClient {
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
                        "zwlr_layer_shell_v1" => {
                            state.layer_shell = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for OnDemandIpcClient {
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

        impl Dispatch<wl_compositor::WlCompositor, ()> for OnDemandIpcClient {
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

        impl Dispatch<wl_shm::WlShm, ()> for OnDemandIpcClient {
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

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for OnDemandIpcClient {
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

        impl Dispatch<wl_buffer::WlBuffer, ()> for OnDemandIpcClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for OnDemandIpcClient {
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

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for OnDemandIpcClient {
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

        impl Dispatch<xdg_surface::XdgSurface, ()> for OnDemandIpcClient {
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

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for OnDemandIpcClient {
            fn event(
                state: &mut Self,
                _proxy: &xdg_toplevel::XdgToplevel,
                event: xdg_toplevel::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let xdg_toplevel::Event::Configure { states, .. } = event {
                    let parsed = states
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|&chunk| u32::from_ne_bytes(chunk))
                        .collect();
                    state.toplevel_states.push(parsed);
                }
            }
        }

        impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for OnDemandIpcClient {
            fn event(
                _state: &mut Self,
                _proxy: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
                _event: zwlr_layer_shell_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for OnDemandIpcClient {
            fn event(
                _state: &mut Self,
                layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
                event: zwlr_layer_surface_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
                    layer_surface.ack_configure(serial);
                }
            }
        }

        fn roundtrip(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            event_queue: &mut wayland_client::EventQueue<OnDemandIpcClient>,
            client: &mut OnDemandIpcClient,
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

        let dir = unique_temp_dir("ipc-same-window-ondemand");
        let sock_path = dir.join("ipc.sock");
        let ipc_server = IpcServer::bind(&sock_path).expect("failed to bind IpcServer");

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1200, 600, Some(ipc_server));
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert Wayland client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<OnDemandIpcClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = OnDemandIpcClient::default();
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
        let shm = client.shm.clone().expect("wl_shm must be bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base must be bound");
        let layer_shell = client
            .layer_shell
            .clone()
            .expect("zwlr_layer_shell_v1 must be bound");

        let make_buffer = |name: &str, w: i32, h: i32| {
            let stride = w * 4;
            let size = (stride * h) as usize;
            let path = dir.join(format!("{name}.bin"));
            let file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&path)
                .expect("failed to create shm file");
            file.set_len(size as u64).expect("failed to size shm file");
            let pool = shm.create_pool(file.as_fd(), size as i32, &qh, ());
            pool.create_buffer(0, w, h, stride, wl_shm::Format::Argb8888, &qh, ())
        };

        let win_surface = compositor.create_surface(&qh, ());
        let win_xdg = wm_base.get_xdg_surface(&win_surface, &qh, ());
        let win_toplevel = win_xdg.get_toplevel(&qh, ());
        win_toplevel.set_app_id("org.example.bug0037".to_string());
        win_surface.commit();

        let layer_wl = compositor.create_surface(&qh, ());
        let layer_surf = layer_shell.get_layer_surface(
            &layer_wl,
            None,
            zwlr_layer_shell_v1::Layer::Top,
            "tycho-ondemand".to_string(),
            &qh,
            (),
        );
        layer_surf
            .set_anchor(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left);
        layer_surf.set_size(200, 100);
        layer_surf
            .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand);
        layer_wl.commit();

        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let win_buf = make_buffer("win", 1200, 600);
        let layer_buf = make_buffer("layer", 200, 100);
        win_surface.attach(Some(&win_buf), 0, 0);
        win_surface.commit();
        layer_wl.attach(Some(&layer_buf), 0, 0);
        layer_wl.commit();

        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        state.space.refresh();

        let tile1 = TileId(1);
        assert_eq!(state.workspaces.focused_window(), Some(tile1));
        let tile1_surface = state
            .tile_to_window
            .get(&tile1)
            .and_then(|w| w.toplevel().map(|t| t.wl_surface().clone()))
            .expect("tile1 must be mapped");

        // Click the OnDemand Top layer surface so tile1 loses seat keyboard focus & Activated
        // while workspaces.focused_window() remains Some(tile1).
        state.handle_pointer_motion_logical((50.0, 50.0), 1);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 2);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 3);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert!(
            state.on_demand_layer_focus.is_some(),
            "clicking OnDemand layer surface must set on_demand_layer_focus"
        );
        assert_eq!(state.workspaces.focused_window(), Some(tile1));
        let kb_focus_on_layer = state.seat.get_keyboard().and_then(|kb| kb.current_focus());
        assert_ne!(
            kb_focus_on_layer.as_ref(),
            Some(&tile1_surface),
            "tile1 must lose keyboard focus when OnDemand layer is clicked"
        );
        assert!(
            !client
                .toplevel_states
                .last()
                .expect("toplevel must have configure states")
                .contains(&(xdg_toplevel::State::Activated as u32)),
            "tile1 must lose Activated state while OnDemand layer has focus"
        );

        // Connect IPC client and send FocusWindow targeting the already-focused tile1.
        let mut ipc_client =
            UnixStream::connect(&sock_path).expect("failed to connect to IpcServer");
        ipc_client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("failed to set IPC read timeout");
        let mut ipc_reader =
            BufReader::new(ipc_client.try_clone().expect("failed to clone IPC stream"));

        let line = serde_json::to_string(&IpcRequest {
            version: IPC_PROTOCOL_VERSION,
            command: IpcCommand::FocusWindow { window_id: tile1.0 },
        })
        .expect("failed to serialize FocusWindow");
        writeln!(ipc_client, "{line}").expect("failed to write FocusWindow");
        ipc_client.flush().expect("failed to flush FocusWindow");

        let mut resp: Option<IpcResponse> = None;
        for _ in 0..50 {
            state.poll_ipc();
            let mut resp_line = String::new();
            if ipc_reader.read_line(&mut resp_line).is_ok() && !resp_line.is_empty() {
                resp = Some(
                    serde_json::from_str(resp_line.trim()).expect("failed to parse IPC response"),
                );
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            resp,
            Some(IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            }),
            "IPC FocusWindow on already-focused tile1 must return Ok(Ack)"
        );

        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(
            state.on_demand_layer_focus.is_none(),
            "IPC FocusWindow on already-focused tile1 must clear on_demand_layer_focus"
        );
        assert_eq!(
            state.seat.get_keyboard().and_then(|kb| kb.current_focus()),
            Some(tile1_surface.clone()),
            "seat keyboard focus must return to tile1 after IPC FocusWindow"
        );
        assert!(
            client
                .toplevel_states
                .last()
                .expect("toplevel must have configure states")
                .contains(&(xdg_toplevel::State::Activated as u32)),
            "tile1 must regain Activated state after IPC FocusWindow"
        );

        // Click the OnDemand layer again, then invoke ToggleFullscreen via apply_action.
        state.handle_pointer_motion_logical((50.0, 50.0), 10);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 11);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 12);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(state.on_demand_layer_focus.is_some());

        let _ = state.apply_action(CompositorAction::ToggleFullscreen);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert!(
            state.on_demand_layer_focus.is_none(),
            "apply_action(ToggleFullscreen) must clear on_demand_layer_focus"
        );
        assert_eq!(
            state.seat.get_keyboard().and_then(|kb| kb.current_focus()),
            Some(tile1_surface),
            "seat keyboard focus must return to tile1 after ToggleFullscreen"
        );
        assert!(
            client
                .toplevel_states
                .last()
                .expect("toplevel must have configure states")
                .contains(&(xdg_toplevel::State::Activated as u32)),
            "tile1 must regain Activated state after ToggleFullscreen"
        );

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ipc_state_snapshot_locks_session_gate_and_inject_touch_roundtrip() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_registry, wl_seat, wl_shm, wl_shm_pool,
            wl_surface, wl_touch,
        };
        use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
        use wayland_protocols::ext::session_lock::v1::client::{
            ext_session_lock_manager_v1, ext_session_lock_v1,
        };
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        use crate::ipc::{
            IpcCommand, IpcPayload, IpcRequest, IpcResponse, TouchAction, IPC_PROTOCOL_VERSION,
        };

        #[derive(Default)]
        struct TouchLockIpcClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            seat: Option<wl_seat::WlSeat>,
            touch: Option<wl_touch::WlTouch>,
            lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
            touch_downs: Vec<(i32, f64, f64)>,
            touch_ups: Vec<i32>,
            touch_frames: usize,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for TouchLockIpcClient {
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
                        "ext_session_lock_manager_v1" => {
                            state.lock_manager = Some(registry.bind(name, version.min(1), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for TouchLockIpcClient {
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

        impl Dispatch<wl_compositor::WlCompositor, ()> for TouchLockIpcClient {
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

        impl Dispatch<wl_shm::WlShm, ()> for TouchLockIpcClient {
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

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for TouchLockIpcClient {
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

        impl Dispatch<wl_buffer::WlBuffer, ()> for TouchLockIpcClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for TouchLockIpcClient {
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

        impl Dispatch<wl_seat::WlSeat, ()> for TouchLockIpcClient {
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
                    if caps.contains(wl_seat::Capability::Touch) && state.touch.is_none() {
                        state.touch = Some(seat.get_touch(qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_touch::WlTouch, ()> for TouchLockIpcClient {
            fn event(
                state: &mut Self,
                _proxy: &wl_touch::WlTouch,
                event: wl_touch::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                match event {
                    wl_touch::Event::Down { id, x, y, .. } => {
                        state.touch_downs.push((id, x, y));
                    }
                    wl_touch::Event::Up { id, .. } => {
                        state.touch_ups.push(id);
                    }
                    wl_touch::Event::Frame => {
                        state.touch_frames += 1;
                    }
                    _ => {}
                }
            }
        }

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for TouchLockIpcClient {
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

        impl Dispatch<xdg_surface::XdgSurface, ()> for TouchLockIpcClient {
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

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for TouchLockIpcClient {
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

        impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for TouchLockIpcClient {
            fn event(
                _state: &mut Self,
                _proxy: &ext_session_lock_manager_v1::ExtSessionLockManagerV1,
                _event: ext_session_lock_manager_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for TouchLockIpcClient {
            fn event(
                _state: &mut Self,
                _proxy: &ext_session_lock_v1::ExtSessionLockV1,
                _event: ext_session_lock_v1::Event,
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
            event_queue: &mut wayland_client::EventQueue<TouchLockIpcClient>,
            client: &mut TouchLockIpcClient,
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

        let dir = unique_temp_dir("ipc-snapshot-lock-touch");
        let sock_path = dir.join("ipc.sock");
        let ipc_server = IpcServer::bind(&sock_path).expect("failed to bind IpcServer");

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1200, 600, Some(ipc_server));
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert Wayland client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<TouchLockIpcClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = TouchLockIpcClient::default();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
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
        let shm = client.shm.clone().expect("wl_shm must be bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base must be bound");
        let lock_manager = client
            .lock_manager
            .clone()
            .expect("ext_session_lock_manager_v1 must be bound");
        assert!(client.touch.is_some(), "wl_touch must be bound from seat");

        let buf_w = 1200i32;
        let buf_h = 600i32;
        let stride = buf_w * 4;
        let buf_size = (stride * buf_h) as usize;
        let shm_path = dir.join("shm-touch.bin");
        let shm_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&shm_path)
            .expect("failed to create shm file");
        shm_file
            .set_len(buf_size as u64)
            .expect("failed to size shm file");
        let pool = shm.create_pool(shm_file.as_fd(), buf_size as i32, &qh, ());
        let buf = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());

        let win_surface = compositor.create_surface(&qh, ());
        let win_xdg = wm_base.get_xdg_surface(&win_surface, &qh, ());
        let win_toplevel = win_xdg.get_toplevel(&qh, ());
        win_toplevel.set_app_id("org.example.touch-ipc".to_string());
        win_surface.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        win_surface.attach(Some(&buf), 0, 0);
        win_surface.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        state.space.refresh();

        let tile1 = TileId(1);

        let mut ipc_client =
            UnixStream::connect(&sock_path).expect("failed to connect to IpcServer");
        ipc_client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("failed to set IPC read timeout");
        let mut ipc_reader =
            BufReader::new(ipc_client.try_clone().expect("failed to clone IPC stream"));

        let send_ipc = |stream: &mut UnixStream,
                        reader: &mut BufReader<UnixStream>,
                        state: &mut TychoCompositorState,
                        cmd: IpcCommand|
         -> IpcResponse {
            let line = serde_json::to_string(&IpcRequest {
                version: IPC_PROTOCOL_VERSION,
                command: cmd,
            })
            .expect("failed to serialize IPC request");
            writeln!(stream, "{line}").expect("failed to write IPC request");
            stream.flush().expect("failed to flush IPC request");
            for _ in 0..50 {
                state.poll_ipc();
                let mut resp_line = String::new();
                if reader.read_line(&mut resp_line).is_ok() && !resp_line.is_empty() {
                    return serde_json::from_str(resp_line.trim())
                        .expect("failed to parse IPC response");
                }
                thread::sleep(Duration::from_millis(2));
            }
            panic!("IPC response did not arrive");
        };

        // 1. Toggle caps_lock = true, num_lock = true in input_router and verify GetState.
        let _ = state.input_router.update_modifiers(ModifierState {
            caps_lock: true,
            num_lock: true,
            ..ModifierState::default()
        });
        let state_resp = send_ipc(
            &mut ipc_client,
            &mut ipc_reader,
            &mut state,
            IpcCommand::GetState,
        );
        match state_resp {
            IpcResponse::Ok {
                payload: IpcPayload::State(snapshot),
                ..
            } => {
                assert!(snapshot.caps_lock, "snapshot.caps_lock must be true");
                assert!(snapshot.num_lock, "snapshot.num_lock must be true");
                assert!(!snapshot.locked, "snapshot.locked must be false");
            }
            other => panic!("expected Ok(State), got {other:?}"),
        }

        // 2. InjectTouch Down + Frame + Up + Frame over mapped client surface, plus NaN rejection.
        let nan_resp = send_ipc(
            &mut ipc_client,
            &mut ipc_reader,
            &mut state,
            IpcCommand::InjectTouch {
                action: TouchAction::Down {
                    slot: 0,
                    x: f64::NAN,
                    y: 120.0,
                    time_msec: 1,
                },
            },
        );
        assert!(
            matches!(nan_resp, IpcResponse::Error { .. }),
            "non-finite InjectTouch must return Error, got {nan_resp:?}"
        );

        for action in [
            TouchAction::Down {
                slot: 0,
                x: 240.0,
                y: 180.0,
                time_msec: 10,
            },
            TouchAction::Frame,
            TouchAction::Up {
                slot: 0,
                time_msec: 20,
            },
            TouchAction::Frame,
        ] {
            let resp = send_ipc(
                &mut ipc_client,
                &mut ipc_reader,
                &mut state,
                IpcCommand::InjectTouch { action },
            );
            assert_eq!(
                resp,
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Ack,
                }
            );
        }

        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(
            client.touch_downs.len(),
            1,
            "client must receive 1 wl_touch.down event"
        );
        assert_eq!(client.touch_downs[0].0, 0);
        assert!((client.touch_downs[0].1 - 240.0).abs() < 0.01);
        assert!((client.touch_downs[0].2 - 180.0).abs() < 0.01);
        assert_eq!(client.touch_ups, vec![0]);
        assert!(
            client.touch_frames >= 2,
            "client must receive wl_touch.frame events, got {}",
            client.touch_frames
        );

        // 3. Lock session via ext_session_lock_manager_v1.lock(), verify GetState.locked == true
        //    and rejection of mutating IPC commands.
        let _lock = lock_manager.lock(&qh, ());
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(state.is_session_locked());

        let locked_state_resp = send_ipc(
            &mut ipc_client,
            &mut ipc_reader,
            &mut state,
            IpcCommand::GetState,
        );
        match locked_state_resp {
            IpcResponse::Ok {
                payload: IpcPayload::State(snapshot),
                ..
            } => {
                assert!(snapshot.locked, "snapshot.locked must be true while locked");
            }
            other => panic!("expected Ok(State) while locked, got {other:?}"),
        }

        for cmd in [
            IpcCommand::SwitchWorkspace { index: 2 },
            IpcCommand::FocusWindow { window_id: tile1.0 },
            IpcCommand::ExitSession,
        ] {
            let resp = send_ipc(&mut ipc_client, &mut ipc_reader, &mut state, cmd);
            assert!(
                matches!(
                    resp,
                    IpcResponse::Error { ref code, .. } if code == "session_locked"
                ),
                "mutating IPC command while locked must return session_locked error, got {resp:?}"
            );
        }
        assert!(
            state.running,
            "ExitSession while locked must not stop the compositor"
        );

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_dead_lock_surfaces_evicts_crashed_locker_and_requests_blackout_redraw() {
        use std::os::unix::net::UnixStream;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use wayland_client::protocol::{
            wl_callback, wl_compositor, wl_output, wl_registry, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, QueueHandle};
        use wayland_protocols::ext::session_lock::v1::client::{
            ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1,
        };

        #[derive(Default)]
        struct LockerClient {
            compositor: Option<wl_compositor::WlCompositor>,
            output: Option<wl_output::WlOutput>,
            lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for LockerClient {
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
                        "wl_output" => {
                            state.output = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        "ext_session_lock_manager_v1" => {
                            state.lock_manager = Some(registry.bind(name, version.min(1), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for LockerClient {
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

        impl Dispatch<wl_compositor::WlCompositor, ()> for LockerClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for LockerClient {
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

        impl Dispatch<wl_output::WlOutput, ()> for LockerClient {
            fn event(
                _state: &mut Self,
                _proxy: &wl_output::WlOutput,
                _event: wl_output::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for LockerClient {
            fn event(
                _state: &mut Self,
                _proxy: &ext_session_lock_manager_v1::ExtSessionLockManagerV1,
                _event: ext_session_lock_manager_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for LockerClient {
            fn event(
                _state: &mut Self,
                _proxy: &ext_session_lock_v1::ExtSessionLockV1,
                _event: ext_session_lock_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ()> for LockerClient {
            fn event(
                _state: &mut Self,
                lock_surface: &ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
                event: ext_session_lock_surface_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let ext_session_lock_surface_v1::Event::Configure { serial, .. } = event {
                    lock_surface.ack_configure(serial);
                }
            }
        }

        fn roundtrip(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            event_queue: &mut wayland_client::EventQueue<LockerClient>,
            client: &mut LockerClient,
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

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert locker client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<LockerClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = LockerClient::default();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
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
        let output = client.output.clone().expect("wl_output must be bound");
        let lock_manager = client
            .lock_manager
            .clone()
            .expect("ext_session_lock_manager_v1 must be bound");

        let lock = lock_manager.lock(&qh, ());
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(
            state.confirm_pending_session_lock(),
            "pending session lock should confirm"
        );
        let wl_surface = compositor.create_surface(&qh, ());
        let lock_surface = lock.get_lock_surface(&wl_surface, &output, &qh, ());
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let active_wl_surface = state
            .active_lock_surface()
            .expect("active lock surface should be present while locker is alive")
            .wl_surface()
            .clone();
        assert_eq!(
            state
                .seat
                .get_keyboard()
                .expect("seat keyboard")
                .current_focus()
                .as_ref(),
            Some(&active_wl_surface),
            "seat keyboard focus must point to the active lock surface"
        );

        // Drain dirty flag and confirm cleanup is a no-op while the locker is alive.
        let _ = state.take_needs_redraw();
        assert!(
            !state.cleanup_dead_lock_surfaces(),
            "cleanup_dead_lock_surfaces must return false while locker is alive"
        );
        assert!(
            !state.needs_redraw(),
            "cleanup_dead_lock_surfaces must not dirty needs_redraw while locker is alive"
        );

        // Crash / disconnect the locker client without unlocking.
        drop(lock_surface);
        drop(wl_surface);
        drop(lock);
        drop(lock_manager);
        drop(output);
        drop(compositor);
        drop(_registry);
        drop(client);
        drop(event_queue);
        drop(conn);

        for _ in 0..200 {
            display
                .dispatch_clients(&mut state)
                .expect("failed to dispatch Wayland server after locker disconnect");
            let _ = display.flush_clients();
            if state.active_lock_surface().is_none() {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(
            state.active_lock_surface().is_none(),
            "active_lock_surface must be None once locker client disconnects"
        );
        assert!(
            !state.lock_surfaces.is_empty(),
            "dead lock surface entry should still be stored prior to cleanup_dead_lock_surfaces"
        );

        assert!(
            state.cleanup_dead_lock_surfaces(),
            "cleanup_dead_lock_surfaces must return true when evicting dead lock surface"
        );
        assert!(
            !state.cleanup_dead_lock_surfaces(),
            "second cleanup_dead_lock_surfaces call must return false"
        );
        assert!(
            state.is_session_locked(),
            "session must remain locked (fail-closed) after locker crash"
        );
        assert!(
            state.active_lock_surface().is_none(),
            "active_lock_surface must remain None after eviction"
        );
        assert!(
            state.needs_redraw(),
            "cleanup_dead_lock_surfaces must request a blackout redraw"
        );
        assert!(
            state
                .seat
                .get_keyboard()
                .expect("seat keyboard")
                .current_focus()
                .is_none(),
            "seat keyboard focus must be None after dead lock surface eviction"
        );
        assert!(
            state
                .seat
                .get_pointer()
                .expect("seat pointer")
                .current_focus()
                .is_none(),
            "seat pointer focus must be None after dead lock surface eviction"
        );
    }

    #[test]
    fn init_headless_compositor_populates_ipc_wayland_display() {
        use std::thread;

        use crate::ipc::{
            send_ipc_request, IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION,
        };

        let _guard = TEST_ENV_LOCK.lock().expect("env mutex poisoned");
        let dir = unique_temp_dir("headless-wayland-display");
        let prev_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);

        let ipc_path = dir.join("tycho-compositor.sock");
        let init_result = init_headless_compositor(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            ipc_path.clone(),
        );

        match prev_runtime_dir {
            Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }

        let mut bootstrap = init_result.expect("init_headless_compositor should succeed");
        assert_eq!(
            bootstrap.state.wayland_display(),
            Some(bootstrap.wayland_socket_name.as_str())
        );

        let req_path = ipc_path.clone();
        let client = thread::spawn(move || {
            send_ipc_request(
                &req_path,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::GetState,
                },
            )
        });

        while !client.is_finished() {
            bootstrap.state.poll_ipc();
            thread::sleep(Duration::from_millis(2));
        }

        let resp = client
            .join()
            .expect("client thread panicked")
            .expect("GetState IPC request failed");
        match resp {
            IpcResponse::Ok {
                version,
                payload: IpcPayload::State(snapshot),
            } => {
                assert_eq!(version, IPC_PROTOCOL_VERSION);
                assert_eq!(
                    snapshot.wayland_display,
                    Some(bootstrap.wayland_socket_name.clone())
                );
            }
            other => panic!("expected Ok(State), got {other:?}"),
        }

        drop(bootstrap);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compositor_ipc_vrr_and_tearing_toggle_syncs_state_and_requests_redraw() {
        use std::thread;

        use crate::ipc::{
            send_ipc_request, IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION,
        };

        let dir = unique_temp_dir("ipc-vrr-tearing-toggle");
        let ipc_path = dir.join("tycho-compositor.sock");
        let mut bootstrap = init_headless_compositor(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            ipc_path.clone(),
        )
        .expect("headless compositor init failed");

        let _ = bootstrap.state.take_needs_redraw();
        assert!(!bootstrap.state.needs_redraw());
        assert_eq!(
            bootstrap.state.output_display_state().vrr_mode,
            VrrMode::Off
        );
        assert!(!bootstrap.state.output_display_state().allow_tearing);

        let req_path = ipc_path.clone();
        let client = thread::spawn(move || {
            let vrr_resp = send_ipc_request(
                &req_path,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::SetOutputVrr {
                        output: None,
                        mode: VrrMode::On,
                    },
                },
            )?;
            let tear_resp = send_ipc_request(
                &req_path,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::SetOutputTearing {
                        output: None,
                        allow_tearing: true,
                    },
                },
            )?;
            let outputs_resp = send_ipc_request(
                &req_path,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::GetOutputs,
                },
            )?;
            Ok::<_, IpcError>((vrr_resp, tear_resp, outputs_resp))
        });

        while !client.is_finished() {
            bootstrap.state.poll_ipc();
            thread::sleep(Duration::from_millis(2));
        }

        let (vrr_resp, tear_resp, outputs_resp) = client
            .join()
            .expect("client thread panicked")
            .expect("IPC VRR/tearing requests failed");

        assert!(matches!(
            vrr_resp,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            }
        ));
        assert!(matches!(
            tear_resp,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Ack,
            }
        ));
        assert_eq!(bootstrap.state.output_display_state().vrr_mode, VrrMode::On);
        assert!(bootstrap.state.output_display_state().allow_tearing);
        assert!(
            bootstrap.state.needs_redraw(),
            "IPC VRR/tearing toggle must request redraw"
        );

        match outputs_resp {
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Outputs(outputs),
            } => {
                assert_eq!(outputs.len(), 1);
                assert_eq!(outputs[0].vrr_mode, VrrMode::On);
                assert!(outputs[0].allow_tearing);
            }
            other => panic!("expected Ok(Outputs), got {other:?}"),
        }

        drop(bootstrap);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn poll_ipc_broadcasts_outputs_changed_when_tearing_active_transitions() {
        use std::io::{BufRead, BufReader, ErrorKind, Write};
        use std::os::unix::net::UnixStream;
        use std::thread;

        use wayland_client::protocol::{wl_compositor, wl_registry, wl_surface};
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
        use wayland_protocols::wp::tearing_control::v1::client::{
            wp_tearing_control_manager_v1, wp_tearing_control_v1,
        };
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        use crate::ipc::{
            send_ipc_request, IpcCommand, IpcEvent, IpcPayload, IpcRequest, IpcResponse, IpcServer,
            IPC_PROTOCOL_VERSION,
        };

        #[derive(Default)]
        struct TearingIpcClient {
            compositor: Option<wl_compositor::WlCompositor>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            tearing_manager: Option<wp_tearing_control_manager_v1::WpTearingControlManagerV1>,
            last_configure_serial: Option<u32>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for TearingIpcClient {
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
                            state.compositor =
                                Some(registry.bind::<wl_compositor::WlCompositor, _, _>(
                                    name,
                                    version.min(6),
                                    qh,
                                    (),
                                ));
                        }
                        "xdg_wm_base" => {
                            state.wm_base = Some(registry.bind::<xdg_wm_base::XdgWmBase, _, _>(
                                name,
                                version.min(5),
                                qh,
                                (),
                            ));
                        }
                        "wp_tearing_control_manager_v1" => {
                            state.tearing_manager = Some(
                                registry.bind::<wp_tearing_control_manager_v1::WpTearingControlManagerV1, _, _>(
                                    name,
                                    version.min(1),
                                    qh,
                                    (),
                                ),
                            );
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for TearingIpcClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for TearingIpcClient {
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

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for TearingIpcClient {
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

        impl Dispatch<xdg_surface::XdgSurface, ()> for TearingIpcClient {
            fn event(
                state: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    state.last_configure_serial = Some(serial);
                    xdg_surface.ack_configure(serial);
                }
            }
        }

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for TearingIpcClient {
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

        impl Dispatch<wp_tearing_control_manager_v1::WpTearingControlManagerV1, ()> for TearingIpcClient {
            fn event(
                _state: &mut Self,
                _proxy: &wp_tearing_control_manager_v1::WpTearingControlManagerV1,
                _event: wp_tearing_control_manager_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wp_tearing_control_v1::WpTearingControlV1, ()> for TearingIpcClient {
            fn event(
                _state: &mut Self,
                _proxy: &wp_tearing_control_v1::WpTearingControlV1,
                _event: wp_tearing_control_v1::Event,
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
            event_queue: &mut EventQueue<TearingIpcClient>,
            client: &mut TearingIpcClient,
        ) {
            conn.flush().expect("client flush failed");
            for _ in 0..8 {
                display
                    .dispatch_clients(state)
                    .expect("server dispatch failed");
                display.flush_clients().expect("server flush failed");
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                event_queue
                    .dispatch_pending(client)
                    .expect("client dispatch_pending failed");
                conn.flush().expect("client flush failed");
            }
        }

        fn query_outputs_tearing_active(
            state: &mut TychoCompositorState,
            ipc_path: &std::path::Path,
        ) -> bool {
            let req_path = ipc_path.to_path_buf();
            let handle = thread::spawn(move || {
                send_ipc_request(
                    &req_path,
                    &IpcRequest {
                        version: IPC_PROTOCOL_VERSION,
                        command: IpcCommand::GetOutputs,
                    },
                )
            });
            while !handle.is_finished() {
                state.poll_ipc();
                thread::sleep(Duration::from_millis(2));
            }
            match handle
                .join()
                .expect("GetOutputs thread panicked")
                .expect("GetOutputs IPC failed")
            {
                IpcResponse::Ok {
                    version: IPC_PROTOCOL_VERSION,
                    payload: IpcPayload::Outputs(outputs),
                } => {
                    assert_eq!(outputs.len(), 1);
                    outputs[0].tearing_active
                }
                other => panic!("expected Ok(Outputs), got {other:?}"),
            }
        }

        let dir = unique_temp_dir("poll-ipc-tearing-active");
        let ipc_path = dir.join("tycho-compositor.sock");
        let ipc_server = IpcServer::bind(&ipc_path).expect("failed to bind IpcServer");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut dh = display.handle();
        let mut state = TychoCompositorState::new(
            dh.clone(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            Some(ipc_server),
        );
        state.set_output_display_policy(Some("DP-1".to_string()), VrrMode::Off, true);
        state.update_output_hardware_caps("DP-1", VrrSupportState::Supported, false, true);

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create Wayland UnixStream pair");
        dh.insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert Wayland client");

        let conn = Connection::from_socket(client_stream).expect("failed to connect client");
        let mut event_queue: EventQueue<TearingIpcClient> = conn.new_event_queue();
        let qh = event_queue.handle();
        let mut client = TearingIpcClient::default();

        let _registry = conn.display().get_registry(&qh, ());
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
        let tearing_manager = client
            .tearing_manager
            .clone()
            .expect("wp_tearing_control_manager_v1 must be bound");

        let wl_surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&wl_surface, &qh, ());
        let _toplevel = xdg_surface.get_toplevel(&qh, ());
        wl_surface.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(client.last_configure_serial.is_some());
        wl_surface.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let focused = state
            .workspaces
            .focused_window()
            .expect("mapped toplevel must be focused");
        state
            .workspaces
            .set_fullscreen(focused, true)
            .expect("focused toplevel must enter fullscreen");

        let tearing_control = tearing_manager.get_tearing_control(&wl_surface, &qh, ());
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        // Subscribe an IPC event client after initial setup so only transitions below arrive.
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

        let _ = state.take_needs_redraw();
        assert!(!query_outputs_tearing_active(&mut state, &ipc_path));

        // Transition false -> true via wp_tearing_control_v1 PresentationHint::Async.
        tearing_control.set_presentation_hint(wp_tearing_control_v1::PresentationHint::Async);
        wl_surface.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        state.poll_ipc();
        assert!(
            state.needs_redraw(),
            "tearing_active transition must request redraw"
        );

        let mut event_line = String::new();
        sub_reader
            .read_line(&mut event_line)
            .expect("expected OutputsChanged event on tearing_active -> true");
        let event: IpcEvent =
            serde_json::from_str(&event_line).expect("failed to decode OutputsChanged event");
        assert_eq!(event, IpcEvent::OutputsChanged);
        assert!(query_outputs_tearing_active(&mut state, &ipc_path));

        // Steady-state poll_ipc with unchanged tearing_active must not emit a spurious event.
        let _ = state.take_needs_redraw();
        state.poll_ipc();
        assert!(
            !state.needs_redraw(),
            "steady-state poll_ipc must not request redraw"
        );
        sub_reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(50)))
            .expect("failed to set short read timeout");
        let mut spurious_line = String::new();
        let read_err = sub_reader
            .read_line(&mut spurious_line)
            .expect_err("steady-state poll_ipc must not queue a spurious event");
        assert!(
            matches!(read_err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
            "expected timeout/would-block on idle subscriber, got {read_err:?}"
        );

        // Transition true -> false via wp_tearing_control_v1 PresentationHint::Vsync.
        sub_reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("failed to restore read timeout");
        tearing_control.set_presentation_hint(wp_tearing_control_v1::PresentationHint::Vsync);
        wl_surface.commit();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        state.poll_ipc();
        assert!(
            state.needs_redraw(),
            "tearing_active transition back to false must request redraw"
        );

        let mut second_event_line = String::new();
        sub_reader
            .read_line(&mut second_event_line)
            .expect("expected OutputsChanged event on tearing_active -> false");
        let second_event: IpcEvent = serde_json::from_str(&second_event_line)
            .expect("failed to decode second OutputsChanged event");
        assert_eq!(second_event, IpcEvent::OutputsChanged);
        assert!(!query_outputs_tearing_active(&mut state, &ipc_path));

        drop(sub_reader);
        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pointer_axis_frame_delivers_wl_pointer_axis_and_v120_to_client() {
        use std::io::Write as _;
        use std::os::fd::AsFd;

        use wayland_client::protocol::{
            wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
            wl_surface,
        };
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        #[derive(Default)]
        struct AxisTestClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            seat: Option<wl_seat::WlSeat>,
            pointer: Option<wl_pointer::WlPointer>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            configured: bool,
            entered: bool,
            axis_sources: Vec<wl_pointer::AxisSource>,
            axes: Vec<(wl_pointer::Axis, f64)>,
            axis_v120s: Vec<(wl_pointer::Axis, i32)>,
            axis_stops: Vec<wl_pointer::Axis>,
            frames: usize,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for AxisTestClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                        "wl_seat" => {
                            state.seat = Some(registry.bind(name, version.min(8), qh, ()));
                        }
                        "xdg_wm_base" => {
                            state.wm_base = Some(registry.bind(name, version.min(2), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for AxisTestClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_surface::WlSurface, ()> for AxisTestClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm::WlShm, ()> for AxisTestClient {
            fn event(
                _: &mut Self,
                _: &wl_shm::WlShm,
                _: wl_shm::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for AxisTestClient {
            fn event(
                _: &mut Self,
                _: &wl_shm_pool::WlShmPool,
                _: wl_shm_pool::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_buffer::WlBuffer, ()> for AxisTestClient {
            fn event(
                _: &mut Self,
                _: &wl_buffer::WlBuffer,
                _: wl_buffer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_seat::WlSeat, ()> for AxisTestClient {
            fn event(
                state: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _: &(),
                _: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: WEnum::Value(caps),
                } = event
                {
                    if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                        state.pointer = Some(seat.get_pointer(qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_pointer::WlPointer, ()> for AxisTestClient {
            fn event(
                state: &mut Self,
                _: &wl_pointer::WlPointer,
                event: wl_pointer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    wl_pointer::Event::Enter { .. } => state.entered = true,
                    wl_pointer::Event::AxisSource {
                        axis_source: WEnum::Value(source),
                    } => state.axis_sources.push(source),
                    wl_pointer::Event::Axis {
                        axis: WEnum::Value(axis),
                        value,
                        ..
                    } => state.axes.push((axis, value)),
                    wl_pointer::Event::AxisValue120 {
                        axis: WEnum::Value(axis),
                        value120,
                    } => state.axis_v120s.push((axis, value120)),
                    wl_pointer::Event::AxisStop {
                        axis: WEnum::Value(axis),
                        ..
                    } => state.axis_stops.push(axis),
                    wl_pointer::Event::Frame => state.frames += 1,
                    _ => {}
                }
            }
        }

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for AxisTestClient {
            fn event(
                _: &mut Self,
                wm_base: &xdg_wm_base::XdgWmBase,
                event: xdg_wm_base::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_wm_base::Event::Ping { serial } = event {
                    wm_base.pong(serial);
                }
            }
        }

        impl Dispatch<xdg_surface::XdgSurface, ()> for AxisTestClient {
            fn event(
                state: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    state.configured = true;
                    xdg_surface.ack_configure(serial);
                }
            }
        }

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for AxisTestClient {
            fn event(
                _: &mut Self,
                _: &xdg_toplevel::XdgToplevel,
                _: xdg_toplevel::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        fn pump(
            bootstrap: &mut HeadlessBootstrap,
            conn: &Connection,
            event_queue: &mut EventQueue<AxisTestClient>,
            client: &mut AxisTestClient,
        ) {
            conn.flush().expect("client flush failed");
            for _ in 0..10 {
                bootstrap
                    .event_loop
                    .dispatch(Some(Duration::from_millis(2)), &mut bootstrap.state)
                    .expect("event_loop dispatch failed");
                bootstrap.state.space.refresh();
                let _ = bootstrap.state.display_handle.flush_clients();
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                event_queue
                    .dispatch_pending(client)
                    .expect("client dispatch_pending failed");
                conn.flush().expect("client flush failed");
            }
        }

        let _guard = TEST_ENV_LOCK.lock().expect("env mutex poisoned");
        let dir = unique_temp_dir("pointer-axis-frame");
        let prev_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);

        let ipc_path = dir.join("tycho-compositor.sock");
        let init_result =
            init_headless_compositor(DEFAULT_OUTPUT_WIDTH, DEFAULT_OUTPUT_HEIGHT, ipc_path);

        match prev_runtime_dir {
            Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }

        let mut bootstrap = init_result.expect("init_headless_compositor should succeed");
        let stream = UnixStream::connect(dir.join(&bootstrap.wayland_socket_name))
            .expect("failed to connect to headless Wayland socket");
        stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let conn = Connection::from_socket(stream).expect("failed to construct Connection");
        let mut event_queue: EventQueue<AxisTestClient> = conn.new_event_queue();
        let qh = event_queue.handle();
        let mut client = AxisTestClient::default();

        let _registry = conn.display().get_registry(&qh, ());
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        let compositor = client.compositor.clone().expect("wl_compositor bound");
        let shm = client.shm.clone().expect("wl_shm bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base bound");
        assert!(client.pointer.is_some(), "wl_pointer must be bound");

        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let _toplevel = xdg_surface.get_toplevel(&qh, ());
        surface.commit();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert!(client.configured, "xdg_surface must be configured");

        let shm_path = dir.join("axis-test.shm");
        let mut shm_file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&shm_path)
            .expect("failed to open shm file");
        let width = 64i32;
        let height = 64i32;
        let stride = width * 4;
        shm_file
            .write_all(&vec![0xFFu8; (stride * height) as usize])
            .expect("failed to write shm pixels");
        let pool = shm.create_pool(shm_file.as_fd(), stride * height, &qh, ());
        let buffer =
            pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        bootstrap
            .state
            .handle_pointer_motion_logical((32.0, 32.0), 10);
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert!(client.entered, "pointer must enter mapped surface");

        let frames_before = client.frames;
        let wheel_frame = AxisFrame::new(20)
            .source(AxisSource::Wheel)
            .value(Axis::Vertical, 15.0)
            .v120(Axis::Vertical, 120);
        bootstrap.state.handle_pointer_axis_frame(wheel_frame);

        let stop_frame = AxisFrame::new(30)
            .source(AxisSource::Finger)
            .stop(Axis::Vertical);
        bootstrap.state.handle_pointer_axis_frame(stop_frame);
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        assert!(
            client.axis_sources.contains(&wl_pointer::AxisSource::Wheel),
            "expected Wheel AxisSource, got {:?}",
            client.axis_sources
        );
        assert!(
            client
                .axis_sources
                .contains(&wl_pointer::AxisSource::Finger),
            "expected Finger AxisSource, got {:?}",
            client.axis_sources
        );
        assert!(
            client
                .axes
                .iter()
                .any(|(axis, val)| *axis == wl_pointer::Axis::VerticalScroll
                    && (*val - 15.0).abs() < f64::EPSILON),
            "expected vertical Axis value 15.0, got {:?}",
            client.axes
        );
        assert!(
            client
                .axis_v120s
                .contains(&(wl_pointer::Axis::VerticalScroll, 120)),
            "expected vertical AxisValue120 120, got {:?}",
            client.axis_v120s
        );
        assert!(
            client
                .axis_stops
                .contains(&wl_pointer::Axis::VerticalScroll),
            "expected vertical AxisStop, got {:?}",
            client.axis_stops
        );
        assert!(
            client.frames >= frames_before + 2,
            "expected at least 2 wl_pointer::Frame events, got {} (before: {frames_before})",
            client.frames
        );

        drop(buffer);
        drop(pool);
        drop(bootstrap);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cursor_image_handler_tracks_named_hidden_and_dead_surface_fallback() {
        use std::io::Write as _;
        use std::os::fd::AsFd;

        use smithay::input::pointer::{CursorIcon, CursorImageSurfaceData};
        use wayland_client::protocol::{
            wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
            wl_surface,
        };
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        #[derive(Default)]
        struct CursorTestClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            seat: Option<wl_seat::WlSeat>,
            pointer: Option<wl_pointer::WlPointer>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            configured: bool,
            enter_serial: Option<u32>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for CursorTestClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                        "wl_seat" => {
                            state.seat = Some(registry.bind(name, version.min(8), qh, ()));
                        }
                        "xdg_wm_base" => {
                            state.wm_base = Some(registry.bind(name, version.min(2), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for CursorTestClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_surface::WlSurface, ()> for CursorTestClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm::WlShm, ()> for CursorTestClient {
            fn event(
                _: &mut Self,
                _: &wl_shm::WlShm,
                _: wl_shm::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for CursorTestClient {
            fn event(
                _: &mut Self,
                _: &wl_shm_pool::WlShmPool,
                _: wl_shm_pool::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_buffer::WlBuffer, ()> for CursorTestClient {
            fn event(
                _: &mut Self,
                _: &wl_buffer::WlBuffer,
                _: wl_buffer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_seat::WlSeat, ()> for CursorTestClient {
            fn event(
                state: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _: &(),
                _: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: WEnum::Value(caps),
                } = event
                {
                    if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                        state.pointer = Some(seat.get_pointer(qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_pointer::WlPointer, ()> for CursorTestClient {
            fn event(
                state: &mut Self,
                _: &wl_pointer::WlPointer,
                event: wl_pointer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_pointer::Event::Enter { serial, .. } = event {
                    state.enter_serial = Some(serial);
                }
            }
        }

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for CursorTestClient {
            fn event(
                _: &mut Self,
                wm_base: &xdg_wm_base::XdgWmBase,
                event: xdg_wm_base::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_wm_base::Event::Ping { serial } = event {
                    wm_base.pong(serial);
                }
            }
        }

        impl Dispatch<xdg_surface::XdgSurface, ()> for CursorTestClient {
            fn event(
                state: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    state.configured = true;
                    xdg_surface.ack_configure(serial);
                }
            }
        }

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for CursorTestClient {
            fn event(
                _: &mut Self,
                _: &xdg_toplevel::XdgToplevel,
                _: xdg_toplevel::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        fn pump(
            bootstrap: &mut HeadlessBootstrap,
            conn: &Connection,
            event_queue: &mut EventQueue<CursorTestClient>,
            client: &mut CursorTestClient,
        ) {
            conn.flush().expect("client flush failed");
            for _ in 0..10 {
                bootstrap
                    .event_loop
                    .dispatch(Some(Duration::from_millis(2)), &mut bootstrap.state)
                    .expect("event_loop dispatch failed");
                bootstrap.state.space.refresh();
                let _ = bootstrap.state.display_handle.flush_clients();
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                event_queue
                    .dispatch_pending(client)
                    .expect("client dispatch_pending failed");
                conn.flush().expect("client flush failed");
            }
        }

        let _guard = TEST_ENV_LOCK.lock().expect("env mutex poisoned");
        let dir = unique_temp_dir("cursor-image-handler");
        let prev_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);

        let ipc_path = dir.join("tycho-compositor.sock");
        let init_result =
            init_headless_compositor(DEFAULT_OUTPUT_WIDTH, DEFAULT_OUTPUT_HEIGHT, ipc_path);

        match prev_runtime_dir {
            Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }

        let mut bootstrap = init_result.expect("init_headless_compositor should succeed");
        assert_eq!(
            bootstrap.state.cursor_status(),
            CursorImageStatus::default_named()
        );

        let stream = UnixStream::connect(dir.join(&bootstrap.wayland_socket_name))
            .expect("failed to connect to headless Wayland socket");
        stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let conn = Connection::from_socket(stream).expect("failed to construct Connection");
        let mut event_queue: EventQueue<CursorTestClient> = conn.new_event_queue();
        let qh = event_queue.handle();
        let mut client = CursorTestClient::default();

        let _registry = conn.display().get_registry(&qh, ());
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        let compositor = client.compositor.clone().expect("wl_compositor bound");
        let shm = client.shm.clone().expect("wl_shm bound");
        let pointer = client.pointer.clone().expect("wl_pointer bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base bound");

        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let _toplevel = xdg_surface.get_toplevel(&qh, ());
        surface.commit();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert!(client.configured, "xdg_surface must be configured");

        let shm_path = dir.join("cursor-test.shm");
        let mut shm_file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&shm_path)
            .expect("failed to open shm file");
        let width = 64i32;
        let height = 64i32;
        let stride = width * 4;
        shm_file
            .write_all(&vec![0xFFu8; (stride * height) as usize])
            .expect("failed to write shm pixels");
        let pool = shm.create_pool(shm_file.as_fd(), stride * height, &qh, ());
        let main_buf =
            pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&main_buf), 0, 0);
        surface.commit();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        bootstrap
            .state
            .handle_pointer_motion_logical((32.0, 32.0), 10);
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        let enter_serial = client
            .enter_serial
            .expect("pointer must enter surface with a serial");

        // 1. Hidden cursor via wl_pointer.set_cursor(serial, None, 0, 0).
        let _ = bootstrap.state.take_needs_redraw();
        pointer.set_cursor(enter_serial, None, 0, 0);
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert_eq!(bootstrap.state.cursor_status(), CursorImageStatus::Hidden);
        assert!(
            bootstrap.state.needs_redraw(),
            "Hidden cursor update must request redraw"
        );

        // 2. Named cursor status.
        let _ = bootstrap.state.take_needs_redraw();
        bootstrap
            .state
            .set_cursor_status(CursorImageStatus::Named(CursorIcon::Pointer));
        assert_eq!(
            bootstrap.state.cursor_status(),
            CursorImageStatus::Named(CursorIcon::Pointer)
        );
        assert!(
            bootstrap.state.needs_redraw(),
            "Named cursor update must request redraw"
        );

        // 3. Client wl_surface cursor with hotspot (4, 2).
        let cursor_surface = compositor.create_surface(&qh, ());
        let cursor_buf = pool.create_buffer(0, 16, 16, 16 * 4, wl_shm::Format::Argb8888, &qh, ());
        cursor_surface.attach(Some(&cursor_buf), 0, 0);
        cursor_surface.commit();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        let _ = bootstrap.state.take_needs_redraw();
        pointer.set_cursor(enter_serial, Some(&cursor_surface), 4, 2);
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert!(
            bootstrap.state.needs_redraw(),
            "Surface cursor update must request redraw"
        );
        match bootstrap.state.cursor_status() {
            CursorImageStatus::Surface(server_cursor_surface) => {
                let hotspot = with_states(&server_cursor_surface, |states| {
                    states
                        .data_map
                        .get::<CursorImageSurfaceData>()
                        .and_then(|data| data.lock().ok())
                        .map(|attrs| attrs.hotspot)
                })
                .expect("CursorImageSurfaceData must be populated on cursor surface");
                assert_eq!(hotspot, Point::from((4, 2)));
            }
            other => panic!("expected CursorImageStatus::Surface, got {other:?}"),
        }

        // 4. Destroy the client cursor wl_surface -> automatic fallback to default_named().
        cursor_surface.destroy();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert_eq!(
            bootstrap.state.cursor_status(),
            CursorImageStatus::default_named(),
            "dead client cursor surface must automatically fall back to default_named()"
        );
        assert_eq!(
            bootstrap.state.refresh_cursor_status(),
            CursorImageStatus::default_named()
        );

        drop(cursor_buf);
        drop(main_buf);
        drop(pool);
        drop(bootstrap);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keyboard_focus_move_to_workspace_and_close_toplevel_roundtrip() {
        use smithay::input::keyboard::keysyms;
        use wayland_client::protocol::{wl_compositor, wl_registry, wl_surface};
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        #[derive(Default)]
        struct TwoToplevelClient {
            compositor: Option<wl_compositor::WlCompositor>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            configured_count: usize,
            closed_windows: Vec<u32>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for TwoToplevelClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                            state.compositor = Some(registry.bind(name, version.min(6), qh, ()));
                        }
                        "xdg_wm_base" => {
                            state.wm_base = Some(registry.bind(name, version.min(5), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for TwoToplevelClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_surface::WlSurface, ()> for TwoToplevelClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for TwoToplevelClient {
            fn event(
                _: &mut Self,
                wm_base: &xdg_wm_base::XdgWmBase,
                event: xdg_wm_base::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_wm_base::Event::Ping { serial } = event {
                    wm_base.pong(serial);
                }
            }
        }

        impl Dispatch<xdg_surface::XdgSurface, u32> for TwoToplevelClient {
            fn event(
                state: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _: &u32,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    xdg_surface.ack_configure(serial);
                    state.configured_count += 1;
                }
            }
        }

        impl Dispatch<xdg_toplevel::XdgToplevel, u32> for TwoToplevelClient {
            fn event(
                state: &mut Self,
                _: &xdg_toplevel::XdgToplevel,
                event: xdg_toplevel::Event,
                tag: &u32,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_toplevel::Event::Close = event {
                    state.closed_windows.push(*tag);
                }
            }
        }

        let pump = |bootstrap: &mut HeadlessBootstrap,
                    conn: &Connection,
                    eq: &mut EventQueue<TwoToplevelClient>,
                    client: &mut TwoToplevelClient| {
            for _ in 0..8 {
                let _ = conn.flush();
                let _ = bootstrap
                    .event_loop
                    .dispatch(Some(Duration::from_millis(5)), &mut bootstrap.state);
                let _ = bootstrap.state.display_handle.flush_clients();
                if let Some(guard) = eq.prepare_read() {
                    let _ = guard.read();
                }
                let _ = eq.dispatch_pending(client);
            }
        };

        let _env_guard = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = unique_temp_dir("keyboard-wm-roundtrip");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        let prev_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);

        let ipc_path = dir.join("tycho-compositor.sock");
        let init_result =
            init_headless_compositor(DEFAULT_OUTPUT_WIDTH, DEFAULT_OUTPUT_HEIGHT, ipc_path);

        match prev_runtime_dir {
            Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }

        let mut bootstrap = init_result.expect("init_headless_compositor should succeed");

        let stream = UnixStream::connect(dir.join(&bootstrap.wayland_socket_name))
            .expect("failed to connect to headless Wayland socket");
        stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let conn = Connection::from_socket(stream).expect("failed to construct Connection");
        let mut event_queue: EventQueue<TwoToplevelClient> = conn.new_event_queue();
        let qh = event_queue.handle();
        let mut client = TwoToplevelClient::default();

        let _registry = conn.display().get_registry(&qh, ());
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        let compositor = client.compositor.clone().expect("wl_compositor bound");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base bound");

        // Map first toplevel (lands on the left, TileId(1)).
        let s1 = compositor.create_surface(&qh, ());
        let xdg1 = wm_base.get_xdg_surface(&s1, &qh, 1);
        let top1 = xdg1.get_toplevel(&qh, 1);
        s1.commit();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        // Map second toplevel (lands to the right of TileId(1), TileId(2), focused).
        let s2 = compositor.create_surface(&qh, ());
        let xdg2 = wm_base.get_xdg_surface(&s2, &qh, 2);
        let top2 = xdg2.get_toplevel(&qh, 2);
        s2.commit();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);

        assert_eq!(bootstrap.state.workspaces.focused_window(), Some(TileId(2)));

        let meta = ModifierState {
            logo: true,
            ..ModifierState::default()
        };
        let meta_shift = ModifierState {
            logo: true,
            shift: true,
            ..ModifierState::default()
        };

        // Cycle focus with Meta+Tab -> TileId(1).
        bootstrap
            .state
            .handle_key_event(Keysym::new(keysyms::KEY_Tab), true, meta);
        assert_eq!(bootstrap.state.workspaces.focused_window(), Some(TileId(1)));

        // Directional focus right with Meta+L -> TileId(2), then left with Meta+H -> TileId(1).
        bootstrap
            .state
            .handle_key_event(Keysym::new(keysyms::KEY_l), true, meta);
        assert_eq!(bootstrap.state.workspaces.focused_window(), Some(TileId(2)));
        bootstrap
            .state
            .handle_key_event(Keysym::new(keysyms::KEY_h), true, meta);
        assert_eq!(bootstrap.state.workspaces.focused_window(), Some(TileId(1)));

        // Trigger Meta+Q (CloseFocused) -> client receives xdg_toplevel::Event::Close for window 1.
        bootstrap
            .state
            .handle_key_event(Keysym::new(keysyms::KEY_q), true, meta);
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert_eq!(
            client.closed_windows,
            vec![1],
            "focused xdg_toplevel must receive Close event on Meta+Q"
        );

        // Client honors Close by destroying window 1; focus falls back to TileId(2).
        top1.destroy();
        xdg1.destroy();
        s1.destroy();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert_eq!(bootstrap.state.workspaces.focused_window(), Some(TileId(2)));

        // Move remaining window (TileId(2)) to workspace 2 via Meta+Shift+2 (KEY_at with raw KEY_2).
        bootstrap.state.handle_key_event_with_raw(
            Keysym::new(keysyms::KEY_at),
            Some(Keysym::new(keysyms::KEY_2)),
            true,
            meta_shift,
        );
        assert_eq!(bootstrap.state.workspaces.active_workspace(), 1);
        assert_eq!(
            bootstrap.state.workspaces.window_workspace(TileId(2)),
            Some(2)
        );
        assert_eq!(bootstrap.state.workspaces.focused_window(), None);

        top2.destroy();
        xdg2.destroy();
        s2.destroy();
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        drop(bootstrap);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reload_input_config_ipc_updates_wl_keyboard_repeat_info_live() {
        use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};

        use crate::ipc::{
            send_ipc_request, IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION,
        };

        #[derive(Default)]
        struct RepeatInfoClient {
            seat: Option<wl_seat::WlSeat>,
            keyboard: Option<wl_keyboard::WlKeyboard>,
            repeat_infos: Vec<(i32, i32)>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for RepeatInfoClient {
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
                    if interface == "wl_seat" {
                        let bound_ver = version.min(7);
                        assert!(
                            bound_ver >= 4,
                            "wl_seat version must be >= 4 for wl_keyboard::repeat_info"
                        );
                        state.seat = Some(registry.bind(name, bound_ver, qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_seat::WlSeat, ()> for RepeatInfoClient {
            fn event(
                state: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _data: &(),
                _conn: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: wayland_client::WEnum::Value(caps),
                } = event
                {
                    if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                        state.keyboard = Some(seat.get_keyboard(qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_keyboard::WlKeyboard, ()> for RepeatInfoClient {
            fn event(
                state: &mut Self,
                _proxy: &wl_keyboard::WlKeyboard,
                event: wl_keyboard::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let wl_keyboard::Event::RepeatInfo { rate, delay } = event {
                    state.repeat_infos.push((rate, delay));
                }
            }
        }

        let pump = |bootstrap: &mut HeadlessBootstrap,
                    conn: &Connection,
                    eq: &mut EventQueue<RepeatInfoClient>,
                    client: &mut RepeatInfoClient| {
            for _ in 0..8 {
                let _ = conn.flush();
                let _ = bootstrap
                    .event_loop
                    .dispatch(Some(Duration::from_millis(5)), &mut bootstrap.state);
                bootstrap.state.poll_ipc();
                let _ = bootstrap.state.display_handle.flush_clients();
                if let Some(guard) = eq.prepare_read() {
                    let _ = guard.read();
                }
                let _ = eq.dispatch_pending(client);
            }
        };

        let send_and_poll =
            |bootstrap: &mut HeadlessBootstrap, ipc_path: &PathBuf, cmd: IpcCommand| {
                let path_clone = ipc_path.clone();
                let handle = std::thread::spawn(move || {
                    send_ipc_request(
                        &path_clone,
                        &IpcRequest {
                            version: IPC_PROTOCOL_VERSION,
                            command: cmd,
                        },
                    )
                });
                for _ in 0..50 {
                    bootstrap.state.poll_ipc();
                    if handle.is_finished() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                handle
                    .join()
                    .expect("IPC client thread must not panic")
                    .expect("IPC request must succeed at transport layer")
            };

        let _env_guard = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = unique_temp_dir("reload-input-config-ipc");
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        let prev_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);

        let ipc_path = dir.join("tycho-compositor.sock");
        let init_result = init_headless_compositor(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            ipc_path.clone(),
        );

        match prev_runtime_dir {
            Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }

        let mut bootstrap = init_result.expect("init_headless_compositor should succeed");

        let stream = UnixStream::connect(dir.join(&bootstrap.wayland_socket_name))
            .expect("failed to connect to headless Wayland socket");
        stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let conn = Connection::from_socket(stream).expect("failed to construct Connection");
        let mut event_queue: EventQueue<RepeatInfoClient> = conn.new_event_queue();
        let qh = event_queue.handle();
        let mut client = RepeatInfoClient::default();

        let _registry = conn.display().get_registry(&qh, ());
        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert!(
            client.keyboard.is_some(),
            "Wayland client must bind wl_keyboard"
        );
        assert!(
            !client.repeat_infos.is_empty(),
            "wl_keyboard must receive initial RepeatInfo"
        );

        // Clear initial libinput reapply flag and recorded RepeatInfo events.
        let _ = bootstrap.state.take_pending_libinput_reapply();
        client.repeat_infos.clear();

        // Reload with valid input.conf setting delay = 240, rate = 40.
        let valid_conf = dir.join("valid-input.conf");
        fs::write(
            &valid_conf,
            "TYCHO_XKB_LAYOUT=\"us\"\nTYCHO_KB_REPEAT_DELAY_MS=\"240\"\nTYCHO_KB_REPEAT_RATE=\"40\"\nTYCHO_POINTER_ACCEL_PROFILE=\"adaptive\"\nTYCHO_POINTER_ACCEL_SPEED=\"-0.25\"\n",
        )
        .expect("write valid input.conf");

        let resp = send_and_poll(
            &mut bootstrap,
            &ipc_path,
            IpcCommand::ReloadInputConfig {
                path: Some(valid_conf.to_string_lossy().into_owned()),
            },
        );
        assert!(
            matches!(
                resp,
                IpcResponse::Ok {
                    payload: IpcPayload::Ack,
                    ..
                }
            ),
            "valid ReloadInputConfig must return Ack, got {resp:?}"
        );
        assert!(
            bootstrap.state.take_pending_libinput_reapply(),
            "valid ReloadInputConfig must mark libinput reapply pending"
        );

        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert_eq!(
            client.repeat_infos.last().copied(),
            Some((40, 240)),
            "wl_keyboard must receive live RepeatInfo {{ rate: 40, delay: 240 }}"
        );

        // Reload with malformed input.conf -> error with code == "invalid_input_config" and preserve (40, 240).
        client.repeat_infos.clear();
        let malformed_conf = dir.join("malformed-input.conf");
        fs::write(
            &malformed_conf,
            "TYCHO_KB_REPEAT_DELAY_MS=\"0\"\nTYCHO_POINTER_ACCEL_SPEED=\"1.5\"\n",
        )
        .expect("write malformed input.conf");

        let err_resp = send_and_poll(
            &mut bootstrap,
            &ipc_path,
            IpcCommand::ReloadInputConfig {
                path: Some(malformed_conf.to_string_lossy().into_owned()),
            },
        );
        match err_resp {
            IpcResponse::Error { code, .. } => {
                assert_eq!(code, "invalid_input_config");
            }
            other => panic!("expected invalid_input_config error, got {other:?}"),
        }
        assert_eq!(bootstrap.state.input_config().kb_repeat_rate, 40);
        assert_eq!(bootstrap.state.input_config().kb_repeat_delay_ms, 240);
        assert!(
            !bootstrap.state.take_pending_libinput_reapply(),
            "failed ReloadInputConfig must not mark libinput reapply pending"
        );

        pump(&mut bootstrap, &conn, &mut event_queue, &mut client);
        assert!(
            client.repeat_infos.is_empty(),
            "failed ReloadInputConfig must not emit bogus RepeatInfo events"
        );

        drop(bootstrap);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn toggle_floating_clears_stale_floating_drag_and_wasd_resizes_bonded_floating_seam() {
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use smithay::backend::input::ButtonState;
        use tycho_tiler::Direction;
        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm,
            wl_shm_pool, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        #[derive(Default)]
        struct DragTestClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            seat: Option<wl_seat::WlSeat>,
            pointer: Option<wl_pointer::WlPointer>,
            button_events: Vec<(u32, wl_pointer::ButtonState)>,
            sync_done: Arc<AtomicBool>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for DragTestClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                            state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_seat::WlSeat, ()> for DragTestClient {
            fn event(
                state: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _: &(),
                _: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: WEnum::Value(caps),
                } = event
                {
                    if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                        state.pointer = Some(seat.get_pointer(qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_pointer::WlPointer, ()> for DragTestClient {
            fn event(
                state: &mut Self,
                _: &wl_pointer::WlPointer,
                event: wl_pointer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_pointer::Event::Button {
                    button,
                    state: WEnum::Value(btn_state),
                    ..
                } = event
                {
                    state.button_events.push((button, btn_state));
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, ()> for DragTestClient {
            fn event(
                state: &mut Self,
                _: &wl_callback::WlCallback,
                event: wl_callback::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if matches!(event, wl_callback::Event::Done { .. }) {
                    state.sync_done.store(true, Ordering::Release);
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for DragTestClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_surface::WlSurface, ()> for DragTestClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_shm::WlShm, ()> for DragTestClient {
            fn event(
                _: &mut Self,
                _: &wl_shm::WlShm,
                _: wl_shm::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_shm_pool::WlShmPool, ()> for DragTestClient {
            fn event(
                _: &mut Self,
                _: &wl_shm_pool::WlShmPool,
                _: wl_shm_pool::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_buffer::WlBuffer, ()> for DragTestClient {
            fn event(
                _: &mut Self,
                _: &wl_buffer::WlBuffer,
                _: wl_buffer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for DragTestClient {
            fn event(
                _: &mut Self,
                wm_base: &xdg_wm_base::XdgWmBase,
                event: xdg_wm_base::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_wm_base::Event::Ping { serial } = event {
                    wm_base.pong(serial);
                }
            }
        }
        impl Dispatch<xdg_surface::XdgSurface, ()> for DragTestClient {
            fn event(
                _: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    xdg_surface.ack_configure(serial);
                }
            }
        }
        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for DragTestClient {
            fn event(
                _: &mut Self,
                _: &xdg_toplevel::XdgToplevel,
                _: xdg_toplevel::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        fn roundtrip(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            queue: &mut EventQueue<DragTestClient>,
            client: &mut DragTestClient,
        ) {
            client.sync_done.store(false, Ordering::Release);
            let _cb = conn.display().sync(&queue.handle(), ());
            for _ in 0..200 {
                let _ = conn.flush();
                let _ = display.dispatch_clients(state);
                let _ = display.flush_clients();
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                let _ = queue.dispatch_pending(client);
                if client.sync_done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("Wayland roundtrip did not complete");
        }

        let dir = unique_temp_dir("stale-drag-and-bonded-resize");
        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert client");

        let conn = Connection::from_socket(client_stream).expect("Connection::from_socket");
        let mut queue: EventQueue<DragTestClient> = conn.new_event_queue();
        let qh = queue.handle();
        let mut client = DragTestClient::default();

        let _registry = conn.display().get_registry(&qh, ());
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        let compositor = client.compositor.as_ref().expect("wl_compositor");
        let shm = client.shm.as_ref().expect("wl_shm");
        let wm_base = client.wm_base.as_ref().expect("xdg_wm_base");

        // Create SHM buffer (400x300) so the window has a real hit-testable bbox.
        let shm_path = dir.join("buf.shm");
        let shm_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&shm_path)
            .expect("open shm file");
        let buf_w = 400i32;
        let buf_h = 300i32;
        let stride = buf_w * 4;
        let size = (stride * buf_h) as u64;
        shm_file.set_len(size).expect("set shm len");
        let pool = shm.create_pool(shm_file.as_fd(), size as i32, &qh, ());
        let buffer = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());

        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let _toplevel = xdg_surface.get_toplevel(&qh, ());
        surface.commit();
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        let tile1 = state
            .workspaces
            .focused_window()
            .expect("mapped window should be focused");

        // Float the window and position it at (100, 100, 400, 300).
        let _ = state.apply_action(CompositorAction::ToggleFloating);
        let rect1 = PixelRect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        };
        let _ = state.workspaces.set_floating_rect(tile1, rect1);
        state.apply_window_rect(tile1, rect1);

        // Move pointer inside the floating window and start Meta + BTN_LEFT drag.
        state.handle_pointer_motion_logical((200.0, 200.0), 1);
        let _ = state.input_router.update_modifiers(ModifierState {
            logo: true,
            ..ModifierState::default()
        });
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 2);
        assert!(
            state.floating_drag.is_some(),
            "Meta + BTN_LEFT on floating window must start floating_drag"
        );

        // Toggle to tiled before button release -> stale floating_drag must clear!
        let _ = state.apply_action(CompositorAction::ToggleFloating);
        assert!(
            state.floating_drag.is_none(),
            "ToggleFloating must clear stale floating_drag"
        );

        // Release Meta and BTN_LEFT, then send a normal click inside the tiled window.
        let _ = state
            .input_router
            .update_modifiers(ModifierState::default());
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 3);
        client.button_events.clear();

        state.handle_pointer_motion_logical((150.0, 150.0), 4);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 5);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 6);
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(
            client
                .button_events
                .contains(&(BTN_LEFT, wl_pointer::ButtonState::Pressed)),
            "subsequent click after stale drag cleanup must reach client; got {:?}",
            client.button_events
        );

        // Part 2: Float two side-by-side windows, snap/bond in MagneticAll, and resize via ResizeEdge.
        let left_id = state.allocate_tile_id();
        let right_id = state.allocate_tile_id();
        let _ = state.workspaces.map_window(left_id, "app.left", None);
        let _ = state.workspaces.map_window(right_id, "app.right", None);
        let _ = state.workspaces.toggle_floating(left_id);
        let _ = state.workspaces.toggle_floating(right_id);

        let left_init = PixelRect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        };
        let right_init = PixelRect {
            x: 600,
            y: 100,
            width: 400,
            height: 300,
        };
        let _ = state.workspaces.set_floating_rect(left_id, left_init);
        let _ = state.workspaces.set_floating_rect(right_id, right_init);

        // Hold Sticky modifier (`Meta + Shift`) to enter `SnapMode::MagneticAll`.
        let _ = state.input_router.update_modifiers(ModifierState {
            logo: true,
            shift: true,
            ..ModifierState::default()
        });
        assert_eq!(
            state.input_router.snap_mode(),
            SnapMode::MagneticAll,
            "holding sticky modifier must select SnapMode::MagneticAll"
        );

        // Drag right window within 16px threshold of left window's right edge (x = 500) -> snaps to x=500 and auto-bonds!
        let snapped_right = state
            .drag_floating_window(
                right_id,
                PixelRect {
                    x: 508,
                    y: 100,
                    width: 400,
                    height: 300,
                },
                16,
            )
            .expect("drag_floating_window should succeed");
        assert_eq!(
            snapped_right.x, 500,
            "right window should snap flush to left window right edge (x=500)"
        );

        // Focus left window and dispatch Meta+WASD+Arrow equivalent: ResizeEdge(Edge::Right, Direction::Right).
        assert!(state.workspaces.focus_window(left_id));
        let commits =
            state.apply_action(CompositorAction::ResizeEdge(Edge::Right, Direction::Right));
        assert_eq!(
            commits.len(),
            2,
            "bonded floating seam resize must commit both windows atomically; got {commits:?}"
        );

        let left_after = state
            .workspaces
            .window_rect(left_id)
            .expect("left window rect");
        let right_after = state
            .workspaces
            .window_rect(right_id)
            .expect("right window rect");

        assert_eq!(left_after.width, left_init.width + 64);
        assert_eq!(right_after.x, 500 + 64);
        assert_eq!(right_after.width, right_init.width - 64);
        assert_eq!(
            left_after.x + left_after.width as i32,
            right_after.x,
            "bonded floating seam must maintain zero gap and zero overlap"
        );

        // Drag right window away in SnapMode::Free -> breaks stale bond.
        let _ = state
            .input_router
            .update_modifiers(ModifierState::default());
        assert_eq!(state.input_router.snap_mode(), SnapMode::Free);
        let _ = state
            .drag_floating_window(
                right_id,
                PixelRect {
                    x: 800,
                    y: 100,
                    width: right_after.width,
                    height: right_after.height,
                },
                16,
            )
            .expect("free drag should succeed");
        let _ = state.apply_action(CompositorAction::ResizeEdge(Edge::Right, Direction::Right));
        let right_after_unbonded = state
            .workspaces
            .window_rect(right_id)
            .expect("right window rect after unbond");
        assert_eq!(
            right_after_unbonded.x, 800,
            "detached floating window must no longer move when former neighbor resizes"
        );

        drop(buffer);
        drop(pool);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn xdg_popup_grab_and_event_driven_ipc_wakeup_without_polling() {
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use smithay::backend::input::ButtonState;
        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm,
            wl_shm_pool, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
        use wayland_protocols::xdg::shell::client::{
            xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
        };

        use crate::ipc::{send_ipc_request, IpcCommand, IpcRequest};

        #[derive(Default)]
        struct PopupTestClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            seat: Option<wl_seat::WlSeat>,
            pointer: Option<wl_pointer::WlPointer>,
            last_button_serial: Option<u32>,
            popup_done_received: bool,
            sync_done: Arc<AtomicBool>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for PopupTestClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                            state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_seat::WlSeat, ()> for PopupTestClient {
            fn event(
                state: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _: &(),
                _: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: WEnum::Value(caps),
                } = event
                {
                    if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                        state.pointer = Some(seat.get_pointer(qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_pointer::WlPointer, ()> for PopupTestClient {
            fn event(
                state: &mut Self,
                _: &wl_pointer::WlPointer,
                event: wl_pointer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_pointer::Event::Button {
                    serial,
                    state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                    ..
                } = event
                {
                    state.last_button_serial = Some(serial);
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, ()> for PopupTestClient {
            fn event(
                state: &mut Self,
                _: &wl_callback::WlCallback,
                event: wl_callback::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if matches!(event, wl_callback::Event::Done { .. }) {
                    state.sync_done.store(true, Ordering::Release);
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_surface::WlSurface, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_shm::WlShm, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                _: &wl_shm::WlShm,
                _: wl_shm::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_shm_pool::WlShmPool, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                _: &wl_shm_pool::WlShmPool,
                _: wl_shm_pool::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_buffer::WlBuffer, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                _: &wl_buffer::WlBuffer,
                _: wl_buffer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                wm_base: &xdg_wm_base::XdgWmBase,
                event: xdg_wm_base::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_wm_base::Event::Ping { serial } = event {
                    wm_base.pong(serial);
                }
            }
        }
        impl Dispatch<xdg_positioner::XdgPositioner, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                _: &xdg_positioner::XdgPositioner,
                _: xdg_positioner::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<xdg_surface::XdgSurface, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    xdg_surface.ack_configure(serial);
                }
            }
        }
        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for PopupTestClient {
            fn event(
                _: &mut Self,
                _: &xdg_toplevel::XdgToplevel,
                _: xdg_toplevel::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<xdg_popup::XdgPopup, ()> for PopupTestClient {
            fn event(
                state: &mut Self,
                _: &xdg_popup::XdgPopup,
                event: xdg_popup::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if matches!(event, xdg_popup::Event::PopupDone) {
                    state.popup_done_received = true;
                }
            }
        }

        fn roundtrip(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            queue: &mut EventQueue<PopupTestClient>,
            client: &mut PopupTestClient,
        ) {
            client.sync_done.store(false, Ordering::Release);
            let _cb = conn.display().sync(&queue.handle(), ());
            for _ in 0..200 {
                let _ = conn.flush();
                let _ = display.dispatch_clients(state);
                let _ = display.flush_clients();
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                let _ = queue.dispatch_pending(client);
                if client.sync_done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("Wayland roundtrip did not complete");
        }

        // Part A: xdg_popup.grab succeeds without protocol error and dismisses on outside click.
        let dir = unique_temp_dir("popup-grab-and-ipc-wakeup");
        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert client");

        let conn = Connection::from_socket(client_stream).expect("Connection::from_socket");
        let mut queue: EventQueue<PopupTestClient> = conn.new_event_queue();
        let qh = queue.handle();
        let mut client = PopupTestClient::default();

        let _registry = conn.display().get_registry(&qh, ());
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        let compositor = client.compositor.clone().expect("wl_compositor");
        let shm = client.shm.clone().expect("wl_shm");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base");
        let seat = client.seat.clone().expect("wl_seat");

        let shm_path = dir.join("popup-buf.shm");
        let shm_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&shm_path)
            .expect("open shm file");
        let stride = 400 * 4;
        let size = (stride * 300) as u64;
        shm_file.set_len(size).expect("set shm len");
        let pool = shm.create_pool(shm_file.as_fd(), size as i32, &qh, ());
        let buffer = pool.create_buffer(0, 400, 300, stride, wl_shm::Format::Argb8888, &qh, ());

        let parent_surface = compositor.create_surface(&qh, ());
        let parent_xdg = wm_base.get_xdg_surface(&parent_surface, &qh, ());
        let _parent_toplevel = parent_xdg.get_toplevel(&qh, ());
        parent_surface.commit();
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        parent_surface.attach(Some(&buffer), 0, 0);
        parent_surface.commit();
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        // Click inside the parent toplevel to acquire a valid pointer button serial.
        state.handle_pointer_motion_logical((100.0, 100.0), 10);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 11);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 12);
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        let serial = client
            .last_button_serial
            .expect("client should receive button serial");

        // Create and grab an xdg_popup positioned at (20, 20, 120, 80) relative to parent.
        let positioner = wm_base.create_positioner(&qh, ());
        positioner.set_size(120, 80);
        positioner.set_anchor_rect(20, 20, 1, 1);
        let popup_surface = compositor.create_surface(&qh, ());
        let popup_xdg = wm_base.get_xdg_surface(&popup_surface, &qh, ());
        let popup = popup_xdg.get_popup(Some(&parent_xdg), &positioner, &qh, ());
        popup.grab(&seat, serial);
        popup_surface.commit();
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(
            conn.protocol_error().is_none(),
            "xdg_popup.grab must not raise a protocol error: {:?}",
            conn.protocol_error()
        );
        assert!(
            state.seat.get_pointer().expect("seat pointer").is_grabbed(),
            "xdg_popup.grab must install a pointer grab on the seat"
        );

        // Click outside the popup (at 1800, 900) -> popup must dismiss cleanly via popup_done.
        state.handle_pointer_motion_logical((1800.0, 900.0), 20);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 21);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 22);
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(
            client.popup_done_received,
            "outside click must dismiss grabbed xdg_popup via popup_done"
        );
        assert!(
            !state.seat.get_pointer().expect("seat pointer").is_grabbed(),
            "pointer grab must be released after popup dismissal"
        );

        drop(popup);
        drop(buffer);
        drop(pool);

        // Part B: HeadlessBootstrap event loop wakes immediately (< 250 ms) on IPC Ping
        // via the registered calloop IPC FD source without any external poll_ipc() timer loop.
        let _env_guard = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
        std::env::set_var("XDG_RUNTIME_DIR", &dir);

        let ipc_path = dir.join("event-driven-ipc.sock");
        let bootstrap_res = init_headless_compositor(1920, 1080, ipc_path.clone());

        match prev_runtime_dir {
            Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
            None => std::env::remove_var("XDG_RUNTIME_DIR"),
        }

        let mut bootstrap = bootstrap_res.expect("init_headless_compositor should succeed");

        let client_ipc_path = ipc_path.clone();
        let client_handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            send_ipc_request(
                &client_ipc_path,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command: IpcCommand::Ping,
                },
            )
        });

        let started = Instant::now();
        while !client_handle.is_finished() && started.elapsed() < Duration::from_secs(2) {
            bootstrap
                .event_loop
                .dispatch(Some(Duration::from_secs(2)), &mut bootstrap.state)
                .expect("event_loop.dispatch should succeed");
        }
        let elapsed = started.elapsed();

        let response = client_handle
            .join()
            .expect("IPC client thread must not panic")
            .expect("IPC Ping request must succeed");
        assert_eq!(
            response,
            IpcResponse::Ok {
                version: IPC_PROTOCOL_VERSION,
                payload: IpcPayload::Pong,
            },
            "event-driven calloop IPC FD source must fulfill IpcCommand::Ping with Pong"
        );
        assert!(
            elapsed < Duration::from_millis(250),
            "event-driven IPC wakeup must complete in < 250 ms (took {elapsed:?})"
        );

        drop(bootstrap);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn xdg_popup_grab_rejected_while_locked_and_existing_popup_grab_cleared_on_lock() {
        use std::os::fd::AsFd;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use smithay::backend::input::{ButtonState, KeyState};
        use wayland_client::protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_registry,
            wl_seat, wl_shm, wl_shm_pool, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
        use wayland_protocols::ext::session_lock::v1::client::{
            ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1,
        };
        use wayland_protocols::xdg::shell::client::{
            xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
        };

        #[derive(Default)]
        struct BgClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            seat: Option<wl_seat::WlSeat>,
            pointer: Option<wl_pointer::WlPointer>,
            keyboard: Option<wl_keyboard::WlKeyboard>,
            last_button_serial: Option<u32>,
            popup_done_count: usize,
            keys_received: Vec<u32>,
            sync_done: Arc<AtomicBool>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for BgClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                            state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }
        impl Dispatch<wl_seat::WlSeat, ()> for BgClient {
            fn event(
                state: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _: &(),
                _: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: WEnum::Value(caps),
                } = event
                {
                    if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                        state.pointer = Some(seat.get_pointer(qh, ()));
                    }
                    if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                        state.keyboard = Some(seat.get_keyboard(qh, ()));
                    }
                }
            }
        }
        impl Dispatch<wl_pointer::WlPointer, ()> for BgClient {
            fn event(
                state: &mut Self,
                _: &wl_pointer::WlPointer,
                event: wl_pointer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_pointer::Event::Button {
                    serial,
                    state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                    ..
                } = event
                {
                    state.last_button_serial = Some(serial);
                }
            }
        }
        impl Dispatch<wl_keyboard::WlKeyboard, ()> for BgClient {
            fn event(
                state: &mut Self,
                _: &wl_keyboard::WlKeyboard,
                event: wl_keyboard::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_keyboard::Event::Key {
                    key,
                    state: WEnum::Value(wl_keyboard::KeyState::Pressed),
                    ..
                } = event
                {
                    state.keys_received.push(key);
                }
            }
        }
        impl Dispatch<wl_callback::WlCallback, ()> for BgClient {
            fn event(
                state: &mut Self,
                _: &wl_callback::WlCallback,
                event: wl_callback::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if matches!(event, wl_callback::Event::Done { .. }) {
                    state.sync_done.store(true, Ordering::Release);
                }
            }
        }
        impl Dispatch<wl_compositor::WlCompositor, ()> for BgClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_surface::WlSurface, ()> for BgClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_shm::WlShm, ()> for BgClient {
            fn event(
                _: &mut Self,
                _: &wl_shm::WlShm,
                _: wl_shm::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_shm_pool::WlShmPool, ()> for BgClient {
            fn event(
                _: &mut Self,
                _: &wl_shm_pool::WlShmPool,
                _: wl_shm_pool::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_buffer::WlBuffer, ()> for BgClient {
            fn event(
                _: &mut Self,
                _: &wl_buffer::WlBuffer,
                _: wl_buffer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for BgClient {
            fn event(
                _: &mut Self,
                wm_base: &xdg_wm_base::XdgWmBase,
                event: xdg_wm_base::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_wm_base::Event::Ping { serial } = event {
                    wm_base.pong(serial);
                }
            }
        }
        impl Dispatch<xdg_positioner::XdgPositioner, ()> for BgClient {
            fn event(
                _: &mut Self,
                _: &xdg_positioner::XdgPositioner,
                _: xdg_positioner::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<xdg_surface::XdgSurface, ()> for BgClient {
            fn event(
                _: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    xdg_surface.ack_configure(serial);
                }
            }
        }
        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for BgClient {
            fn event(
                _: &mut Self,
                _: &xdg_toplevel::XdgToplevel,
                _: xdg_toplevel::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<xdg_popup::XdgPopup, ()> for BgClient {
            fn event(
                state: &mut Self,
                _: &xdg_popup::XdgPopup,
                event: xdg_popup::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if matches!(event, xdg_popup::Event::PopupDone) {
                    state.popup_done_count += 1;
                }
            }
        }

        #[derive(Default)]
        struct LockClient {
            compositor: Option<wl_compositor::WlCompositor>,
            output: Option<wl_output::WlOutput>,
            lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
            seat: Option<wl_seat::WlSeat>,
            keyboard: Option<wl_keyboard::WlKeyboard>,
            keys_received: Vec<u32>,
            sync_done: Arc<AtomicBool>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for LockClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                        "wl_output" => {
                            state.output = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        "ext_session_lock_manager_v1" => {
                            state.lock_manager = Some(registry.bind(name, version.min(1), qh, ()));
                        }
                        "wl_seat" => {
                            state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                        }
                        _ => {}
                    }
                }
            }
        }
        impl Dispatch<wl_seat::WlSeat, ()> for LockClient {
            fn event(
                state: &mut Self,
                seat: &wl_seat::WlSeat,
                event: wl_seat::Event,
                _: &(),
                _: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                if let wl_seat::Event::Capabilities {
                    capabilities: WEnum::Value(caps),
                } = event
                {
                    if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                        state.keyboard = Some(seat.get_keyboard(qh, ()));
                    }
                }
            }
        }
        impl Dispatch<wl_keyboard::WlKeyboard, ()> for LockClient {
            fn event(
                state: &mut Self,
                _: &wl_keyboard::WlKeyboard,
                event: wl_keyboard::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_keyboard::Event::Key {
                    key,
                    state: WEnum::Value(wl_keyboard::KeyState::Pressed),
                    ..
                } = event
                {
                    state.keys_received.push(key);
                }
            }
        }
        impl Dispatch<wl_callback::WlCallback, ()> for LockClient {
            fn event(
                state: &mut Self,
                _: &wl_callback::WlCallback,
                event: wl_callback::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if matches!(event, wl_callback::Event::Done { .. }) {
                    state.sync_done.store(true, Ordering::Release);
                }
            }
        }
        impl Dispatch<wl_compositor::WlCompositor, ()> for LockClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_surface::WlSurface, ()> for LockClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<wl_output::WlOutput, ()> for LockClient {
            fn event(
                _: &mut Self,
                _: &wl_output::WlOutput,
                _: wl_output::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for LockClient {
            fn event(
                _: &mut Self,
                _: &ext_session_lock_manager_v1::ExtSessionLockManagerV1,
                _: ext_session_lock_manager_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for LockClient {
            fn event(
                _: &mut Self,
                _: &ext_session_lock_v1::ExtSessionLockV1,
                _: ext_session_lock_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
        impl Dispatch<ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ()> for LockClient {
            fn event(
                _: &mut Self,
                lock_surface: &ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
                event: ext_session_lock_surface_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let ext_session_lock_surface_v1::Event::Configure { serial, .. } = event {
                    lock_surface.ack_configure(serial);
                }
            }
        }

        fn roundtrip_bg(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            queue: &mut EventQueue<BgClient>,
            client: &mut BgClient,
        ) {
            client.sync_done.store(false, Ordering::Release);
            let _cb = conn.display().sync(&queue.handle(), ());
            for _ in 0..200 {
                let _ = conn.flush();
                let _ = display.dispatch_clients(state);
                let _ = display.flush_clients();
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                let _ = queue.dispatch_pending(client);
                if client.sync_done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("BgClient Wayland roundtrip did not complete");
        }

        fn roundtrip_lock(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            queue: &mut EventQueue<LockClient>,
            client: &mut LockClient,
        ) {
            client.sync_done.store(false, Ordering::Release);
            let _cb = conn.display().sync(&queue.handle(), ());
            for _ in 0..200 {
                let _ = conn.flush();
                let _ = display.dispatch_clients(state);
                let _ = display.flush_clients();
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                let _ = queue.dispatch_pending(client);
                if client.sync_done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("LockClient Wayland roundtrip did not complete");
        }

        let dir = unique_temp_dir("popup-grab-session-lock");
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);

        let (bg_server, bg_client_stream) = UnixStream::pair().expect("UnixStream::pair bg");
        bg_client_stream
            .set_nonblocking(true)
            .expect("bg set_nonblocking");
        display
            .handle()
            .insert_client(bg_server, Arc::new(ClientState::default()))
            .expect("insert bg client");

        let (lock_server, lock_client_stream) = UnixStream::pair().expect("UnixStream::pair lock");
        lock_client_stream
            .set_nonblocking(true)
            .expect("lock set_nonblocking");
        display
            .handle()
            .insert_client(lock_server, Arc::new(ClientState::default()))
            .expect("insert lock client");

        let bg_conn = Connection::from_socket(bg_client_stream).expect("bg Connection");
        let mut bg_queue: EventQueue<BgClient> = bg_conn.new_event_queue();
        let bg_qh = bg_queue.handle();
        let mut bg_client = BgClient::default();
        let _bg_reg = bg_conn.display().get_registry(&bg_qh, ());
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );

        let lock_conn = Connection::from_socket(lock_client_stream).expect("lock Connection");
        let mut lock_queue: EventQueue<LockClient> = lock_conn.new_event_queue();
        let lock_qh = lock_queue.handle();
        let mut lock_client = LockClient::default();
        let _lock_reg = lock_conn.display().get_registry(&lock_qh, ());
        roundtrip_lock(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );
        roundtrip_lock(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );

        let bg_comp = bg_client.compositor.clone().expect("bg wl_compositor");
        let bg_shm = bg_client.shm.clone().expect("bg wl_shm");
        let bg_wm = bg_client.wm_base.clone().expect("bg xdg_wm_base");
        let bg_seat = bg_client.seat.clone().expect("bg wl_seat");

        let shm_path = dir.join("popup-lock-buf.shm");
        let shm_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&shm_path)
            .expect("open shm file");
        let stride = 400 * 4;
        let size = (stride * 300) as u64;
        shm_file.set_len(size).expect("set shm len");
        let pool = bg_shm.create_pool(shm_file.as_fd(), size as i32, &bg_qh, ());
        let buffer = pool.create_buffer(0, 400, 300, stride, wl_shm::Format::Argb8888, &bg_qh, ());

        let parent_surface = bg_comp.create_surface(&bg_qh, ());
        let parent_xdg = bg_wm.get_xdg_surface(&parent_surface, &bg_qh, ());
        let _parent_toplevel = parent_xdg.get_toplevel(&bg_qh, ());
        parent_surface.commit();
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );

        parent_surface.attach(Some(&buffer), 0, 0);
        parent_surface.commit();
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );

        state.handle_pointer_motion_logical((100.0, 100.0), 10);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 11);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 12);
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );

        let serial = bg_client
            .last_button_serial
            .expect("bg client must receive button serial");

        let positioner1 = bg_wm.create_positioner(&bg_qh, ());
        positioner1.set_size(120, 80);
        positioner1.set_anchor_rect(20, 20, 1, 1);
        let popup1_surface = bg_comp.create_surface(&bg_qh, ());
        let popup1_xdg = bg_wm.get_xdg_surface(&popup1_surface, &bg_qh, ());
        let popup1 = popup1_xdg.get_popup(Some(&parent_xdg), &positioner1, &bg_qh, ());
        popup1.grab(&bg_seat, serial);
        popup1_surface.commit();
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );

        assert!(
            state
                .seat
                .get_keyboard()
                .expect("seat keyboard")
                .is_grabbed(),
            "unlocked xdg_popup.grab must install a keyboard grab"
        );
        assert!(
            state.seat.get_pointer().expect("seat pointer").is_grabbed(),
            "unlocked xdg_popup.grab must install a pointer grab"
        );

        // Lock the session with a LockSurface.
        let lock_manager = lock_client
            .lock_manager
            .clone()
            .expect("ext_session_lock_manager_v1");
        let lock_comp = lock_client.compositor.clone().expect("lock wl_compositor");
        let lock_output = lock_client.output.clone().expect("lock wl_output");
        let session_lock = lock_manager.lock(&lock_qh, ());
        let lock_wl_surface = lock_comp.create_surface(&lock_qh, ());
        let _lock_surface =
            session_lock.get_lock_surface(&lock_wl_surface, &lock_output, &lock_qh, ());
        roundtrip_lock(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );
        lock_wl_surface.commit();
        roundtrip_lock(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );

        assert!(
            bg_client.popup_done_count >= 1,
            "active popup must receive popup_done when session locks"
        );
        let keyboard = state.seat.get_keyboard().expect("seat keyboard");
        assert!(
            !keyboard.is_grabbed(),
            "keyboard grab must be unset when session locks"
        );
        assert!(
            !state.seat.get_pointer().expect("seat pointer").is_grabbed(),
            "pointer grab must be unset when session locks"
        );
        let expected_lock_surface = state
            .active_lock_surface()
            .expect("active lock surface must exist")
            .wl_surface()
            .clone();
        assert_eq!(
            keyboard.current_focus(),
            Some(expected_lock_surface.clone()),
            "LockSurface must receive keyboard focus after clearing popup grab"
        );

        // While locked, background client creates a new xdg_popup and requests grab.
        let positioner2 = bg_wm.create_positioner(&bg_qh, ());
        positioner2.set_size(120, 80);
        positioner2.set_anchor_rect(25, 25, 1, 1);
        let popup2_surface = bg_comp.create_surface(&bg_qh, ());
        let popup2_xdg = bg_wm.get_xdg_surface(&popup2_surface, &bg_qh, ());
        let popup2 = popup2_xdg.get_popup(Some(&parent_xdg), &positioner2, &bg_qh, ());
        popup2.grab(&bg_seat, serial);
        popup2_surface.commit();
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );

        let keyboard = state.seat.get_keyboard().expect("seat keyboard");
        assert!(
            !keyboard.is_grabbed(),
            "xdg_popup.grab while locked must be ignored (no keyboard grab)"
        );
        assert!(
            !state.seat.get_pointer().expect("seat pointer").is_grabbed(),
            "xdg_popup.grab while locked must be ignored (no pointer grab)"
        );
        assert_eq!(
            keyboard.current_focus(),
            Some(expected_lock_surface),
            "LockSurface must retain keyboard focus when background client attempts xdg_popup.grab"
        );

        // Verify key events still route to LockSurface and not to background client.
        bg_client.keys_received.clear();
        lock_client.keys_received.clear();
        let _ = state.process_seat_key_input(Keycode::new(30 + 8), KeyState::Pressed, 30);
        let _ = state.process_seat_key_input(Keycode::new(30 + 8), KeyState::Released, 31);
        roundtrip_lock(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );
        roundtrip_bg(
            &mut display,
            &mut state,
            &bg_conn,
            &mut bg_queue,
            &mut bg_client,
        );

        assert_eq!(
            lock_client.keys_received,
            vec![30],
            "LockSurface must continue receiving keyboard events"
        );
        assert!(
            bg_client.keys_received.is_empty(),
            "background client must not receive keyboard events while locked"
        );

        drop(popup2);
        drop(popup1);
        drop(buffer);
        drop(pool);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn multi_output_registry_ipc_layer_shell_pointer_and_disconnect_clear() {
        use std::collections::HashMap;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::thread;

        use wayland_client::protocol::{
            wl_callback, wl_compositor, wl_output, wl_registry, wl_surface,
        };
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
        use wayland_protocols_wlr::layer_shell::v1::client::{
            zwlr_layer_shell_v1, zwlr_layer_surface_v1,
        };

        use crate::ipc::{
            send_ipc_request, IpcCommand, IpcPayload, IpcRequest, IpcResponse, IPC_PROTOCOL_VERSION,
        };
        use crate::output_config::{arrange_outputs, OutputProfileConfig};

        #[derive(Default)]
        struct MultiOutputClient {
            compositor: Option<wl_compositor::WlCompositor>,
            layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
            outputs: HashMap<u32, (wl_output::WlOutput, Option<String>)>,
            removed_globals: Vec<u32>,
            layer_configures: Vec<(u32, u32)>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for MultiOutputClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _data: &(),
                _conn: &Connection,
                qh: &QueueHandle<Self>,
            ) {
                match event {
                    wl_registry::Event::Global {
                        name,
                        interface,
                        version,
                    } => match interface.as_str() {
                        "wl_compositor" => {
                            state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        "zwlr_layer_shell_v1" => {
                            state.layer_shell = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        "wl_output" => {
                            let out = registry.bind(name, version.min(4), qh, name);
                            state.outputs.insert(name, (out, None));
                        }
                        _ => {}
                    },
                    wl_registry::Event::GlobalRemove { name } => {
                        state.removed_globals.push(name);
                    }
                    _ => {}
                }
            }
        }

        impl Dispatch<wl_output::WlOutput, u32> for MultiOutputClient {
            fn event(
                state: &mut Self,
                _proxy: &wl_output::WlOutput,
                event: wl_output::Event,
                global_name: &u32,
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let wl_output::Event::Name { name } = event {
                    if let Some(entry) = state.outputs.get_mut(global_name) {
                        entry.1 = Some(name);
                    }
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for MultiOutputClient {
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

        impl Dispatch<wl_compositor::WlCompositor, ()> for MultiOutputClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for MultiOutputClient {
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

        impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for MultiOutputClient {
            fn event(
                _state: &mut Self,
                _proxy: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
                _event: zwlr_layer_shell_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for MultiOutputClient {
            fn event(
                state: &mut Self,
                layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
                event: zwlr_layer_surface_v1::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let zwlr_layer_surface_v1::Event::Configure {
                    serial,
                    width,
                    height,
                } = event
                {
                    layer_surface.ack_configure(serial);
                    state.layer_configures.push((width, height));
                }
            }
        }

        fn roundtrip(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            queue: &mut EventQueue<MultiOutputClient>,
            client: &mut MultiOutputClient,
        ) {
            let qh = queue.handle();
            let done = Arc::new(AtomicBool::new(false));
            let _cb = conn.display().sync(&qh, Arc::clone(&done));
            for _ in 0..200 {
                conn.flush().expect("flush client");
                display.dispatch_clients(state).expect("dispatch server");
                display.flush_clients().expect("flush server");
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                queue.dispatch_pending(client).expect("dispatch client");
                if done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("Wayland roundtrip timed out");
        }

        fn ipc_call(
            state: &mut TychoCompositorState,
            ipc_path: &std::path::Path,
            command: IpcCommand,
        ) -> IpcResponse {
            let path = ipc_path.to_path_buf();
            let handle = thread::spawn(move || {
                send_ipc_request(
                    &path,
                    &IpcRequest {
                        version: IPC_PROTOCOL_VERSION,
                        command,
                    },
                )
                .expect("IPC request failed")
            });
            for _ in 0..100 {
                state.poll_ipc();
                if handle.is_finished() {
                    break;
                }
                thread::sleep(Duration::from_millis(2));
            }
            handle.join().expect("IPC thread panicked")
        }

        let dir = unique_temp_dir("multi-output-registry");
        let ipc_path = dir.join("tycho-compositor.sock");
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let ipc_server = IpcServer::bind(&ipc_path).expect("failed to bind IPC server");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            Some(ipc_server),
        );

        let arranged = arrange_outputs(&[
            OutputProfileConfig {
                connector: "DP-1".to_string(),
                physical_px: (2560, 1440),
                refresh_mhz: 120_000,
                scale: 1.0,
                position: Some((0, 0)),
                vrr: VrrMode::FullscreenOnly,
                allow_tearing: false,
            },
            OutputProfileConfig {
                connector: "HDMI-A-1".to_string(),
                physical_px: (1920, 1080),
                refresh_mhz: 60_000,
                scale: 1.0,
                position: Some((2560, 0)),
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
        ])
        .expect("arrange_outputs must succeed");
        state.apply_resolved_outputs(&arranged);

        // 1. GetOutputs returns both arranged outputs.
        match ipc_call(&mut state, &ipc_path, IpcCommand::GetOutputs) {
            IpcResponse::Ok {
                payload: IpcPayload::Outputs(outputs),
                ..
            } => {
                assert_eq!(outputs.len(), 2);
                assert_eq!(outputs[0].name, "DP-1");
                assert_eq!((outputs[0].width, outputs[0].height), (2560, 1440));
                assert_eq!(outputs[0].vrr_mode, VrrMode::FullscreenOnly);
                assert!(!outputs[0].allow_tearing);
                assert_eq!(outputs[1].name, "HDMI-A-1");
                assert_eq!((outputs[1].width, outputs[1].height), (1920, 1080));
                assert_eq!(outputs[1].vrr_mode, VrrMode::Off);
                assert!(!outputs[1].allow_tearing);
            }
            other => panic!("unexpected GetOutputs response: {other:?}"),
        }

        // 2. SetOutputTearing on HDMI-A-1 updates only HDMI-A-1.
        match ipc_call(
            &mut state,
            &ipc_path,
            IpcCommand::SetOutputTearing {
                output: Some("HDMI-A-1".to_string()),
                allow_tearing: true,
            },
        ) {
            IpcResponse::Ok {
                payload: IpcPayload::Ack,
                ..
            } => {}
            other => panic!("unexpected SetOutputTearing response: {other:?}"),
        }
        assert!(
            !state
                .output_display_state_for("DP-1")
                .expect("DP-1 display state")
                .allow_tearing
        );
        assert!(
            state
                .output_display_state_for("HDMI-A-1")
                .expect("HDMI-A-1 display state")
                .allow_tearing
        );

        // 3. Pointer motion delta crosses seamlessly onto HDMI-A-1 without clamping at 2560.
        state.handle_pointer_motion_delta((3000.0, 500.0), 1);
        assert_eq!(state.input_router.pointer_position(), (3000.0, 500.0));

        // 4. Secondary-output zwlr_layer_shell_v1 bar receives configure without shrinking DP-1.
        let (server_stream, client_stream) = UnixStream::pair().expect("UnixStream::pair");
        state.accept_wayland_client(server_stream);
        let conn = Connection::from_socket(client_stream).expect("client Connection");
        let mut queue: EventQueue<MultiOutputClient> = conn.new_event_queue();
        let qh = queue.handle();
        let mut client = MultiOutputClient::default();
        let _reg = conn.display().get_registry(&qh, ());
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        let hdmi_global_names: Vec<u32> = client.outputs.keys().copied().collect();
        assert_eq!(
            hdmi_global_names.len(),
            2,
            "client must see 2 wl_output globals"
        );
        let hdmi_output = client
            .outputs
            .values()
            .find(|(_, name)| name.as_deref() == Some("HDMI-A-1"))
            .map(|(out, _)| out.clone())
            .expect("HDMI-A-1 wl_output global must be advertised");

        let compositor = client.compositor.clone().expect("wl_compositor");
        let layer_shell = client.layer_shell.clone().expect("zwlr_layer_shell_v1");
        let bar_surface = compositor.create_surface(&qh, ());
        let layer_surface = layer_shell.get_layer_surface(
            &bar_surface,
            Some(&hdmi_output),
            zwlr_layer_shell_v1::Layer::Top,
            "tycho-secondary-bar".to_string(),
            &qh,
            (),
        );
        layer_surface.set_anchor(
            zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        );
        layer_surface.set_size(0, 40);
        layer_surface.set_exclusive_zone(40);
        bar_surface.commit();
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(
            client.layer_configures.contains(&(1920, 40)),
            "HDMI-A-1 bar must receive configure(1920, 40), got {:?}",
            client.layer_configures
        );
        assert_eq!(
            state.workspaces.usable_area(),
            PixelRect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
            },
            "secondary-output layer bar must not shrink primary DP-1 usable_area"
        );

        // 5. Disconnect all outputs -> removes wl_output globals, clears hardware telemetry, GetOutputs == [].
        state.update_named_output_hardware_caps("DP-1", VrrSupportState::Supported, true, true);
        state.apply_resolved_outputs(&[]);
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(state.active_outputs().is_empty());
        for global_name in hdmi_global_names {
            assert!(
                client.removed_globals.contains(&global_name),
                "wl_output global {global_name} must be removed on disconnect"
            );
        }
        let disp = state.output_display_state();
        assert_eq!(disp.vrr_support, VrrSupportState::NotSupported);
        assert!(!disp.vrr_enabled);
        assert!(!disp.tearing_supported);
        assert!(!disp.tearing_active);

        match ipc_call(&mut state, &ipc_path, IpcCommand::GetOutputs) {
            IpcResponse::Ok {
                payload: IpcPayload::Outputs(outputs),
                ..
            } => {
                assert!(
                    outputs.is_empty(),
                    "GetOutputs must return [] when all outputs are disconnected, got {outputs:?}"
                );
            }
            other => panic!("unexpected GetOutputs response after disconnect: {other:?}"),
        }

        drop(layer_surface);
        drop(bar_surface);
        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn secondary_promoted_to_primary_at_nonzero_origin_places_fullscreen_on_screen() {
        use std::os::unix::net::UnixStream;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        use std::thread;
        use std::time::Duration;

        use wayland_client::protocol::{wl_callback, wl_compositor, wl_registry, wl_surface};
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
        use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

        use crate::output_config::{arrange_outputs, OutputProfileConfig};

        #[derive(Default)]
        struct FullscreenClient {
            compositor: Option<wl_compositor::WlCompositor>,
            wm_base: Option<xdg_wm_base::XdgWmBase>,
            last_configure_serial: Option<u32>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for FullscreenClient {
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

        impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for FullscreenClient {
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

        impl Dispatch<wl_compositor::WlCompositor, ()> for FullscreenClient {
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

        impl Dispatch<wl_surface::WlSurface, ()> for FullscreenClient {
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

        impl Dispatch<xdg_wm_base::XdgWmBase, ()> for FullscreenClient {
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

        impl Dispatch<xdg_surface::XdgSurface, ()> for FullscreenClient {
            fn event(
                state: &mut Self,
                xdg_surface: &xdg_surface::XdgSurface,
                event: xdg_surface::Event,
                _data: &(),
                _conn: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let xdg_surface::Event::Configure { serial } = event {
                    state.last_configure_serial = Some(serial);
                    xdg_surface.ack_configure(serial);
                }
            }
        }

        impl Dispatch<xdg_toplevel::XdgToplevel, ()> for FullscreenClient {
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
            queue: &mut EventQueue<FullscreenClient>,
            client: &mut FullscreenClient,
        ) {
            let qh = queue.handle();
            let done = Arc::new(AtomicBool::new(false));
            let _cb = conn.display().sync(&qh, Arc::clone(&done));
            for _ in 0..200 {
                conn.flush().expect("flush client");
                display.dispatch_clients(state).expect("dispatch server");
                display.flush_clients().expect("flush server");
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                queue.dispatch_pending(client).expect("dispatch client");
                if done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("Wayland roundtrip timed out");
        }

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 2560, 1440, None);

        let (server_stream, client_stream) = UnixStream::pair().expect("UnixStream::pair");
        state.accept_wayland_client(server_stream);
        let conn = Connection::from_socket(client_stream).expect("client Connection");
        let mut queue: EventQueue<FullscreenClient> = conn.new_event_queue();
        let qh = queue.handle();
        let mut client = FullscreenClient::default();
        let _reg = conn.display().get_registry(&qh, ());
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        let compositor = client.compositor.clone().expect("wl_compositor");
        let wm_base = client.wm_base.clone().expect("xdg_wm_base");
        let wl_surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&wl_surface, &qh, ());
        let toplevel = xdg_surface.get_toplevel(&qh, ());
        toplevel.set_fullscreen(None);
        wl_surface.commit();
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);
        assert!(client.last_configure_serial.is_some());
        wl_surface.commit();
        roundtrip(&mut display, &mut state, &conn, &mut queue, &mut client);

        let promoted = arrange_outputs(&[OutputProfileConfig {
            connector: "HDMI-A-1".to_string(),
            physical_px: (1920, 1080),
            refresh_mhz: 60_000,
            scale: 1.0,
            position: Some((2560, 0)),
            vrr: VrrMode::Off,
            allow_tearing: false,
        }])
        .expect("arrange_outputs for promoted HDMI-A-1 must succeed");
        state.apply_resolved_outputs(&promoted);

        assert_eq!(
            state.workspaces.full_output_rect(),
            PixelRect {
                x: 2560,
                y: 0,
                width: 1920,
                height: 1080,
            }
        );

        let focused = state
            .workspaces
            .focused_window()
            .expect("mapped fullscreen window must be focused");
        let window = state
            .tile_to_window
            .get(&focused)
            .expect("tile_to_window entry must exist")
            .clone();
        assert_eq!(
            state.space.element_location(&window),
            Some(Point::from((2560, 0))),
            "fullscreen window must be placed at promoted primary output origin (2560, 0)"
        );

        drop(toplevel);
        drop(xdg_surface);
        drop(wl_surface);
    }
}
