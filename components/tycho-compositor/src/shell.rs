use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::PopupKind;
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
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgPopupSurfaceData, XdgShellHandler,
    XdgShellState, XdgToplevelSurfaceData,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::{
    delegate_compositor, delegate_data_device, delegate_output, delegate_seat, delegate_shm,
    delegate_xdg_decoration, delegate_xdg_shell,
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

delegate_compositor!(TychoCompositorState);
delegate_shm!(TychoCompositorState);
delegate_output!(TychoCompositorState);
delegate_seat!(TychoCompositorState);
delegate_data_device!(TychoCompositorState);
delegate_xdg_shell!(TychoCompositorState);
delegate_xdg_decoration!(TychoCompositorState);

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
}
