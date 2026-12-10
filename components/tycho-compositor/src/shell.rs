use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::{
    find_popup_root_surface, layer_map_for_output, LayerSurface as DesktopLayerSurface,
    PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, WindowSurfaceType,
};
use smithay::input::pointer::{CursorImageStatus, Focus};
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::Serial;
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler,
    CompositorState,
};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
    ServerDndGrabHandler,
};
use smithay::wayland::selection::primary_selection::set_primary_focus;
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::shell::wlr_layer::{
    Layer, LayerSurface, LayerSurfaceData, WlrLayerShellHandler, WlrLayerShellState,
};
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgPopupSurfaceData, XdgShellHandler,
    XdgShellState, XdgToplevelSurfaceData,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::{
    delegate_compositor, delegate_data_device, delegate_layer_shell, delegate_output,
    delegate_seat, delegate_shm, delegate_xdg_decoration, delegate_xdg_shell,
};

use crate::state::{ClientState, TychoCompositorState};

impl BufferHandler for TychoCompositorState {
    fn buffer_destroyed(&mut self, _buffer: &WlBuffer) {}
}

impl CompositorHandler for TychoCompositorState {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        #[cfg(feature = "xwayland")]
        if let Some(data) = client.get_data::<smithay::xwayland::XWaylandClientData>() {
            return &data.compositor_state;
        }
        &client
            .get_data::<ClientState>()
            .expect("client missing ClientState")
            .compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.sync_surface_fractional_scale(surface);
        let _ = crate::tearing::commit_tearing_hint(surface);

        if let Some((toplevel, requested_fullscreen)) = self.take_pending_toplevel(surface) {
            let _ = self.map_toplevel_with_fullscreen(toplevel, requested_fullscreen);
        } else if let Some(tile_id) = self.tile_id_for_wl_surface(surface) {
            let app_id = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .and_then(|data| data.lock().ok())
                    .map(|guard| guard.app_id.clone().unwrap_or_default())
            });
            if let Some(app_id) = app_id {
                if self.workspaces.set_window_app_id(tile_id, &app_id)
                    && self.workspaces.focused_window() == Some(tile_id)
                {
                    self.broadcast_focus_changed();
                }
            }
        }

        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self.window_for_wl_surface(&root) {
                window.on_commit();
            }
        }

        self.popups.commit(surface);
        ensure_initial_configure(self, surface);

        let committed_layer = {
            let mut found = None;
            for output in self.active_outputs() {
                let matched = {
                    let map = layer_map_for_output(&output);
                    map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                        .cloned()
                };
                if let Some(layer) = matched {
                    found = Some((output, layer));
                    break;
                }
            }
            if found.is_none() {
                let matched = {
                    let map = layer_map_for_output(&self.output);
                    map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                        .cloned()
                };
                if let Some(layer) = matched {
                    found = Some((self.output.clone(), layer));
                }
            }
            found
        };
        if let Some((target_output, layer)) = committed_layer {
            let initial_configure_sent = with_states(surface, |states| {
                states
                    .data_map
                    .get::<LayerSurfaceData>()
                    .and_then(|data| data.lock().ok())
                    .is_some_and(|guard| guard.initial_configure_sent)
            });
            if !initial_configure_sent {
                layer.layer_surface().send_configure();
            }
            let _ = self.arrange_layers_and_resnap(&target_output);
        }

        self.request_redraw();
    }
}

fn ensure_initial_configure(state: &TychoCompositorState, surface: &WlSurface) {
    if let Some(window) = state
        .space
        .elements()
        .find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface))
    {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .and_then(|data| data.lock().ok())
                .is_some_and(|guard| guard.initial_configure_sent)
        });
        if !initial_configure_sent {
            if let Some(toplevel) = window.toplevel() {
                toplevel.send_configure();
            }
        }
    }

    if let Some(PopupKind::Xdg(popup)) = state.popups.find_popup(surface) {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgPopupSurfaceData>()
                .and_then(|data| data.lock().ok())
                .is_some_and(|guard| guard.initial_configure_sent)
        });
        if !initial_configure_sent {
            let _ = popup.send_configure();
        }
    }
}

impl ShmHandler for TychoCompositorState {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl OutputHandler for TychoCompositorState {
    fn output_bound(&mut self, _output: Output, _wl_output: WlOutput) {}
}

impl SeatHandler for TychoCompositorState {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&Self::KeyboardFocus>) {
        let client = if self.is_session_locked() {
            None
        } else {
            focused.and_then(|s| self.display_handle.get_client(s.id()).ok())
        };
        set_data_device_focus(&self.display_handle, seat, client.clone());
        set_primary_focus(&self.display_handle, seat, client);
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        self.set_cursor_status(image);
    }
}

impl SelectionHandler for TychoCompositorState {
    type SelectionUserData = ();
}

impl DataDeviceHandler for TychoCompositorState {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for TychoCompositorState {}

impl ServerDndGrabHandler for TychoCompositorState {}

impl XdgShellHandler for TychoCompositorState {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.queue_pending_toplevel(surface);
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        let _ = self.popups.track_popup(PopupKind::Xdg(surface.clone()));
        let _ = surface.send_configure();
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.unmap_toplevel(&surface);
    }

    fn grab(&mut self, surface: PopupSurface, seat: WlSeat, serial: Serial) {
        if self.is_session_locked() {
            return;
        }
        if Seat::from_resource(&seat) != Some(self.seat.clone()) {
            return;
        }
        let kind = PopupKind::Xdg(surface);
        let Ok(root) = find_popup_root_surface(&kind) else {
            return;
        };
        let Ok(mut grab) = self
            .popups
            .grab_popup::<Self>(root, kind, &self.seat, serial)
        else {
            return;
        };

        let prev_serial = grab.previous_serial().unwrap_or(grab.serial());
        let keyboard = self.seat.get_keyboard();
        let pointer = self.seat.get_pointer();

        if let Some(ref keyboard) = keyboard {
            if keyboard.is_grabbed()
                && !(keyboard.has_grab(serial) || keyboard.has_grab(prev_serial))
            {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
        }

        if let Some(ref pointer) = pointer {
            if pointer.is_grabbed() && !(pointer.has_grab(serial) || pointer.has_grab(prev_serial))
            {
                grab.ungrab(PopupUngrabStrategy::All);
                return;
            }
        }

        if let Some(keyboard) = keyboard {
            keyboard.set_focus(self, grab.current_grab(), serial);
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }

        if let Some(pointer) = pointer {
            pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        }
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        surface.send_repositioned(token);
        let _ = surface.send_configure();
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<WlOutput>) {
        if let Some(tile_id) = self.tile_id_for_surface(&surface) {
            if let Ok(commits) = self.workspaces.set_fullscreen(tile_id, true) {
                self.clear_stale_floating_drag();
                for (id, _, rect) in commits {
                    self.apply_window_rect_no_z_order(id, rect);
                }
                self.reapply_active_workspace_z_order();
            }
        } else {
            self.set_pending_toplevel_fullscreen(&surface, true);
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        if let Some(tile_id) = self.tile_id_for_surface(&surface) {
            if let Ok(commits) = self.workspaces.set_fullscreen(tile_id, false) {
                self.clear_stale_floating_drag();
                for (id, _, rect) in commits {
                    self.apply_window_rect_no_z_order(id, rect);
                }
                self.reapply_active_workspace_z_order();
            }
        } else {
            self.set_pending_toplevel_fullscreen(&surface, false);
        }
    }
}

impl XdgDecorationHandler for TychoCompositorState {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        });
        if !self.is_pending_toplevel(&toplevel) {
            toplevel.send_configure();
        }
    }

    fn request_mode(
        &mut self,
        toplevel: ToplevelSurface,
        _mode: zxdg_toplevel_decoration_v1::Mode,
    ) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        });
        if !self.is_pending_toplevel(&toplevel) {
            toplevel.send_configure();
        }
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        });
        if !self.is_pending_toplevel(&toplevel) {
            toplevel.send_configure();
        }
    }
}

impl WlrLayerShellHandler for TychoCompositorState {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: LayerSurface,
        output: Option<WlOutput>,
        layer: Layer,
        namespace: String,
    ) {
        let _supported_layer = match layer {
            Layer::Background | Layer::Bottom | Layer::Top | Layer::Overlay => layer,
        };
        let target_output = output
            .as_ref()
            .and_then(Output::from_resource)
            .unwrap_or_else(|| self.output.clone());
        let desktop_layer = DesktopLayerSurface::new(surface, namespace);
        {
            let mut map = layer_map_for_output(&target_output);
            let _ = map.map_layer(&desktop_layer);
        }
        let _ = self.arrange_layers_and_resnap(&target_output);
        self.request_redraw();
    }

    fn new_popup(&mut self, _parent: LayerSurface, popup: PopupSurface) {
        let _ = self.popups.track_popup(PopupKind::Xdg(popup.clone()));
        let _ = popup.send_configure();
    }

    fn layer_destroyed(&mut self, surface: LayerSurface) {
        let mut target = None;
        for output in self.active_outputs() {
            let matched = {
                let map = layer_map_for_output(&output);
                let found = map
                    .layers()
                    .find(|layer| layer.layer_surface() == &surface)
                    .cloned();
                found
            };
            if let Some(layer) = matched {
                target = Some((output, layer));
                break;
            }
        }
        if target.is_none() {
            let matched = {
                let map = layer_map_for_output(&self.output);
                let found = map
                    .layers()
                    .find(|layer| layer.layer_surface() == &surface)
                    .cloned();
                found
            };
            if let Some(layer) = matched {
                target = Some((self.output.clone(), layer));
            }
        }
        let target_output = if let Some((output, layer)) = target {
            {
                let mut map = layer_map_for_output(&output);
                map.unmap_layer(&layer);
            }
            output
        } else {
            self.output.clone()
        };
        let _ = self.arrange_layers_and_resnap(&target_output);
        self.request_redraw();
    }
}

delegate_compositor!(TychoCompositorState);
delegate_shm!(TychoCompositorState);
delegate_output!(TychoCompositorState);
delegate_seat!(TychoCompositorState);
delegate_data_device!(TychoCompositorState);
delegate_xdg_shell!(TychoCompositorState);
delegate_xdg_decoration!(TychoCompositorState);
delegate_layer_shell!(TychoCompositorState);

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use smithay::reexports::wayland_server::Display;
    use wayland_client::protocol::wl_registry;
    use wayland_client::{Connection, Dispatch, QueueHandle};

    use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
    use crate::state::{ClientState, TychoCompositorState};

    #[derive(Default)]
    struct RegistryCollector {
        interfaces: HashSet<String>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for RegistryCollector {
        fn event(
            state: &mut Self,
            _proxy: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global { interface, .. } = event {
                state.interfaces.insert(interface);
            }
        }
    }

    #[test]
    fn headless_compositor_advertises_core_and_xdg_globals() {
        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");

        let done = Arc::new(AtomicBool::new(false));
        let done_server = Arc::clone(&done);

        let server_thread = thread::spawn(move || {
            let mut display: Display<TychoCompositorState> =
                Display::new().expect("failed to create Wayland Display");
            let mut state = TychoCompositorState::new(
                display.handle(),
                DEFAULT_OUTPUT_WIDTH,
                DEFAULT_OUTPUT_HEIGHT,
                None,
            );

            display
                .handle()
                .insert_client(server_stream, Arc::new(ClientState::default()))
                .expect("failed to insert in-process client");

            while !done_server.load(Ordering::Relaxed) {
                display
                    .dispatch_clients(&mut state)
                    .expect("failed to dispatch Wayland clients");
                display
                    .flush_clients()
                    .expect("failed to flush Wayland clients");
                thread::sleep(Duration::from_millis(2));
            }
        });

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let display = conn.display();
        let mut event_queue = conn.new_event_queue::<RegistryCollector>();
        let qh = event_queue.handle();
        let _registry = display.get_registry(&qh, ());

        let mut collector = RegistryCollector::default();
        event_queue
            .roundtrip(&mut collector)
            .expect("wl_registry roundtrip failed");

        done.store(true, Ordering::Relaxed);
        server_thread.join().expect("server thread panicked");

        let required_globals = [
            "wl_compositor",
            "wl_subcompositor",
            "wl_shm",
            "wl_seat",
            "wl_output",
            "wl_data_device_manager",
            "xdg_wm_base",
            "zxdg_output_manager_v1",
            "zxdg_decoration_manager_v1",
        ];

        for global in required_globals {
            assert!(
                collector.interfaces.contains(global),
                "missing required Wayland global `{global}`; advertised: {:?}",
                collector.interfaces
            );
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct ToplevelConfigure {
        width: i32,
        height: i32,
        states: Vec<u32>,
    }

    #[derive(Default)]
    struct ProtocolTestClient {
        compositor: Option<wayland_client::protocol::wl_compositor::WlCompositor>,
        shm: Option<wayland_client::protocol::wl_shm::WlShm>,
        wm_base: Option<wayland_protocols::xdg::shell::client::xdg_wm_base::XdgWmBase>,
        layer_shell: Option<
            wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1,
        >,
        fractional_scale_manager: Option<
            wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        >,
        toplevel_configures: std::collections::HashMap<u32, Vec<ToplevelConfigure>>,
        layer_configures: Vec<(u32, u32)>,
        preferred_scales: Vec<u32>,
    }

    fn parse_toplevel_states(bytes: &[u8]) -> Vec<u32> {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_ne_bytes)
            .collect()
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for ProtocolTestClient {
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
                    "wp_fractional_scale_manager_v1" => {
                        state.fractional_scale_manager =
                            Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "zwlr_layer_shell_v1" => {
                        state.layer_shell = Some(registry.bind(name, version.min(4), qh, ()));
                    }
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<wayland_client::protocol::wl_callback::WlCallback, Arc<AtomicBool>>
        for ProtocolTestClient
    {
        fn event(
            _state: &mut Self,
            _proxy: &wayland_client::protocol::wl_callback::WlCallback,
            event: wayland_client::protocol::wl_callback::Event,
            done: &Arc<AtomicBool>,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if matches!(
                event,
                wayland_client::protocol::wl_callback::Event::Done { .. }
            ) {
                done.store(true, Ordering::Release);
            }
        }
    }

    impl Dispatch<wayland_client::protocol::wl_compositor::WlCompositor, ()> for ProtocolTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &wayland_client::protocol::wl_compositor::WlCompositor,
            _event: wayland_client::protocol::wl_compositor::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wayland_client::protocol::wl_surface::WlSurface, ()> for ProtocolTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &wayland_client::protocol::wl_surface::WlSurface,
            _event: wayland_client::protocol::wl_surface::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wayland_client::protocol::wl_shm::WlShm, ()> for ProtocolTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &wayland_client::protocol::wl_shm::WlShm,
            _event: wayland_client::protocol::wl_shm::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wayland_client::protocol::wl_shm_pool::WlShmPool, ()> for ProtocolTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &wayland_client::protocol::wl_shm_pool::WlShmPool,
            _event: wayland_client::protocol::wl_shm_pool::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wayland_client::protocol::wl_buffer::WlBuffer, ()> for ProtocolTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &wayland_client::protocol::wl_buffer::WlBuffer,
            _event: wayland_client::protocol::wl_buffer::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wayland_protocols::xdg::shell::client::xdg_wm_base::XdgWmBase, ()>
        for ProtocolTestClient
    {
        fn event(
            _state: &mut Self,
            wm_base: &wayland_protocols::xdg::shell::client::xdg_wm_base::XdgWmBase,
            event: wayland_protocols::xdg::shell::client::xdg_wm_base::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wayland_protocols::xdg::shell::client::xdg_wm_base::Event::Ping { serial } =
                event
            {
                wm_base.pong(serial);
            }
        }
    }

    impl Dispatch<wayland_protocols::xdg::shell::client::xdg_surface::XdgSurface, u32>
        for ProtocolTestClient
    {
        fn event(
            _state: &mut Self,
            xdg_surface: &wayland_protocols::xdg::shell::client::xdg_surface::XdgSurface,
            event: wayland_protocols::xdg::shell::client::xdg_surface::Event,
            _id: &u32,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wayland_protocols::xdg::shell::client::xdg_surface::Event::Configure { serial } =
                event
            {
                xdg_surface.ack_configure(serial);
            }
        }
    }

    impl Dispatch<wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel, u32>
        for ProtocolTestClient
    {
        fn event(
            state: &mut Self,
            _toplevel: &wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel,
            event: wayland_protocols::xdg::shell::client::xdg_toplevel::Event,
            id: &u32,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wayland_protocols::xdg::shell::client::xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } = event
            {
                state
                    .toplevel_configures
                    .entry(*id)
                    .or_default()
                    .push(ToplevelConfigure {
                        width,
                        height,
                        states: parse_toplevel_states(&states),
                    });
            }
        }
    }

    impl
        Dispatch<
            wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1,
            (),
        > for ProtocolTestClient
    {
        fn event(
            _state: &mut Self,
            _proxy: &wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1,
            _event: wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl
        Dispatch<
            wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
            (),
        > for ProtocolTestClient
    {
        fn event(
            state: &mut Self,
            layer_surface: &wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
            event: wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Event::Configure {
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

    fn sync_roundtrip(
        display: &mut Display<TychoCompositorState>,
        state: &mut TychoCompositorState,
        conn: &Connection,
        event_queue: &mut wayland_client::EventQueue<ProtocolTestClient>,
        client: &mut ProtocolTestClient,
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
                .expect("failed to dispatch client event queue");
            if done.load(Ordering::Acquire) {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("Wayland roundtrip did not complete");
    }

    #[test]
    fn xdg_toplevel_deferred_commit_startup_rule_and_states_roundtrip() {
        use tycho_tiler::{lattice_to_pixels, Rect, StartupRule, TileId};
        use wayland_protocols::xdg::shell::client::xdg_toplevel::State as ClientToplevelState;

        use crate::input::CompositorAction;
        use crate::layout_bridge::{OverflowPolicy, WorkspaceSet};

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );
        state.workspaces = WorkspaceSet::new(
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            OverflowPolicy::NextWorkspace,
            vec![StartupRule {
                app_id: "org.example.tycho".to_string(),
                title_substring: Some("Logs".to_string()),
                rect: Rect::new(4, 0, 8, 6).expect("valid startup rule rect"),
                workspace: 2,
                command: None,
            }],
        );

        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert in-process client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<ProtocolTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = ProtocolTestClient::default();

        sync_roundtrip(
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

        // Creating xdg_toplevel alone must NOT map or configure before initial wl_surface.commit.
        let surface1 = compositor.create_surface(&qh, ());
        let xdg_surface1 = wm_base.get_xdg_surface(&surface1, &qh, 1);
        let toplevel1 = xdg_surface1.get_toplevel(&qh, 1);
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(state.workspaces.focused_window(), None);
        assert!(
            state
                .workspaces
                .workspace_summaries()
                .iter()
                .all(|&(_, _, count, _)| count == 0),
            "workspaces must remain empty before initial wl_surface.commit"
        );
        assert_eq!(state.space.elements().count(), 0);
        assert!(
            !client.toplevel_configures.contains_key(&1),
            "no configure should be sent before initial wl_surface.commit"
        );

        // Set app_id and title, then perform initial commit -> StartupRule places onto workspace 2.
        toplevel1.set_app_id("org.example.tycho".to_string());
        toplevel1.set_title("Session Logs".to_string());
        surface1.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let tile1 = TileId(1);
        let expected_rect1 = lattice_to_pixels(
            Rect::new(4, 0, 8, 6).expect("valid startup rule rect"),
            12,
            6,
            0,
            0,
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
        );
        assert_eq!(state.workspaces.window_workspace(tile1), Some(2));
        assert_eq!(
            state.workspaces.window_app_id(tile1),
            Some("org.example.tycho")
        );
        assert_eq!(state.workspaces.window_rect(tile1), Some(expected_rect1));
        assert_eq!(state.workspaces.active_workspace(), 1);
        assert_eq!(
            state.space.elements().count(),
            0,
            "workspace 1 Space must remain empty when window maps onto workspace 2"
        );

        let initial_cfg1 = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel 1 should receive initial configure after commit");
        assert_eq!(initial_cfg1.width, expected_rect1.width as i32);
        assert_eq!(initial_cfg1.height, expected_rect1.height as i32);
        assert!(
            !initial_cfg1
                .states
                .contains(&(ClientToplevelState::Activated as u32)),
            "window on inactive workspace 2 must not be Activated initially"
        );

        // Switch to workspace 2 -> maps into Space and gains State::Activated.
        let _ = state.apply_action(CompositorAction::SwitchWorkspace(2));
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(state.space.elements().count(), 1);
        let ws2_cfg1 = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel 1 should receive Activated configure on workspace 2");
        assert!(
            ws2_cfg1
                .states
                .contains(&(ClientToplevelState::Activated as u32)),
            "toplevel 1 must be Activated when workspace 2 becomes active"
        );

        // Map a second window on workspace 2 -> focuses window 2 and clears Activated on window 1.
        let surface2 = compositor.create_surface(&qh, ());
        let xdg_surface2 = wm_base.get_xdg_surface(&surface2, &qh, 2);
        let toplevel2 = xdg_surface2.get_toplevel(&qh, 2);
        toplevel2.set_app_id("org.example.second".to_string());
        surface2.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(state.space.elements().count(), 2);
        let cfg2 = client
            .toplevel_configures
            .get(&2)
            .and_then(|v| v.last())
            .expect("toplevel 2 should receive initial configure");
        assert!(
            cfg2.states
                .contains(&(ClientToplevelState::Activated as u32)),
            "newly focused toplevel 2 must be Activated"
        );
        let deactivated_cfg1 = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel 1 should receive configure clearing Activated");
        assert!(
            !deactivated_cfg1
                .states
                .contains(&(ClientToplevelState::Activated as u32)),
            "toplevel 1 must have Activated cleared when toplevel 2 focuses"
        );

        // Toggle fullscreen via xdg_toplevel.set_fullscreen / unset_fullscreen.
        toplevel1.set_fullscreen(None);
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let fs_cfg1 = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel 1 should receive fullscreen configure");
        assert_eq!(fs_cfg1.width, DEFAULT_OUTPUT_WIDTH as i32);
        assert_eq!(fs_cfg1.height, DEFAULT_OUTPUT_HEIGHT as i32);
        assert!(
            fs_cfg1
                .states
                .contains(&(ClientToplevelState::Fullscreen as u32)),
            "toplevel 1 must advertise State::Fullscreen after set_fullscreen"
        );

        toplevel1.unset_fullscreen();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let unfs_cfg1 = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel 1 should receive unfullscreen configure");
        assert_eq!(unfs_cfg1.width, expected_rect1.width as i32);
        assert_eq!(unfs_cfg1.height, expected_rect1.height as i32);
        assert!(
            !unfs_cfg1
                .states
                .contains(&(ClientToplevelState::Fullscreen as u32)),
            "toplevel 1 must clear State::Fullscreen after unset_fullscreen"
        );
    }

    #[test]
    fn layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles() {
        use tycho_tiler::{PixelRect, TileId};
        use wayland_protocols_wlr::layer_shell::v1::client::{
            zwlr_layer_shell_v1, zwlr_layer_surface_v1,
        };

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert in-process client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<ProtocolTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = ProtocolTestClient::default();

        sync_roundtrip(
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
        let layer_shell = client
            .layer_shell
            .clone()
            .expect("zwlr_layer_shell_v1 must be advertised and bound");

        // Map a real xdg_toplevel first -> placed at (0, 0, 1280, 720) on 5120x1440.
        let app_surface = compositor.create_surface(&qh, ());
        let app_xdg = wm_base.get_xdg_surface(&app_surface, &qh, 1);
        let app_toplevel = app_xdg.get_toplevel(&qh, 1);
        app_toplevel.set_app_id("app.terminal".to_string());
        app_surface.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let tile_id = TileId(1);
        assert_eq!(
            state.workspaces.window_rect(tile_id),
            Some(PixelRect {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            })
        );
        let initial_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel should receive initial configure");
        assert_eq!((initial_cfg.width, initial_cfg.height), (1280, 720));

        // Create a real top-anchored 32px exclusive-zone zwlr_layer_surface_v1.
        let bar_surface = compositor.create_surface(&qh, ());
        let bar_layer = layer_shell.get_layer_surface(
            &bar_surface,
            None,
            zwlr_layer_shell_v1::Layer::Top,
            "tycho-bar".to_string(),
            &qh,
            (),
        );
        bar_layer.set_anchor(
            zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        );
        bar_layer.set_size(0, 32);
        bar_layer.set_exclusive_zone(32);
        bar_surface.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(
            state.workspaces.usable_area(),
            PixelRect {
                x: 0,
                y: 32,
                width: 5120,
                height: 1408,
            }
        );
        assert_eq!(
            state.workspaces.window_rect(tile_id),
            Some(PixelRect {
                x: 0,
                y: 32,
                width: 1280,
                height: 704,
            })
        );
        let shrunk_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel should receive resnapped configure");
        assert_eq!((shrunk_cfg.width, shrunk_cfg.height), (1280, 704));

        // Destroy layer surface -> usable area and tile rect restore to full 5120x1440.
        bar_layer.destroy();
        bar_surface.destroy();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(
            state.workspaces.usable_area(),
            PixelRect {
                x: 0,
                y: 0,
                width: 5120,
                height: 1440,
            }
        );
        assert_eq!(
            state.workspaces.window_rect(tile_id),
            Some(PixelRect {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            })
        );
        let restored_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel should receive restored configure");
        assert_eq!((restored_cfg.width, restored_cfg.height), (1280, 720));
    }

    fn attach_shm_buffer(
        shm: &wayland_client::protocol::wl_shm::WlShm,
        surface: &wayland_client::protocol::wl_surface::WlSurface,
        width: i32,
        height: i32,
        qh: &QueueHandle<ProtocolTestClient>,
        tag: &str,
    ) -> (
        wayland_client::protocol::wl_shm_pool::WlShmPool,
        wayland_client::protocol::wl_buffer::WlBuffer,
    ) {
        use std::os::fd::AsFd;

        let stride = width * 4;
        let size = (stride * height) as usize;
        let path =
            std::env::temp_dir().join(format!("tycho-shm-test-{}-{tag}.bin", std::process::id()));
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .expect("failed to create shm backing file");
        file.set_len(size as u64)
            .expect("failed to size shm backing file");
        let _ = std::fs::remove_file(&path);

        let pool = shm.create_pool(file.as_fd(), size as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            width,
            height,
            stride,
            wayland_client::protocol::wl_shm::Format::Argb8888,
            qh,
            (),
        );
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        (pool, buffer)
    }

    #[test]
    fn precommit_fullscreen_hidpi_resize_and_layer_render_order() {
        use smithay::backend::renderer::element::Element;
        use smithay::backend::renderer::test::DummyRenderer;
        use smithay::desktop::layer_map_for_output;
        use smithay::desktop::space::space_render_elements;
        use smithay::utils::{Logical, Point, Scale};
        use smithay::wayland::shell::wlr_layer::Layer;
        use wayland_protocols::xdg::shell::client::xdg_toplevel::State as ClientToplevelState;
        use wayland_protocols_wlr::layer_shell::v1::client::{
            zwlr_layer_shell_v1, zwlr_layer_surface_v1,
        };

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert in-process client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<ProtocolTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = ProtocolTestClient::default();

        sync_roundtrip(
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

        // 1. Pre-commit xdg_toplevel.set_fullscreen(None) before initial empty commit.
        let fs_surface = compositor.create_surface(&qh, ());
        let fs_xdg = wm_base.get_xdg_surface(&fs_surface, &qh, 1);
        let fs_toplevel = fs_xdg.get_toplevel(&qh, 1);
        fs_toplevel.set_app_id("app.fullscreen".to_string());
        fs_toplevel.set_fullscreen(None);
        fs_surface.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let first_fs_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.first())
            .expect("pre-commit fullscreen toplevel must receive initial configure");
        assert_eq!(
            (first_fs_cfg.width, first_fs_cfg.height),
            (DEFAULT_OUTPUT_WIDTH as i32, DEFAULT_OUTPUT_HEIGHT as i32)
        );
        assert!(
            first_fs_cfg
                .states
                .contains(&(ClientToplevelState::Fullscreen as u32)),
            "first configure must carry State::Fullscreen"
        );

        // Map a second tiled window so both fullscreen and tiled windows are present on resize.
        let tiled_surface = compositor.create_surface(&qh, ());
        let tiled_xdg = wm_base.get_xdg_surface(&tiled_surface, &qh, 2);
        let tiled_toplevel = tiled_xdg.get_toplevel(&qh, 2);
        tiled_toplevel.set_app_id("app.tiled".to_string());
        tiled_surface.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let fs_cfg_before_resize = client.toplevel_configures.get(&1).map_or(0, Vec::len);
        let tiled_cfg_before_resize = client.toplevel_configures.get(&2).map_or(0, Vec::len);

        // 2. HiDPI resize_output(3840, 2160, 2.0) -> logical 1920x1080, exactly 1 configure each.
        state.resize_output(3840, 2160, 2.0);
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(state.workspaces.output_dimensions(), (1920, 1080));

        let fs_cfgs = client
            .toplevel_configures
            .get(&1)
            .expect("fullscreen toplevel configures");
        let tiled_cfgs = client
            .toplevel_configures
            .get(&2)
            .expect("tiled toplevel configures");
        assert_eq!(
            fs_cfgs.len() - fs_cfg_before_resize,
            1,
            "fullscreen toplevel must receive exactly 1 configure on resize_output"
        );
        assert_eq!(
            tiled_cfgs.len() - tiled_cfg_before_resize,
            1,
            "tiled toplevel must receive exactly 1 configure on resize_output"
        );

        let fs_resized = fs_cfgs.last().expect("resized fullscreen configure");
        assert_eq!((fs_resized.width, fs_resized.height), (1920, 1080));
        assert!(
            fs_resized
                .states
                .contains(&(ClientToplevelState::Fullscreen as u32)),
            "fullscreen state must persist across HiDPI resize"
        );

        // Destroy the fullscreen window so only the tiled window remains in Space for part 3.
        fs_toplevel.destroy();
        fs_xdg.destroy();
        fs_surface.destroy();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        // 3. Map Layer::Background, tiled xdg_toplevel, and Layer::Overlay with committed wl_shm
        //    buffers and verify front-to-back render order + Background hit-testing.
        let tiled_cfg = client
            .toplevel_configures
            .get(&2)
            .and_then(|v| v.last())
            .cloned()
            .expect("tiled toplevel configure");
        let (tiled_w, tiled_h) = (tiled_cfg.width, tiled_cfg.height);
        let _tiled_buf = attach_shm_buffer(&shm, &tiled_surface, tiled_w, tiled_h, &qh, "tiled");

        let bg_surface = compositor.create_surface(&qh, ());
        let bg_layer = layer_shell.get_layer_surface(
            &bg_surface,
            None,
            zwlr_layer_shell_v1::Layer::Background,
            "tycho-wallpaper".to_string(),
            &qh,
            (),
        );
        bg_layer
            .set_anchor(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left);
        bg_layer.set_size(800, 600);
        bg_surface.commit();

        let overlay_surface = compositor.create_surface(&qh, ());
        let overlay_layer = layer_shell.get_layer_surface(
            &overlay_surface,
            None,
            zwlr_layer_shell_v1::Layer::Overlay,
            "tycho-osd".to_string(),
            &qh,
            (),
        );
        overlay_layer
            .set_anchor(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left);
        overlay_layer.set_size(200, 100);
        overlay_surface.commit();

        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let _bg_buf = attach_shm_buffer(&shm, &bg_surface, 800, 600, &qh, "bg");
        let _overlay_buf = attach_shm_buffer(&shm, &overlay_surface, 200, 100, &qh, "overlay");
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let mut renderer = DummyRenderer;
        let elements = space_render_elements(&mut renderer, [&state.space], &state.output, 1.0)
            .expect("space_render_elements must succeed");

        assert_eq!(
            elements.len(),
            3,
            "Overlay, Space window, and Background must each produce 1 render element"
        );
        let sizes: Vec<(i32, i32)> = elements
            .iter()
            .map(|elem| {
                let geo = elem.geometry(Scale::from(1.0));
                (geo.size.w, geo.size.h)
            })
            .collect();
        assert_eq!(
            sizes,
            vec![(200, 100), (tiled_w, tiled_h), (800, 600)],
            "render elements must be ordered front-to-back: Overlay, Space window, Background"
        );

        // Uncovered region inside Background (800x600) outside Overlay (200x100) and tiled window (480x540).
        let bg_wl_surface = {
            let map = layer_map_for_output(&state.output);
            let surface = map
                .layers_on(Layer::Background)
                .next()
                .expect("background layer must be mapped")
                .wl_surface()
                .clone();
            surface
        };
        let (hit_surface, _) = state
            .surface_under(Point::<f64, Logical>::from((700.0, 500.0)))
            .expect("surface_under must hit Background layer in uncovered region");
        assert_eq!(hit_surface, bg_wl_surface);
    }

    impl
        Dispatch<
            wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
            (),
        > for ProtocolTestClient
    {
        fn event(
            _state: &mut Self,
            _proxy: &wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
            _event: wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl
        Dispatch<
            wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1,
            (),
        > for ProtocolTestClient
    {
        fn event(
            state: &mut Self,
            _proxy: &wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1,
            event: wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::Event::PreferredScale {
                scale,
            } = event
            {
                state.preferred_scales.push(scale);
            }
        }
    }

    #[test]
    fn commit_delivers_initial_preferred_fractional_scale() {
        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );
        // Set 2.0x HiDPI output scale BEFORE the client creates a surface and commits.
        state.resize_output(3840, 2160, 2.0);

        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert in-process client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<ProtocolTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());

        let mut client = ProtocolTestClient::default();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let compositor = client
            .compositor
            .clone()
            .expect("wl_compositor must be advertised");
        let fractional_scale_manager = client
            .fractional_scale_manager
            .clone()
            .expect("wp_fractional_scale_manager_v1 must be advertised");

        let surface = compositor.create_surface(&qh, ());
        let _fractional_scale = fractional_scale_manager.get_fractional_scale(&surface, &qh, ());
        surface.commit();

        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert!(
            client.preferred_scales.contains(&240),
            "expected preferred_scale(240) from initial commit without a second resize_output, got {:?}",
            client.preferred_scales
        );
    }

    #[test]
    fn on_demand_layer_focus_persists_across_layer_commits_until_cleared() {
        use smithay::backend::input::ButtonState;
        use smithay::desktop::layer_map_for_output;
        use smithay::wayland::shell::wlr_layer::Layer;
        use wayland_protocols::xdg::shell::client::xdg_toplevel::State as ClientToplevelState;
        use wayland_protocols_wlr::layer_shell::v1::client::{
            zwlr_layer_shell_v1, zwlr_layer_surface_v1,
        };

        use crate::input::BTN_LEFT;

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert in-process client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<ProtocolTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());

        let mut client = ProtocolTestClient::default();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let compositor = client
            .compositor
            .clone()
            .expect("wl_compositor must be advertised");
        let shm = client.shm.clone().expect("wl_shm must be advertised");
        let wm_base = client
            .wm_base
            .clone()
            .expect("xdg_wm_base must be advertised");
        let layer_shell = client
            .layer_shell
            .clone()
            .expect("zwlr_layer_shell_v1 must be advertised");

        // Map a Space xdg_toplevel.
        let win_surface = compositor.create_surface(&qh, ());
        let win_xdg = wm_base.get_xdg_surface(&win_surface, &qh, 1u32);
        let win_toplevel = win_xdg.get_toplevel(&qh, 1u32);
        win_toplevel.set_app_id("org.example.window".to_string());
        win_surface.commit();

        // Map an OnDemand Top layer surface in the top-left 200x100 corner.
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

        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let win_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .cloned()
            .expect("toplevel must receive initial configure");
        let _win_buf = attach_shm_buffer(
            &shm,
            &win_surface,
            win_cfg.width.max(1),
            win_cfg.height.max(1),
            &qh,
            "ondemand-win",
        );
        let _layer_buf = attach_shm_buffer(&shm, &layer_wl, 200, 100, &qh, "ondemand-layer");
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        state.space.refresh();

        let toplevel_server_surface = state
            .space
            .elements()
            .next()
            .and_then(|w| w.toplevel().map(|t| t.wl_surface().clone()))
            .expect("Space must contain the mapped toplevel");
        let layer_server_surface = {
            let map = layer_map_for_output(&state.output);
            let surface = map
                .layers_on(Layer::Top)
                .next()
                .expect("Top layer must be mapped")
                .wl_surface()
                .clone();
            surface
        };

        let keyboard = state.seat.get_keyboard().expect("seat must have keyboard");
        assert_eq!(
            keyboard.current_focus().as_ref(),
            Some(&toplevel_server_surface),
            "initial keyboard focus must be the Space toplevel"
        );

        // 1. Click the OnDemand layer surface -> keyboard focus moves to layer, toplevel deactivated.
        state.handle_pointer_motion_logical((50.0, 50.0), 10);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 11);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 12);
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(
            keyboard.current_focus().as_ref(),
            Some(&layer_server_surface),
            "clicking OnDemand layer must focus the layer surface"
        );
        let latest_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel configure after layer focus");
        assert!(
            !latest_cfg
                .states
                .contains(&(ClientToplevelState::Activated as u32)),
            "Space toplevel must be deactivated while OnDemand layer holds focus"
        );

        // 2. Subsequent wl_surface.commit() on the OnDemand layer must NOT clear focus.
        layer_wl.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(
            keyboard.current_focus().as_ref(),
            Some(&layer_server_surface),
            "OnDemand layer focus must persist across subsequent layer commits"
        );

        // 3. Click the Space toplevel -> focus returns to toplevel (Activated).
        state.handle_pointer_motion_logical((500.0, 500.0), 20);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 21);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 22);
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(
            keyboard.current_focus().as_ref(),
            Some(&toplevel_server_surface),
            "clicking Space toplevel must return keyboard focus to the toplevel"
        );
        let latest_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel configure after clicking Space window");
        assert!(
            latest_cfg
                .states
                .contains(&(ClientToplevelState::Activated as u32)),
            "Space toplevel must be Activated after clicking it"
        );

        // 4. Click OnDemand layer again, then change interactivity to None + commit -> focus returns.
        state.handle_pointer_motion_logical((50.0, 50.0), 30);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 31);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 32);
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(
            keyboard.current_focus().as_ref(),
            Some(&layer_server_surface),
            "re-clicking OnDemand layer must focus it again"
        );

        layer_surf.set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
        layer_wl.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(
            keyboard.current_focus().as_ref(),
            Some(&toplevel_server_surface),
            "changing layer interactivity to None + commit must restore toplevel focus"
        );
        let latest_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel configure after interactivity None");
        assert!(
            latest_cfg
                .states
                .contains(&(ClientToplevelState::Activated as u32)),
            "Space toplevel must be Activated once OnDemand layer drops interactivity"
        );

        // 5. Re-enable OnDemand, focus layer, then destroy it -> focus returns to toplevel.
        layer_surf
            .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand);
        layer_wl.commit();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        state.handle_pointer_motion_logical((50.0, 50.0), 40);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 41);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 42);
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(
            keyboard.current_focus().as_ref(),
            Some(&layer_server_surface),
            "OnDemand layer must regain focus when clicked again"
        );

        layer_surf.destroy();
        layer_wl.destroy();
        sync_roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(
            keyboard.current_focus().as_ref(),
            Some(&toplevel_server_surface),
            "destroying OnDemand layer must restore keyboard focus to toplevel"
        );
        let latest_cfg = client
            .toplevel_configures
            .get(&1)
            .and_then(|v| v.last())
            .expect("toplevel configure after layer destroy");
        assert!(
            latest_cfg
                .states
                .contains(&(ClientToplevelState::Activated as u32)),
            "Space toplevel must be Activated after OnDemand layer is destroyed"
        );
    }
}
