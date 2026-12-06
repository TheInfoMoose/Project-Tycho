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

        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self
                .space
                .elements()
                .find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == &root))
                .cloned()
            {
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
        let _ = self.map_toplevel(surface);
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
        toplevel.send_configure();
    }

    fn request_mode(
        &mut self,
        toplevel: ToplevelSurface,
        _mode: zxdg_toplevel_decoration_v1::Mode,
    ) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        });
        toplevel.send_configure();
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|state| {
            state.decoration_mode = Some(zxdg_toplevel_decoration_v1::Mode::ServerSide);
        });
        toplevel.send_configure();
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

    #[test]
    fn layer_shell_exclusive_zone_shrinks_usable_area_and_resnaps_tiles() {
        use tycho_tiler::PixelRect;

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

        assert!(
            collector.interfaces.contains("zwlr_layer_shell_v1"),
            "missing required Wayland global `zwlr_layer_shell_v1`; advertised: {:?}",
            collector.interfaces
        );

        // Verify instant-snap usable-area recalculation on 5120x1440 with a top 32px exclusive zone.
        let mut state_display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            state_display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        let tile_id = state.allocate_tile_id();
        let initial_commits = state.workspaces.map_window(tile_id, "app.terminal", None);
        assert_eq!(
            initial_commits,
            vec![(
                tile_id,
                1,
                PixelRect {
                    x: 0,
                    y: 0,
                    width: 1280,
                    height: 720,
                }
            )]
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

        // Apply top 32px exclusive zone: usable = (0, 32, 5120, 1408).
        let shrunk_commits = state.sync_usable_area(0, 32, DEFAULT_OUTPUT_WIDTH, 1408);
        assert_eq!(
            state.workspaces.usable_area(),
            PixelRect {
                x: 0,
                y: 32,
                width: 5120,
                height: 1408,
            }
        );
        let snapped = state
            .workspaces
            .window_rect(tile_id)
            .expect("mapped tile should have a rect after exclusive zone");
        assert_eq!(
            snapped,
            PixelRect {
                x: 0,
                y: 32,
                width: 1280,
                height: 704,
            }
        );
        assert!(
            snapped.y >= 32,
            "tiled window must not overlap top exclusive zone y = 0..32"
        );
        assert_eq!(shrunk_commits, vec![(tile_id, 1, snapped)]);

        // Clear exclusive zone -> restore full 5120x1440 usable area and (0, 0, 1280, 720).
        let output = state.output.clone();
        let restored_commits = state.arrange_layers_and_resnap(&output);
        let restored = state
            .workspaces
            .window_rect(tile_id)
            .expect("mapped tile should have a rect after clearing exclusive zone");
        assert_eq!(
            restored,
            PixelRect {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            }
        );
        assert_eq!(restored_commits, vec![(tile_id, 1, restored)]);
        let _ = state_display.flush_clients();
    }
}
