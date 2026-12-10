//! `wlr-output-power-management-unstable-v1` (`zwlr_output_power_manager_v1`)
//! protocol support for per-output DPMS power control (`On` / `Off`).

use std::collections::HashMap;
use std::sync::Mutex;

use smithay::output::Output;
use smithay::reexports::wayland_server::backend::{ClientId, GlobalId};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};
use wayland_protocols_wlr::output_power_management::v1::server::zwlr_output_power_manager_v1::{
    self, ZwlrOutputPowerManagerV1,
};
use wayland_protocols_wlr::output_power_management::v1::server::zwlr_output_power_v1::{
    self, ZwlrOutputPowerV1,
};

use crate::state::TychoCompositorState;

const OUTPUT_POWER_MANAGER_VERSION: u32 = 1;

/// Per-output display power mode controlled via `zwlr_output_power_management_v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OutputPowerMode {
    /// Display output is powered on (normal scanout).
    #[default]
    On,
    /// Display output is powered off (DPMS blanked / CRTC inactive).
    Off,
}

impl OutputPowerMode {
    const fn to_protocol(self) -> zwlr_output_power_v1::Mode {
        match self {
            Self::On => zwlr_output_power_v1::Mode::On,
            Self::Off => zwlr_output_power_v1::Mode::Off,
        }
    }
}

/// Per-resource user data attached to a `zwlr_output_power_v1` object.
pub struct OutputPowerResourceData {
    output_name: Mutex<Option<String>>,
}

impl OutputPowerResourceData {
    fn inert() -> Self {
        Self {
            output_name: Mutex::new(None),
        }
    }

    fn active(output_name: String) -> Self {
        Self {
            output_name: Mutex::new(Some(output_name)),
        }
    }

    fn output_name(&self) -> Option<String> {
        self.output_name
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn take_output_name(&self) -> Option<String> {
        self.output_name
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

/// Owns the advertised `zwlr_output_power_manager_v1` (v1) Wayland global and
/// enforces exclusive per-output controller ownership.
pub struct OutputPowerManagerState {
    _global: GlobalId,
    active_controllers: HashMap<String, ZwlrOutputPowerV1>,
}

impl OutputPowerManagerState {
    /// Registers the `zwlr_output_power_manager_v1` (v1) global on `display_handle`.
    pub fn new(display_handle: &DisplayHandle) -> Self {
        let global = display_handle
            .create_global::<TychoCompositorState, ZwlrOutputPowerManagerV1, ()>(
                OUTPUT_POWER_MANAGER_VERSION,
                (),
            );
        Self {
            _global: global,
            active_controllers: HashMap::new(),
        }
    }

    fn has_live_controller(&mut self, output_name: &str) -> bool {
        if let Some(existing) = self.active_controllers.get(output_name) {
            if existing.is_alive() {
                return true;
            }
            self.active_controllers.remove(output_name);
        }
        false
    }

    fn is_active_controller(&self, output_name: &str, resource: &ZwlrOutputPowerV1) -> bool {
        self.active_controllers
            .get(output_name)
            .is_some_and(|active| active.id() == resource.id())
    }

    fn register_controller(&mut self, output_name: String, resource: ZwlrOutputPowerV1) {
        self.active_controllers.insert(output_name, resource);
    }

    fn release_controller(&mut self, output_name: &str, resource: &ZwlrOutputPowerV1) {
        if self.is_active_controller(output_name, resource) {
            self.active_controllers.remove(output_name);
        }
    }

    /// Notifies any live `zwlr_output_power_v1` controller bound to `output_name`
    /// that the output was removed, sending `failed` and marking it inert.
    pub fn notify_output_removed(&mut self, output_name: &str) {
        if let Some(controller) = self.active_controllers.remove(output_name) {
            if let Some(data) = controller.data::<OutputPowerResourceData>() {
                let _ = data.take_output_name();
            }
            if controller.is_alive() {
                controller.failed();
            }
        }
    }
}

fn release_power_controller(
    state: &mut TychoCompositorState,
    resource: &ZwlrOutputPowerV1,
    data: &OutputPowerResourceData,
) {
    if let Some(name) = data.take_output_name() {
        state.output_power_state.release_controller(&name, resource);
    }
}

impl GlobalDispatch<ZwlrOutputPowerManagerV1, ()> for TychoCompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrOutputPowerManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrOutputPowerManagerV1, ()> for TychoCompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &ZwlrOutputPowerManagerV1,
        request: zwlr_output_power_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_output_power_manager_v1::Request::GetOutputPower { id, output } => {
                let active_match = Output::from_resource(&output).and_then(|out| {
                    if state.active_outputs().iter().any(|active| active == &out) {
                        let name = out.name();
                        state.output_power_mode(&name).map(|mode| (name, mode))
                    } else {
                        None
                    }
                });

                let Some((output_name, current_mode)) = active_match else {
                    let inert = data_init.init(id, OutputPowerResourceData::inert());
                    inert.failed();
                    return;
                };

                if state.output_power_state.has_live_controller(&output_name) {
                    let inert = data_init.init(id, OutputPowerResourceData::inert());
                    inert.failed();
                    return;
                }

                let power =
                    data_init.init(id, OutputPowerResourceData::active(output_name.clone()));
                state
                    .output_power_state
                    .register_controller(output_name, power.clone());
                power.mode(current_mode.to_protocol());
            }
            zwlr_output_power_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

impl Dispatch<ZwlrOutputPowerV1, OutputPowerResourceData> for TychoCompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwlrOutputPowerV1,
        request: zwlr_output_power_v1::Request,
        data: &OutputPowerResourceData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_output_power_v1::Request::SetMode { mode } => {
                let target_mode = match mode {
                    WEnum::Value(zwlr_output_power_v1::Mode::On) => OutputPowerMode::On,
                    WEnum::Value(zwlr_output_power_v1::Mode::Off) => OutputPowerMode::Off,
                    WEnum::Value(_) | WEnum::Unknown(_) => {
                        resource.post_error(
                            zwlr_output_power_v1::Error::InvalidMode,
                            "invalid zwlr_output_power_v1 mode",
                        );
                        return;
                    }
                };

                let Some(output_name) = data.output_name() else {
                    return;
                };

                if !state
                    .output_power_state
                    .is_active_controller(&output_name, resource)
                {
                    let _ = data.take_output_name();
                    return;
                }

                let Some(prev_mode) = state.output_power_mode(&output_name) else {
                    let _ = data.take_output_name();
                    state
                        .output_power_state
                        .release_controller(&output_name, resource);
                    resource.failed();
                    return;
                };

                if state.set_output_power_mode(&output_name, target_mode) {
                    resource.mode(target_mode.to_protocol());
                    if prev_mode != OutputPowerMode::On && target_mode == OutputPowerMode::On {
                        state.request_redraw();
                    }
                }
            }
            zwlr_output_power_v1::Request::Destroy => {
                release_power_controller(state, resource, data);
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Self,
        _client: ClientId,
        resource: &ZwlrOutputPowerV1,
        data: &OutputPowerResourceData,
    ) {
        release_power_controller(state, resource, data);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;

    use smithay::reexports::wayland_server::Display;
    use tycho_tiler::{AspectProfile, PixelRect};
    use wayland_client::backend::protocol::{Argument, Message};
    use wayland_client::backend::WaylandError;
    use wayland_client::protocol::{wl_output, wl_registry};
    use wayland_client::{
        Connection, Dispatch, DispatchError, EventQueue, Proxy, QueueHandle, WEnum,
    };
    use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1, ext_session_lock_v1,
    };
    use wayland_protocols_wlr::output_power_management::v1::client::{
        zwlr_output_power_manager_v1, zwlr_output_power_v1,
    };

    use super::OutputPowerMode;
    use crate::output_config::{ResolvedOutput, VrrMode};
    use crate::state::{ClientState, TychoCompositorState};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum PowerEvent {
        Mode(OutputPowerMode),
        Failed,
    }

    #[derive(Default)]
    struct PowerTestClient {
        power_manager: Option<zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1>,
        lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
        outputs_by_global: HashMap<u32, wl_output::WlOutput>,
        output_names: HashMap<u32, String>,
        events_by_tag: HashMap<u32, Vec<PowerEvent>>,
        session_locked: bool,
    }

    impl PowerTestClient {
        fn output_named(&self, target: &str) -> Option<wl_output::WlOutput> {
            self.output_names.iter().find_map(|(global_id, name)| {
                (name == target)
                    .then(|| self.outputs_by_global.get(global_id).cloned())
                    .flatten()
            })
        }

        fn take_events(&mut self, tag: u32) -> Vec<PowerEvent> {
            self.events_by_tag.remove(&tag).unwrap_or_default()
        }
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for PowerTestClient {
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
                    "wl_output" => {
                        let out = registry.bind::<wl_output::WlOutput, _, _>(
                            name,
                            version.min(4),
                            qh,
                            name,
                        );
                        state.outputs_by_global.insert(name, out);
                    }
                    "zwlr_output_power_manager_v1" => {
                        state.power_manager = Some(
                            registry
                                .bind::<zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1, _, _>(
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

    impl Dispatch<wl_output::WlOutput, u32> for PowerTestClient {
        fn event(
            state: &mut Self,
            _proxy: &wl_output::WlOutput,
            event: wl_output::Event,
            global_name: &u32,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wl_output::Event::Name { name } = event {
                state.output_names.insert(*global_name, name);
            }
        }
    }

    impl Dispatch<zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1, ()> for PowerTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1,
            _event: zwlr_output_power_manager_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<zwlr_output_power_v1::ZwlrOutputPowerV1, u32> for PowerTestClient {
        fn event(
            state: &mut Self,
            _proxy: &zwlr_output_power_v1::ZwlrOutputPowerV1,
            event: zwlr_output_power_v1::Event,
            tag: &u32,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            let recorded = match event {
                zwlr_output_power_v1::Event::Mode {
                    mode: WEnum::Value(zwlr_output_power_v1::Mode::On),
                } => PowerEvent::Mode(OutputPowerMode::On),
                zwlr_output_power_v1::Event::Mode {
                    mode: WEnum::Value(zwlr_output_power_v1::Mode::Off),
                } => PowerEvent::Mode(OutputPowerMode::Off),
                zwlr_output_power_v1::Event::Failed => PowerEvent::Failed,
                _ => return,
            };
            state.events_by_tag.entry(*tag).or_default().push(recorded);
        }
    }

    impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for PowerTestClient {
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

    impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for PowerTestClient {
        fn event(
            state: &mut Self,
            _proxy: &ext_session_lock_v1::ExtSessionLockV1,
            event: ext_session_lock_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if matches!(event, ext_session_lock_v1::Event::Locked) {
                state.session_locked = true;
            }
        }
    }

    struct ConnectedClient {
        conn: Connection,
        queue: EventQueue<PowerTestClient>,
        state: PowerTestClient,
    }

    impl ConnectedClient {
        fn connect(display: &mut Display<TychoCompositorState>) -> Self {
            let (server_stream, client_stream) = UnixStream::pair().expect("unix stream pair");
            display
                .handle()
                .insert_client(server_stream, Arc::new(ClientState::default()))
                .expect("insert client");
            let conn = Connection::from_socket(client_stream).expect("client connection");
            let queue = conn.new_event_queue::<PowerTestClient>();
            let qh = queue.handle();
            let _registry = conn.display().get_registry(&qh, ());
            Self {
                conn,
                queue,
                state: PowerTestClient::default(),
            }
        }

        fn flush_and_read(&mut self) -> Result<(), WaylandError> {
            self.conn.flush()?;
            if let Some(guard) = self.conn.prepare_read() {
                match guard.read() {
                    Ok(_) => {}
                    Err(WaylandError::Io(err)) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(err) => return Err(err),
                }
            }
            match self.queue.dispatch_pending(&mut self.state) {
                Ok(_) => Ok(()),
                Err(DispatchError::Backend(err)) => Err(err),
                Err(DispatchError::BadMessage {
                    sender_id,
                    interface,
                    opcode,
                }) => panic!(
                    "unexpected client BadMessage: sender={sender_id} interface={interface} opcode={opcode}"
                ),
            }
        }
    }

    fn pump_server_and_clients(
        display: &mut Display<TychoCompositorState>,
        server_state: &mut TychoCompositorState,
        clients: &mut [&mut ConnectedClient],
    ) {
        for _ in 0..8 {
            for client in clients.iter_mut() {
                let _ = client.conn.flush();
            }
            display
                .dispatch_clients(server_state)
                .expect("server dispatch");
            display.flush_clients().expect("server flush");
            for client in clients.iter_mut() {
                client.flush_and_read().expect("client dispatch");
            }
        }
    }

    fn resolved_output(connector: &str, x: i32) -> ResolvedOutput {
        ResolvedOutput {
            connector: connector.to_string(),
            physical_px: (1920, 1080),
            refresh_mhz: 120_000,
            scale: 1.0,
            logical_rect: PixelRect {
                x,
                y: 0,
                width: 1920,
                height: 1080,
            },
            aspect_profile: AspectProfile::Standard16x9,
            vrr: VrrMode::Off,
            allow_tearing: false,
        }
    }

    #[test]
    fn wlr_output_power_management_toggles_per_output_enforces_exclusivity_and_disconnect_failed() {
        let mut display: Display<TychoCompositorState> = Display::new().expect("display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);

        let dp1 = resolved_output("DP-1", 0);
        let hdmi1 = resolved_output("HDMI-A-1", 1920);
        state.apply_resolved_outputs(&[dp1, hdmi1.clone()]);

        assert_eq!(state.output_power_mode("DP-1"), Some(OutputPowerMode::On));
        assert_eq!(
            state.output_power_mode("HDMI-A-1"),
            Some(OutputPowerMode::On)
        );

        let mut client_a = ConnectedClient::connect(&mut display);
        let mut client_b = ConnectedClient::connect(&mut display);
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );

        let a_mgr = client_a
            .state
            .power_manager
            .clone()
            .expect("client A zwlr_output_power_manager_v1");
        let a_dp1 = client_a
            .state
            .output_named("DP-1")
            .expect("client A DP-1 wl_output");
        let b_mgr = client_b
            .state
            .power_manager
            .clone()
            .expect("client B zwlr_output_power_manager_v1");
        let b_dp1 = client_b
            .state
            .output_named("DP-1")
            .expect("client B DP-1 wl_output");

        // Client A acquires DP-1 -> receives initial Mode::On.
        let a_power = a_mgr.get_output_power(&a_dp1, &client_a.queue.handle(), 1);
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert_eq!(
            client_a.state.take_events(1),
            vec![PowerEvent::Mode(OutputPowerMode::On)]
        );

        // Client A toggles DP-1 Off -> HDMI-A-1 remains On.
        a_power.set_mode(zwlr_output_power_v1::Mode::Off);
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert_eq!(
            client_a.state.take_events(1),
            vec![PowerEvent::Mode(OutputPowerMode::Off)]
        );
        assert_eq!(state.output_power_mode("DP-1"), Some(OutputPowerMode::Off));
        assert_eq!(
            state.output_power_mode("HDMI-A-1"),
            Some(OutputPowerMode::On)
        );

        // While Client A holds DP-1, Client B requests get_output_power on DP-1 -> immediate Failed.
        let b_contested = b_mgr.get_output_power(&b_dp1, &client_b.queue.handle(), 2);
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert_eq!(client_b.state.take_events(2), vec![PowerEvent::Failed]);

        // Client B's inert object cannot alter DP-1.
        b_contested.set_mode(zwlr_output_power_v1::Mode::On);
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert_eq!(state.output_power_mode("DP-1"), Some(OutputPowerMode::Off));
        assert!(client_a.state.take_events(1).is_empty());
        assert!(client_b.state.take_events(2).is_empty());
        b_contested.destroy();

        // Client A destroys its zwlr_output_power_v1 -> DP-1 stays Off across one-shot client exit.
        a_power.destroy();
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert_eq!(state.output_power_mode("DP-1"), Some(OutputPowerMode::Off));

        // Client B re-acquires DP-1 -> receives initial Mode::Off.
        let b_power = b_mgr.get_output_power(&b_dp1, &client_b.queue.handle(), 3);
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert_eq!(
            client_b.state.take_events(3),
            vec![PowerEvent::Mode(OutputPowerMode::Off)]
        );

        // Lock the session via ext-session-lock-v1 and confirm Client B can still power DP-1 On.
        let lock_mgr = client_a
            .state
            .lock_manager
            .clone()
            .expect("ext_session_lock_manager_v1");
        let _session_lock = lock_mgr.lock(&client_a.queue.handle(), ());
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert!(state.is_session_locked());

        let _ = state.take_needs_redraw();
        b_power.set_mode(zwlr_output_power_v1::Mode::On);
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert_eq!(
            client_b.state.take_events(3),
            vec![PowerEvent::Mode(OutputPowerMode::On)]
        );
        assert_eq!(state.output_power_mode("DP-1"), Some(OutputPowerMode::On));
        assert!(state.needs_redraw());
        assert!(state.is_session_locked());

        // Removing DP-1 via apply_resolved_outputs immediately emits Event::Failed to Client B.
        state.apply_resolved_outputs(&[hdmi1]);
        pump_server_and_clients(
            &mut display,
            &mut state,
            &mut [&mut client_a, &mut client_b],
        );
        assert_eq!(client_b.state.take_events(3), vec![PowerEvent::Failed]);
        assert_eq!(state.output_power_mode("DP-1"), None);
    }

    #[test]
    fn wlr_output_power_invalid_mode_posts_protocol_error() {
        let mut display: Display<TychoCompositorState> = Display::new().expect("display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);
        state.apply_resolved_outputs(&[resolved_output("DP-1", 0)]);

        let mut client = ConnectedClient::connect(&mut display);
        pump_server_and_clients(&mut display, &mut state, &mut [&mut client]);

        let mgr = client
            .state
            .power_manager
            .clone()
            .expect("zwlr_output_power_manager_v1");
        let dp1 = client.state.output_named("DP-1").expect("DP-1 wl_output");
        let power = mgr.get_output_power(&dp1, &client.queue.handle(), 1);
        pump_server_and_clients(&mut display, &mut state, &mut [&mut client]);
        assert_eq!(
            client.state.take_events(1),
            vec![PowerEvent::Mode(OutputPowerMode::On)]
        );

        // Send raw zwlr_output_power_v1.set_mode (opcode 0) with invalid discriminant 99.
        client
            .conn
            .backend()
            .send_request(
                Message {
                    sender_id: power.id(),
                    opcode: 0,
                    args: [Argument::Uint(99)].into_iter().collect(),
                },
                None,
                None,
            )
            .expect("send raw invalid set_mode");
        let _ = client.conn.flush();

        display
            .dispatch_clients(&mut state)
            .expect("server dispatch invalid mode");
        display
            .flush_clients()
            .expect("server flush protocol error");

        let err = client
            .flush_and_read()
            .expect_err("expected InvalidMode protocol error");
        match err {
            WaylandError::Protocol(proto_err) => {
                assert_eq!(
                    proto_err.code,
                    zwlr_output_power_v1::Error::InvalidMode as u32
                );
                assert_eq!(proto_err.object_interface, "zwlr_output_power_v1");
            }
            other => panic!("expected WaylandError::Protocol, got {other:?}"),
        }
    }
}
