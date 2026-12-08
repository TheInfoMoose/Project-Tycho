//! `wp-tearing-control-v1` Wayland staging protocol support and fullscreen/session-lock
//! gated tearing eligibility evaluation for [`TychoCompositorState`].

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use smithay::reexports::wayland_server::backend::{ClientId, GlobalId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum, Weak,
};
use smithay::wayland::compositor::with_states;
use wayland_protocols::wp::tearing_control::v1::server::wp_tearing_control_manager_v1::{
    self, WpTearingControlManagerV1,
};
use wayland_protocols::wp::tearing_control::v1::server::wp_tearing_control_v1::{
    self, PresentationHint, WpTearingControlV1,
};

use crate::state::TychoCompositorState;

const TEARING_CONTROL_MANAGER_VERSION: u32 = 1;

/// Per-surface presentation hint negotiated via `wp-tearing-control-v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TearingHint {
    #[default]
    Vsync,
    Async,
}

#[derive(Debug, Default)]
struct SurfaceTearingState {
    active_control: Option<ObjectId>,
    pending_hint: TearingHint,
    committed_hint: TearingHint,
}

/// Per-resource user data attached to a `wp_tearing_control_v1` object.
pub struct TearingControlSurfaceData {
    surface: Weak<WlSurface>,
}

/// Owns the advertised `wp_tearing_control_manager_v1` (v1) Wayland global.
pub struct TearingControlManagerState {
    _global: GlobalId,
}

impl TearingControlManagerState {
    /// Registers the `wp_tearing_control_manager_v1` (v1) global on `display_handle`.
    pub fn new(display_handle: &DisplayHandle) -> Self {
        let global = display_handle
            .create_global::<TychoCompositorState, WpTearingControlManagerV1, ()>(
                TEARING_CONTROL_MANAGER_VERSION,
                (),
            );
        Self { _global: global }
    }
}

/// Atomically applies the surface's pending tearing presentation hint on
/// `wl_surface.commit` and returns the newly committed [`TearingHint`].
pub fn commit_tearing_hint(surface: &WlSurface) -> TearingHint {
    with_states(surface, |states| {
        states
            .data_map
            .get::<Mutex<SurfaceTearingState>>()
            .map(|cell| {
                let mut guard = cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.committed_hint = guard.pending_hint;
                guard.committed_hint
            })
            .unwrap_or_default()
    })
}

/// Returns the surface's currently committed [`TearingHint`] (defaults to [`TearingHint::Vsync`]).
pub fn surface_tearing_hint(surface: &WlSurface) -> TearingHint {
    with_states(surface, |states| {
        states
            .data_map
            .get::<Mutex<SurfaceTearingState>>()
            .map(|cell| {
                cell.lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .committed_hint
            })
            .unwrap_or_default()
    })
}

/// Evaluates whether the compositor may issue an asynchronous (tearing) page flip.
pub const fn evaluate_tearing_active(
    output_allow_tearing: bool,
    session_locked: bool,
    async_flip_supported: bool,
    active_surface_hint: TearingHint,
    surface_fullscreen: bool,
) -> bool {
    output_allow_tearing
        && !session_locked
        && async_flip_supported
        && surface_fullscreen
        && matches!(active_surface_hint, TearingHint::Async)
}

fn release_tearing_control(surface: &Weak<WlSurface>, control_id: &ObjectId) {
    if let Ok(wl_surface) = surface.upgrade() {
        with_states(&wl_surface, |states| {
            if let Some(cell) = states.data_map.get::<Mutex<SurfaceTearingState>>() {
                let mut guard = cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if guard.active_control.as_ref() == Some(control_id) {
                    guard.active_control = None;
                    guard.pending_hint = TearingHint::Vsync;
                }
            }
        });
    }
}

impl GlobalDispatch<WpTearingControlManagerV1, ()> for TychoCompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<WpTearingControlManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<WpTearingControlManagerV1, ()> for TychoCompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        resource: &WpTearingControlManagerV1,
        request: wp_tearing_control_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wp_tearing_control_manager_v1::Request::GetTearingControl { id, surface } => {
                let already_exists = with_states(&surface, |states| {
                    states.data_map.insert_if_missing_threadsafe(|| {
                        Mutex::new(SurfaceTearingState::default())
                    });
                    states
                        .data_map
                        .get::<Mutex<SurfaceTearingState>>()
                        .is_some_and(|cell| {
                            cell.lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .active_control
                                .is_some()
                        })
                });

                if already_exists {
                    resource.post_error(
                        wp_tearing_control_manager_v1::Error::TearingControlExists,
                        "wl_surface already has an active wp_tearing_control_v1 object",
                    );
                    return;
                }

                let control = data_init.init(
                    id,
                    TearingControlSurfaceData {
                        surface: surface.downgrade(),
                    },
                );
                let control_id = control.id();
                with_states(&surface, |states| {
                    if let Some(cell) = states.data_map.get::<Mutex<SurfaceTearingState>>() {
                        let mut guard =
                            cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard.active_control = Some(control_id);
                    }
                });
            }
            wp_tearing_control_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

impl Dispatch<WpTearingControlV1, TearingControlSurfaceData> for TychoCompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        resource: &WpTearingControlV1,
        request: wp_tearing_control_v1::Request,
        data: &TearingControlSurfaceData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wp_tearing_control_v1::Request::SetPresentationHint { hint } => {
                let parsed_hint = match hint {
                    WEnum::Value(PresentationHint::Async) => TearingHint::Async,
                    WEnum::Value(PresentationHint::Vsync) => TearingHint::Vsync,
                    WEnum::Value(_) | WEnum::Unknown(_) => return,
                };
                if let Ok(wl_surface) = data.surface.upgrade() {
                    with_states(&wl_surface, |states| {
                        states.data_map.insert_if_missing_threadsafe(|| {
                            Mutex::new(SurfaceTearingState::default())
                        });
                        if let Some(cell) = states.data_map.get::<Mutex<SurfaceTearingState>>() {
                            let mut guard =
                                cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                            guard.pending_hint = parsed_hint;
                        }
                    });
                }
            }
            wp_tearing_control_v1::Request::Destroy => {
                release_tearing_control(&data.surface, &resource.id());
            }
            _ => {}
        }
    }

    fn destroyed(
        _state: &mut Self,
        _client: ClientId,
        resource: &WpTearingControlV1,
        data: &TearingControlSurfaceData,
    ) {
        release_tearing_control(&data.surface, &resource.id());
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use smithay::reexports::wayland_server::{Display, Resource};
    use wayland_client::backend::WaylandError;
    use wayland_client::protocol::{wl_callback, wl_compositor, wl_registry, wl_surface};
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
    use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1, ext_session_lock_v1,
    };
    use wayland_protocols::wp::tearing_control::v1::client::{
        wp_tearing_control_manager_v1, wp_tearing_control_v1,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    use super::{evaluate_tearing_active, surface_tearing_hint, TearingHint};
    use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
    use crate::state::{ClientState, TychoCompositorState};

    #[derive(Default)]
    struct TearingTestClient {
        globals: HashSet<String>,
        compositor: Option<wl_compositor::WlCompositor>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        tearing_manager: Option<wp_tearing_control_manager_v1::WpTearingControlManagerV1>,
        lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for TearingTestClient {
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
                state.globals.insert(interface.clone());
                match interface.as_str() {
                    "wl_compositor" => {
                        state.compositor =
                            Some(registry.bind::<wl_compositor::WlCompositor, _, _>(
                                name,
                                version.min(4),
                                qh,
                                (),
                            ));
                    }
                    "xdg_wm_base" => {
                        state.wm_base = Some(registry.bind::<xdg_wm_base::XdgWmBase, _, _>(
                            name,
                            version.min(2),
                            qh,
                            (),
                        ));
                    }
                    "wp_tearing_control_manager_v1" => {
                        state.tearing_manager = Some(
                            registry
                                .bind::<wp_tearing_control_manager_v1::WpTearingControlManagerV1, _, _>(
                                    name,
                                    version.min(1),
                                    qh,
                                    (),
                                ),
                        );
                    }
                    "ext_session_lock_manager_v1" => {
                        state.lock_manager = Some(
                            registry
                                .bind::<ext_session_lock_manager_v1::ExtSessionLockManagerV1, _, _>(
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

    impl Dispatch<wl_compositor::WlCompositor, ()> for TearingTestClient {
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

    impl Dispatch<wl_surface::WlSurface, ()> for TearingTestClient {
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

    impl Dispatch<wl_callback::WlCallback, ()> for TearingTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &wl_callback::WlCallback,
            _event: wl_callback::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for TearingTestClient {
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

    impl Dispatch<xdg_surface::XdgSurface, ()> for TearingTestClient {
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

    impl Dispatch<xdg_toplevel::XdgToplevel, ()> for TearingTestClient {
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

    impl Dispatch<wp_tearing_control_manager_v1::WpTearingControlManagerV1, ()> for TearingTestClient {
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

    impl Dispatch<wp_tearing_control_v1::WpTearingControlV1, ()> for TearingTestClient {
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

    impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for TearingTestClient {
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

    impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for TearingTestClient {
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

    fn setup_compositor_and_client() -> (
        Display<TychoCompositorState>,
        TychoCompositorState,
        Connection,
        EventQueue<TearingTestClient>,
        TearingTestClient,
    ) {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("create Wayland display");
        let mut dh = display.handle();
        let mut state = TychoCompositorState::new(
            dh.clone(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        let (server_stream, client_stream) =
            UnixStream::pair().expect("create Wayland UnixStream pair");
        dh.insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("insert Wayland client");

        let conn = Connection::from_socket(client_stream).expect("connect Wayland client");
        let mut queue: EventQueue<TearingTestClient> = conn.new_event_queue();
        let qh = queue.handle();
        let mut client = TearingTestClient::default();

        let _registry = conn.display().get_registry(&qh, ());
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("initial registry roundtrip");
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("global bind roundtrip");

        assert!(
            client.globals.contains("wp_tearing_control_manager_v1"),
            "wp_tearing_control_manager_v1 global must be advertised"
        );

        (display, state, conn, queue, client)
    }

    fn roundtrip_with_server(
        display: &mut Display<TychoCompositorState>,
        state: &mut TychoCompositorState,
        queue: &mut EventQueue<TearingTestClient>,
        client: &mut TearingTestClient,
    ) -> Result<(), WaylandError> {
        let done = Arc::new(AtomicBool::new(false));
        let done_client = Arc::clone(&done);
        thread::scope(|scope| {
            let client_handle = scope.spawn(move || {
                let res = queue.roundtrip(client).map(|_| ()).map_err(|err| match err {
                    wayland_client::DispatchError::Backend(e) => e,
                    wayland_client::DispatchError::BadMessage {
                        sender_id,
                        interface,
                        opcode,
                    } => panic!(
                        "unexpected bad message: sender_id={sender_id}, interface={interface}, opcode={opcode}"
                    ),
                });
                done_client.store(true, Ordering::Release);
                res
            });

            while !done.load(Ordering::Acquire) {
                let _ = display.dispatch_clients(state);
                let _ = display.flush_clients();
                thread::sleep(Duration::from_millis(1));
            }
            let _ = display.dispatch_clients(state);
            let _ = display.flush_clients();

            client_handle.join().expect("client thread panicked")
        })
    }

    fn map_toplevel_surface(
        display: &mut Display<TychoCompositorState>,
        state: &mut TychoCompositorState,
        queue: &mut EventQueue<TearingTestClient>,
        client: &mut TearingTestClient,
    ) -> (
        wl_surface::WlSurface,
        xdg_surface::XdgSurface,
        xdg_toplevel::XdgToplevel,
    ) {
        let qh = queue.handle();
        let wl_surface = client
            .compositor
            .as_ref()
            .expect("wl_compositor bound")
            .create_surface(&qh, ());
        let xdg_surface = client
            .wm_base
            .as_ref()
            .expect("xdg_wm_base bound")
            .get_xdg_surface(&wl_surface, &qh, ());
        let toplevel = xdg_surface.get_toplevel(&qh, ());
        wl_surface.commit();
        roundtrip_with_server(display, state, queue, client).expect("map toplevel roundtrip");
        (wl_surface, xdg_surface, toplevel)
    }

    #[test]
    fn tearing_control_double_buffered_commit_and_destroy_reverts_on_commit() {
        let (mut display, mut state, _conn, mut queue, mut client) = setup_compositor_and_client();
        let (wl_surface, _xdg_surface, _toplevel) =
            map_toplevel_surface(&mut display, &mut state, &mut queue, &mut client);

        let focused = state
            .workspaces
            .focused_window()
            .expect("mapped toplevel must be focused");
        let server_surface = state
            .tile_to_window
            .get(&focused)
            .and_then(|w| w.toplevel())
            .expect("server toplevel exists")
            .wl_surface()
            .clone();

        assert_eq!(surface_tearing_hint(&server_surface), TearingHint::Vsync);

        let qh = queue.handle();
        let manager = client
            .tearing_manager
            .clone()
            .expect("wp_tearing_control_manager_v1 bound");
        let control = manager.get_tearing_control(&wl_surface, &qh, ());
        control.set_presentation_hint(wp_tearing_control_v1::PresentationHint::Async);
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("set_presentation_hint before commit");

        // Double-buffered: committed hint must remain Vsync until wl_surface.commit.
        assert_eq!(surface_tearing_hint(&server_surface), TearingHint::Vsync);

        wl_surface.commit();
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("commit Async hint");
        assert_eq!(surface_tearing_hint(&server_surface), TearingHint::Async);

        // Destroying tearing control reverts pending hint to Vsync on the NEXT commit.
        control.destroy();
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("destroy tearing control before commit");
        assert_eq!(surface_tearing_hint(&server_surface), TearingHint::Async);

        wl_surface.commit();
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("commit after destroy");
        assert_eq!(surface_tearing_hint(&server_surface), TearingHint::Vsync);

        // Re-creating a tearing control on the same surface must succeed after destroy.
        let control2 = manager.get_tearing_control(&wl_surface, &qh, ());
        control2.set_presentation_hint(wp_tearing_control_v1::PresentationHint::Async);
        wl_surface.commit();
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("re-created tearing control succeeds");
        assert_eq!(surface_tearing_hint(&server_surface), TearingHint::Async);
    }

    #[test]
    fn tearing_control_duplicate_raises_protocol_error() {
        let (mut display, mut state, _conn, mut queue, mut client) = setup_compositor_and_client();
        let qh = queue.handle();
        let wl_surface = client
            .compositor
            .as_ref()
            .expect("wl_compositor bound")
            .create_surface(&qh, ());
        let manager = client
            .tearing_manager
            .clone()
            .expect("wp_tearing_control_manager_v1 bound");

        let _control1 = manager.get_tearing_control(&wl_surface, &qh, ());
        let _control2 = manager.get_tearing_control(&wl_surface, &qh, ());

        let err = roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect_err("duplicate get_tearing_control must raise protocol error");

        match err {
            WaylandError::Protocol(proto_err) => {
                assert_eq!(
                    proto_err.code,
                    wp_tearing_control_manager_v1::Error::TearingControlExists as u32,
                    "expected TearingControlExists protocol error code"
                );
                assert_eq!(proto_err.object_interface, "wp_tearing_control_manager_v1");
            }
            other => panic!("expected WaylandError::Protocol, got {other:?}"),
        }
    }

    #[test]
    fn tearing_control_inert_after_surface_destroy_is_safe() {
        let (mut display, mut state, _conn, mut queue, mut client) = setup_compositor_and_client();
        let qh = queue.handle();
        let wl_surface = client
            .compositor
            .as_ref()
            .expect("wl_compositor bound")
            .create_surface(&qh, ());
        let manager = client
            .tearing_manager
            .clone()
            .expect("wp_tearing_control_manager_v1 bound");

        let control = manager.get_tearing_control(&wl_surface, &qh, ());
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("create tearing control");

        // Destroy the wl_surface first, then interact with the now-inert tearing control.
        wl_surface.destroy();
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("destroy wl_surface");

        control.set_presentation_hint(wp_tearing_control_v1::PresentationHint::Async);
        control.destroy();
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("inert tearing control requests must succeed without protocol error");
    }

    #[test]
    fn tearing_eligibility_respects_fullscreen_lock_and_capability() {
        // Pure evaluator matrix.
        assert!(evaluate_tearing_active(
            true,
            false,
            true,
            TearingHint::Async,
            true
        ));
        assert!(!evaluate_tearing_active(
            false,
            false,
            true,
            TearingHint::Async,
            true
        ));
        assert!(!evaluate_tearing_active(
            true,
            true,
            true,
            TearingHint::Async,
            true
        ));
        assert!(!evaluate_tearing_active(
            true,
            false,
            false,
            TearingHint::Async,
            true
        ));
        assert!(!evaluate_tearing_active(
            true,
            false,
            true,
            TearingHint::Vsync,
            true
        ));
        assert!(!evaluate_tearing_active(
            true,
            false,
            true,
            TearingHint::Async,
            false
        ));

        // End-to-end compositor state check with real Wayland toplevel + session lock.
        let (mut display, mut state, _conn, mut queue, mut client) = setup_compositor_and_client();
        let (wl_surface, _xdg_surface, _toplevel) =
            map_toplevel_surface(&mut display, &mut state, &mut queue, &mut client);

        let focused = state
            .workspaces
            .focused_window()
            .expect("mapped toplevel must be focused");
        let server_surface = state
            .tile_to_window
            .get(&focused)
            .and_then(|w| w.toplevel())
            .expect("server toplevel exists")
            .wl_surface()
            .clone();
        assert!(server_surface.is_alive());

        let qh = queue.handle();
        let manager = client
            .tearing_manager
            .clone()
            .expect("wp_tearing_control_manager_v1 bound");
        let control = manager.get_tearing_control(&wl_surface, &qh, ());
        control.set_presentation_hint(wp_tearing_control_v1::PresentationHint::Async);
        wl_surface.commit();
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("commit Async hint on tiled window");

        // Tiled window: tearing MUST NOT activate even with Async hint.
        assert_eq!(
            state.active_tearing_surface_hint(),
            (TearingHint::Vsync, false)
        );
        assert!(!state.should_tear_next_frame(true, true));

        // Floating window: tearing MUST NOT activate.
        let _ = state.workspaces.toggle_floating(focused);
        assert_eq!(
            state.active_tearing_surface_hint(),
            (TearingHint::Vsync, false)
        );
        assert!(!state.should_tear_next_frame(true, true));

        // Fullscreen window + Async hint: tearing activates iff output allows & driver supports.
        let _ = state.workspaces.set_fullscreen(focused, true);
        assert_eq!(
            state.active_tearing_surface_hint(),
            (TearingHint::Async, true)
        );
        assert!(state.should_tear_next_frame(true, true));
        assert!(!state.should_tear_next_frame(false, true));
        assert!(!state.should_tear_next_frame(true, false));

        // Session locked via ext-session-lock-v1: tearing MUST be suppressed.
        let lock_manager = client
            .lock_manager
            .clone()
            .expect("ext_session_lock_manager_v1 bound");
        let lock = lock_manager.lock(&qh, ());
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("lock session");
        assert!(state.is_session_locked());
        assert_eq!(
            state.active_tearing_surface_hint(),
            (TearingHint::Vsync, false)
        );
        assert!(!state.should_tear_next_frame(true, true));

        // Unlocking restores fullscreen tearing eligibility.
        state.confirm_pending_session_lock();
        lock.unlock_and_destroy();
        roundtrip_with_server(&mut display, &mut state, &mut queue, &mut client)
            .expect("unlock session");
        assert!(!state.is_session_locked());
        assert!(state.should_tear_next_frame(true, true));
    }
}
