use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::{
    layer_map_for_output, LayerSurface as DesktopLayerSurface, PopupKind, WindowSurfaceType,
};
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::Client;
use smithay::utils::Serial;
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler,
    CompositorState,
};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
};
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
        &client
            .get_data::<ClientState>()
            .expect("client missing ClientState")
            .compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);

        if let Some(toplevel) = self.take_pending_toplevel(surface) {
            let _ = self.map_toplevel(toplevel);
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
            let map = layer_map_for_output(&self.output);
            map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .cloned()
        };
        if let Some(layer) = committed_layer {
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
            let output = self.output.clone();
            let _ = self.arrange_layers_and_resnap(&output);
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

    fn focus_changed(&mut self, _seat: &Seat<Self>, _focused: Option<&Self::KeyboardFocus>) {}

    fn cursor_image(&mut self, _seat: &Seat<Self>, _image: CursorImageStatus) {}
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

    fn grab(&mut self, _surface: PopupSurface, _seat: WlSeat, _serial: Serial) {}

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
                for (id, _, rect) in commits {
                    self.apply_window_rect(id, rect);
                }
            }
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        if let Some(tile_id) = self.tile_id_for_surface(&surface) {
            if let Ok(commits) = self.workspaces.set_fullscreen(tile_id, false) {
                for (id, _, rect) in commits {
                    self.apply_window_rect(id, rect);
                }
            }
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
        let output = self.output.clone();
        let existing = {
            let map = layer_map_for_output(&output);
            let found = map
                .layers()
                .find(|layer| layer.layer_surface() == &surface)
                .cloned();
            found
        };
        if let Some(layer) = existing {
            let mut map = layer_map_for_output(&output);
            map.unmap_layer(&layer);
        }
        let _ = self.arrange_layers_and_resnap(&output);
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
        wm_base: Option<wayland_protocols::xdg::shell::client::xdg_wm_base::XdgWmBase>,
        layer_shell: Option<
            wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1,
        >,
        toplevel_configures: std::collections::HashMap<u32, Vec<ToplevelConfigure>>,
        layer_configures: Vec<(u32, u32)>,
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
}
