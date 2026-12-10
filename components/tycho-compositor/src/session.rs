//! Session lock (`ext-session-lock-v1`), idle notification (`ext-idle-notify-v1`),
//! primary selection (`zwp_primary_selection_device_manager_v1`), and clipboard/primary
//! data-control (`zwlr_data_control_manager_v1`, `ext-data-control-v1`) protocol handlers
//! for [`TychoCompositorState`].

use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState};
use smithay::wayland::selection::ext_data_control;
use smithay::wayland::selection::primary_selection::{
    PrimarySelectionHandler, PrimarySelectionState,
};
use smithay::wayland::selection::wlr_data_control;
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};
use smithay::{
    delegate_data_control, delegate_ext_data_control, delegate_idle_notify,
    delegate_primary_selection, delegate_session_lock,
};

use crate::state::TychoCompositorState;

/// Lifecycle state of `ext-session-lock-v1` on the compositor.
#[derive(Debug, Default)]
pub enum SessionLockStatus {
    /// Normal unlocked desktop session.
    #[default]
    Unlocked,
    /// A lock request has been accepted and is awaiting compositor confirmation
    /// (`SessionLocker::lock`) after clearing normal focus and scheduling a lock frame.
    Locking(SessionLocker),
    /// The lock has been confirmed (`ext_session_lock_v1.locked` emitted).
    Locked,
}

impl SessionLockStatus {
    /// Returns `true` when the session is either transitioning to locked or locked.
    pub fn is_locked(&self) -> bool {
        !matches!(self, Self::Unlocked)
    }
}

impl SessionLockHandler for TychoCompositorState {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.session_lock_manager_state
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        if self.is_session_locked() {
            drop(confirmation);
            return;
        }
        self.session_lock_status = SessionLockStatus::Locking(confirmation);
        self.clear_session_lock_interrupted_state();
        self.refresh_keyboard_focus();
        self.request_redraw();
    }

    fn unlock(&mut self) {
        self.session_lock_status = SessionLockStatus::Unlocked;
        self.lock_surfaces.clear();
        self.clear_session_lock_interrupted_state();
        self.refresh_keyboard_focus();
        self.request_redraw();
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        if !self.is_session_locked() {
            return;
        }
        let target_output = Output::from_resource(&output).unwrap_or_else(|| self.output.clone());
        let output_name = target_output.name();
        let (logical_w, logical_h) = if let Some(rect) = self.output_logical_rect(&output_name) {
            (rect.width, rect.height)
        } else if output_name == self.output.name() {
            self.workspaces.output_dimensions()
        } else {
            let scale = target_output.current_scale().fractional_scale();
            let effective_scale = if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            };
            match target_output.current_mode() {
                Some(mode) => (
                    ((mode.size.w.max(1) as f64) / effective_scale)
                        .round()
                        .max(1.0) as u32,
                    ((mode.size.h.max(1) as f64) / effective_scale)
                        .round()
                        .max(1.0) as u32,
                ),
                None => self.workspaces.output_dimensions(),
            }
        };

        surface.with_pending_state(|state| {
            state.size = Some((logical_w, logical_h).into());
        });
        let wl_surface = surface.wl_surface().clone();
        self.lock_surfaces.insert(output_name, surface);
        self.sync_surface_fractional_scale(&wl_surface);
        self.refresh_keyboard_focus();
        self.request_redraw();
    }
}

impl IdleNotifierHandler for TychoCompositorState {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        self.idle_notifier_state
            .as_mut()
            .expect("idle_notifier_state initialized when ext_idle_notifier_v1 global is active")
    }
}

impl PrimarySelectionHandler for TychoCompositorState {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary_selection_state
    }
}

impl wlr_data_control::DataControlHandler for TychoCompositorState {
    fn data_control_state(&self) -> &wlr_data_control::DataControlState {
        &self.wlr_data_control_state
    }
}

impl ext_data_control::DataControlHandler for TychoCompositorState {
    fn data_control_state(&self) -> &ext_data_control::DataControlState {
        &self.ext_data_control_state
    }
}

delegate_session_lock!(TychoCompositorState);
delegate_idle_notify!(TychoCompositorState);
delegate_primary_selection!(TychoCompositorState);
delegate_data_control!(TychoCompositorState);
delegate_ext_data_control!(TychoCompositorState);

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::fs;
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use smithay::backend::input::{ButtonState, KeyState, TouchSlot};
    use smithay::input::keyboard::Keycode;
    use smithay::reexports::wayland_server::{Display, Resource};
    use wayland_client::protocol::{
        wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager,
        wl_data_offer, wl_data_source, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm,
        wl_shm_pool, wl_surface, wl_touch,
    };
    use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
    use wayland_protocols::ext::data_control::v1::client::{
        ext_data_control_device_v1, ext_data_control_manager_v1, ext_data_control_offer_v1,
        ext_data_control_source_v1,
    };
    use wayland_protocols::ext::idle_notify::v1::client::{
        ext_idle_notification_v1, ext_idle_notifier_v1,
    };
    use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1,
    };
    use wayland_protocols::wp::fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
    };
    use wayland_protocols::wp::primary_selection::zv1::client::{
        zwp_primary_selection_device_manager_v1, zwp_primary_selection_device_v1,
        zwp_primary_selection_offer_v1, zwp_primary_selection_source_v1,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
    use wayland_protocols_wlr::data_control::v1::client::{
        zwlr_data_control_device_v1, zwlr_data_control_manager_v1, zwlr_data_control_offer_v1,
        zwlr_data_control_source_v1,
    };

    use crate::input::CompositorAction;
    use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
    use crate::state::{init_headless_compositor, ClientState, TychoCompositorState};

    const XKB_SUPER_L: u32 = 125 + 8;
    const XKB_SHIFT_L: u32 = 42 + 8;
    const XKB_Q: u32 = 16 + 8;
    const XKB_W: u32 = 17 + 8;
    const XKB_RIGHT: u32 = 106 + 8;
    const BTN_LEFT: u32 = 0x110;

    fn parse_toplevel_states(bytes: &[u8]) -> Vec<u32> {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_ne_bytes)
            .collect()
    }

    #[derive(Default)]
    struct TestClient {
        globals: HashSet<String>,
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        output: Option<wl_output::WlOutput>,
        outputs: HashMap<u32, (wl_output::WlOutput, Option<String>)>,
        seat: Option<wl_seat::WlSeat>,
        lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
        fractional_scale_manager:
            Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
        idle_notifier: Option<ext_idle_notifier_v1::ExtIdleNotifierV1>,
        data_device_manager: Option<wl_data_device_manager::WlDataDeviceManager>,
        primary_selection_manager:
            Option<zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1>,
        wlr_data_control_manager: Option<zwlr_data_control_manager_v1::ZwlrDataControlManagerV1>,
        ext_data_control_manager: Option<ext_data_control_manager_v1::ExtDataControlManagerV1>,

        toplevel_states: Vec<Vec<u32>>,
        lock_locked_count: usize,
        lock_finished_count: usize,
        lock_surface_configures: Vec<(u32, u32)>,
        preferred_scales: Vec<u32>,

        pointer_enter_count: usize,
        pointer_leave_count: usize,
        pointer_buttons: Vec<(u32, wl_pointer::ButtonState)>,

        touch_down_count: usize,
        touch_motion_count: usize,
        touch_up_count: usize,
        touch_cancel_count: usize,

        idle_idled_count: usize,
        idle_resumed_count: usize,

        clipboard_offer_mimes: HashMap<u32, Vec<String>>,
        clipboard_selections: Vec<Option<Vec<String>>>,
        primary_offer_mimes: HashMap<u32, Vec<String>>,
        primary_selections: Vec<Option<Vec<String>>>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for TestClient {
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
                        state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
                    }
                    "wl_shm" => {
                        state.shm = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "xdg_wm_base" => {
                        state.wm_base = Some(registry.bind(name, version.min(2), qh, ()));
                    }
                    "wl_output" => {
                        let out: wl_output::WlOutput = registry.bind(name, version.min(4), qh, ());
                        state
                            .outputs
                            .insert(out.id().protocol_id(), (out.clone(), None));
                        state.output = Some(out);
                    }
                    "wl_seat" => {
                        state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                    }
                    "ext_session_lock_manager_v1" => {
                        state.lock_manager = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "wp_fractional_scale_manager_v1" => {
                        state.fractional_scale_manager =
                            Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "ext_idle_notifier_v1" => {
                        state.idle_notifier = Some(registry.bind(name, version.min(2), qh, ()));
                    }
                    "wl_data_device_manager" => {
                        state.data_device_manager =
                            Some(registry.bind(name, version.min(3), qh, ()));
                    }
                    "zwp_primary_selection_device_manager_v1" => {
                        state.primary_selection_manager =
                            Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "zwlr_data_control_manager_v1" => {
                        state.wlr_data_control_manager =
                            Some(registry.bind(name, version.min(2), qh, ()));
                    }
                    "ext_data_control_manager_v1" => {
                        state.ext_data_control_manager =
                            Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for TestClient {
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

    macro_rules! noop_dispatch {
        ($($ty:ty),* $(,)?) => {
            $(
                impl Dispatch<$ty, ()> for TestClient {
                    fn event(
                        _state: &mut Self,
                        _proxy: &$ty,
                        _event: <$ty as Proxy>::Event,
                        _data: &(),
                        _conn: &Connection,
                        _qh: &QueueHandle<Self>,
                    ) {
                    }
                }
            )*
        };
    }

    noop_dispatch!(
        wl_compositor::WlCompositor,
        wl_shm::WlShm,
        wl_shm_pool::WlShmPool,
        wl_buffer::WlBuffer,
        wl_surface::WlSurface,
        wl_seat::WlSeat,
        ext_session_lock_manager_v1::ExtSessionLockManagerV1,
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        ext_idle_notifier_v1::ExtIdleNotifierV1,
        wl_data_device_manager::WlDataDeviceManager,
        wl_data_source::WlDataSource,
        zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
        zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1,
        zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
        zwlr_data_control_source_v1::ZwlrDataControlSourceV1,
        zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
        ext_data_control_manager_v1::ExtDataControlManagerV1,
        ext_data_control_source_v1::ExtDataControlSourceV1,
        ext_data_control_offer_v1::ExtDataControlOfferV1,
    );

    impl Dispatch<wl_output::WlOutput, ()> for TestClient {
        fn event(
            state: &mut Self,
            proxy: &wl_output::WlOutput,
            event: wl_output::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wl_output::Event::Name { name } = event {
                if let Some(entry) = state.outputs.get_mut(&proxy.id().protocol_id()) {
                    entry.1 = Some(name);
                }
            }
        }
    }

    impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            _proxy: &wp_fractional_scale_v1::WpFractionalScaleV1,
            event: wp_fractional_scale_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
                state.preferred_scales.push(scale);
            }
        }
    }

    impl Dispatch<wl_pointer::WlPointer, ()> for TestClient {
        fn event(
            state: &mut Self,
            _proxy: &wl_pointer::WlPointer,
            event: wl_pointer::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            match event {
                wl_pointer::Event::Enter { .. } => state.pointer_enter_count += 1,
                wl_pointer::Event::Leave { .. } => state.pointer_leave_count += 1,
                wl_pointer::Event::Button {
                    button,
                    state: WEnum::Value(btn_state),
                    ..
                } => state.pointer_buttons.push((button, btn_state)),
                _ => {}
            }
        }
    }

    impl Dispatch<wl_touch::WlTouch, ()> for TestClient {
        fn event(
            state: &mut Self,
            _proxy: &wl_touch::WlTouch,
            event: wl_touch::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            match event {
                wl_touch::Event::Down { .. } => state.touch_down_count += 1,
                wl_touch::Event::Motion { .. } => state.touch_motion_count += 1,
                wl_touch::Event::Up { .. } => state.touch_up_count += 1,
                wl_touch::Event::Cancel => state.touch_cancel_count += 1,
                _ => {}
            }
        }
    }

    impl Dispatch<zwlr_data_control_device_v1::ZwlrDataControlDeviceV1, ()> for TestClient {
        fn event(
            _state: &mut Self,
            _proxy: &zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
            _event: zwlr_data_control_device_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }

        wayland_client::event_created_child!(TestClient, zwlr_data_control_device_v1::ZwlrDataControlDeviceV1, [
            zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (zwlr_data_control_offer_v1::ZwlrDataControlOfferV1, ()),
        ]);
    }

    impl Dispatch<ext_data_control_device_v1::ExtDataControlDeviceV1, ()> for TestClient {
        fn event(
            _state: &mut Self,
            _proxy: &ext_data_control_device_v1::ExtDataControlDeviceV1,
            _event: ext_data_control_device_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }

        wayland_client::event_created_child!(TestClient, ext_data_control_device_v1::ExtDataControlDeviceV1, [
            ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ext_data_control_offer_v1::ExtDataControlOfferV1, ()),
        ]);
    }

    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for TestClient {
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

    impl Dispatch<xdg_surface::XdgSurface, ()> for TestClient {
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

    impl Dispatch<xdg_toplevel::XdgToplevel, ()> for TestClient {
        fn event(
            state: &mut Self,
            _toplevel: &xdg_toplevel::XdgToplevel,
            event: xdg_toplevel::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let xdg_toplevel::Event::Configure { states, .. } = event {
                state.toplevel_states.push(parse_toplevel_states(&states));
            }
        }
    }

    impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            _proxy: &ext_session_lock_v1::ExtSessionLockV1,
            event: ext_session_lock_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            match event {
                ext_session_lock_v1::Event::Locked => state.lock_locked_count += 1,
                ext_session_lock_v1::Event::Finished => state.lock_finished_count += 1,
                _ => {}
            }
        }
    }

    impl Dispatch<ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            surface: &ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
            event: ext_session_lock_surface_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let ext_session_lock_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } = event
            {
                surface.ack_configure(serial);
                state.lock_surface_configures.push((width, height));
            }
        }
    }

    impl Dispatch<ext_idle_notification_v1::ExtIdleNotificationV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            _proxy: &ext_idle_notification_v1::ExtIdleNotificationV1,
            event: ext_idle_notification_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            match event {
                ext_idle_notification_v1::Event::Idled => state.idle_idled_count += 1,
                ext_idle_notification_v1::Event::Resumed => state.idle_resumed_count += 1,
                _ => {}
            }
        }
    }

    impl Dispatch<wl_data_offer::WlDataOffer, ()> for TestClient {
        fn event(
            state: &mut Self,
            offer: &wl_data_offer::WlDataOffer,
            event: wl_data_offer::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wl_data_offer::Event::Offer { mime_type } = event {
                state
                    .clipboard_offer_mimes
                    .entry(offer.id().protocol_id())
                    .or_default()
                    .push(mime_type);
            }
        }
    }

    impl Dispatch<wl_data_device::WlDataDevice, ()> for TestClient {
        fn event(
            state: &mut Self,
            _device: &wl_data_device::WlDataDevice,
            event: wl_data_device::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let wl_data_device::Event::Selection { id } = event {
                let mimes = id.map(|offer| {
                    state
                        .clipboard_offer_mimes
                        .get(&offer.id().protocol_id())
                        .cloned()
                        .unwrap_or_default()
                });
                state.clipboard_selections.push(mimes);
            }
        }

        wayland_client::event_created_child!(TestClient, wl_data_device::WlDataDevice, [
            wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
        ]);
    }

    impl Dispatch<zwp_primary_selection_offer_v1::ZwpPrimarySelectionOfferV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            offer: &zwp_primary_selection_offer_v1::ZwpPrimarySelectionOfferV1,
            event: zwp_primary_selection_offer_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let zwp_primary_selection_offer_v1::Event::Offer { mime_type } = event {
                state
                    .primary_offer_mimes
                    .entry(offer.id().protocol_id())
                    .or_default()
                    .push(mime_type);
            }
        }
    }

    impl Dispatch<zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1, ()> for TestClient {
        fn event(
            state: &mut Self,
            _device: &zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1,
            event: zwp_primary_selection_device_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let zwp_primary_selection_device_v1::Event::Selection { id } = event {
                let mimes = id.map(|offer| {
                    state
                        .primary_offer_mimes
                        .get(&offer.id().protocol_id())
                        .cloned()
                        .unwrap_or_default()
                });
                state.primary_selections.push(mimes);
            }
        }

        wayland_client::event_created_child!(TestClient, zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1, [
            zwp_primary_selection_device_v1::EVT_DATA_OFFER_OPCODE => (zwp_primary_selection_offer_v1::ZwpPrimarySelectionOfferV1, ()),
        ]);
    }

    struct ClientHandle {
        conn: Connection,
        queue: EventQueue<TestClient>,
        state: TestClient,
    }

    impl ClientHandle {
        fn connect(display: &mut Display<TychoCompositorState>) -> Self {
            let (server_stream, client_stream) =
                UnixStream::pair().expect("failed to create UnixStream pair");
            client_stream
                .set_nonblocking(true)
                .expect("failed to set client stream nonblocking");
            display
                .handle()
                .insert_client(server_stream, Arc::new(ClientState::default()))
                .expect("failed to insert test client");

            let conn = Connection::from_socket(client_stream)
                .expect("failed to construct wayland-client Connection");
            let queue = conn.new_event_queue::<TestClient>();
            let qh = queue.handle();
            let _registry = conn.display().get_registry(&qh, ());
            Self {
                conn,
                queue,
                state: TestClient::default(),
            }
        }

        fn flush_and_read(&mut self) {
            let _ = self.conn.flush();
            if let Some(guard) = self.conn.prepare_read() {
                let _ = guard.read();
            }
            self.queue
                .dispatch_pending(&mut self.state)
                .expect("failed to dispatch client events");
        }

        fn roundtrip(
            &mut self,
            display: &mut Display<TychoCompositorState>,
            comp_state: &mut TychoCompositorState,
        ) {
            let qh = self.queue.handle();
            let done = Arc::new(AtomicBool::new(false));
            let _cb = self.conn.display().sync(&qh, Arc::clone(&done));

            for _ in 0..200 {
                let _ = self.conn.flush();
                display
                    .dispatch_clients(comp_state)
                    .expect("failed to dispatch Wayland server");
                display
                    .flush_clients()
                    .expect("failed to flush Wayland server");
                if let Some(guard) = self.conn.prepare_read() {
                    let _ = guard.read();
                }
                self.queue
                    .dispatch_pending(&mut self.state)
                    .expect("failed to dispatch client events");
                if done.load(Ordering::Acquire) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("Wayland roundtrip did not complete");
        }
    }

    #[test]
    fn session_lock_lifecycle_focus_isolation_and_duplicate_rejection() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        let mut app = ClientHandle::connect(&mut display);
        let mut locker_a = ClientHandle::connect(&mut display);
        let mut locker_b = ClientHandle::connect(&mut display);

        app.roundtrip(&mut display, &mut state);
        locker_a.roundtrip(&mut display, &mut state);
        locker_b.roundtrip(&mut display, &mut state);

        // Map an xdg_toplevel on the normal client and verify initial focus + Activated state.
        let app_qh = app.queue.handle();
        let app_surface = app
            .state
            .compositor
            .as_ref()
            .expect("wl_compositor")
            .create_surface(&app_qh, ());
        let app_xdg = app
            .state
            .wm_base
            .as_ref()
            .expect("xdg_wm_base")
            .get_xdg_surface(&app_surface, &app_qh, ());
        let _app_toplevel = app_xdg.get_toplevel(&app_qh, ());
        app_surface.commit();
        app.roundtrip(&mut display, &mut state);

        let activated_val = xdg_toplevel::State::Activated as u32;
        assert!(
            app.state
                .toplevel_states
                .last()
                .is_some_and(|s| s.contains(&activated_val)),
            "mapped toplevel should initially be Activated"
        );
        let app_focus_before_lock = state
            .seat
            .get_keyboard()
            .expect("seat keyboard")
            .current_focus()
            .expect("normal client should hold keyboard focus before lock");

        // Locker A requests lock -> session is locked, toplevel loses Activated, keyboard focus is None.
        let lock_a_qh = locker_a.queue.handle();
        let lock_a = locker_a
            .state
            .lock_manager
            .as_ref()
            .expect("ext_session_lock_manager_v1")
            .lock(&lock_a_qh, ());
        locker_a.roundtrip(&mut display, &mut state);
        app.roundtrip(&mut display, &mut state);

        assert!(state.is_session_locked(), "session must be locked");
        assert!(
            app.state
                .toplevel_states
                .last()
                .is_some_and(|s| !s.contains(&activated_val)),
            "toplevel must lose Activated when session locks"
        );
        assert!(
            state
                .seat
                .get_keyboard()
                .expect("seat keyboard")
                .current_focus()
                .is_none(),
            "keyboard focus must be None before lock surface is created"
        );

        // Locker B requests lock concurrently -> must immediately receive `finished`.
        let lock_b_qh = locker_b.queue.handle();
        let _lock_b = locker_b
            .state
            .lock_manager
            .as_ref()
            .expect("ext_session_lock_manager_v1")
            .lock(&lock_b_qh, ());
        locker_b.roundtrip(&mut display, &mut state);
        assert_eq!(
            locker_b.state.lock_finished_count, 1,
            "duplicate lock request must receive ext_session_lock_v1.finished"
        );
        assert_eq!(
            locker_b.state.lock_locked_count, 0,
            "duplicate lock request must not receive locked"
        );

        // Confirm pending lock -> Locker A receives `locked`.
        assert!(
            state.confirm_pending_session_lock(),
            "confirm_pending_session_lock must return true once"
        );
        assert!(
            !state.confirm_pending_session_lock(),
            "second confirm_pending_session_lock must return false"
        );
        locker_a.roundtrip(&mut display, &mut state);
        assert_eq!(
            locker_a.state.lock_locked_count, 1,
            "locker A must receive ext_session_lock_v1.locked"
        );

        // Locker A creates lock surface -> configure matches logical output size and focus moves to lock surface.
        let lock_wl_surface = locker_a
            .state
            .compositor
            .as_ref()
            .expect("wl_compositor")
            .create_surface(&lock_a_qh, ());
        let lock_output = locker_a.state.output.as_ref().expect("wl_output").clone();
        let _lock_surface = lock_a.get_lock_surface(&lock_wl_surface, &lock_output, &lock_a_qh, ());
        locker_a.roundtrip(&mut display, &mut state);

        assert_eq!(
            locker_a.state.lock_surface_configures.last().copied(),
            Some((DEFAULT_OUTPUT_WIDTH, DEFAULT_OUTPUT_HEIGHT)),
            "lock surface configure must match logical output dimensions"
        );
        let active_lock_id = state
            .active_lock_surface()
            .expect("active lock surface must exist")
            .wl_surface()
            .id();
        assert_eq!(
            state
                .seat
                .get_keyboard()
                .expect("seat keyboard")
                .current_focus()
                .map(|s| s.id()),
            Some(active_lock_id),
            "seat keyboard focus must move to the LockSurface"
        );

        // Send Meta+Shift+Q (ExitSession) and Meta+Right while locked -> NOT intercepted, running remains true, layout unchanged.
        let layout_before = (
            state.workspaces.workspace_summaries(),
            state
                .workspaces
                .focused_window()
                .and_then(|id| state.workspaces.window_rect(id)),
        );
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Pressed, 1));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SHIFT_L), KeyState::Pressed, 2));
        assert!(
            !state.process_seat_key_input(Keycode::new(XKB_Q), KeyState::Pressed, 3),
            "Meta+Shift+Q must not be intercepted while locked"
        );
        assert!(!state.process_seat_key_input(Keycode::new(XKB_Q), KeyState::Released, 4));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SHIFT_L), KeyState::Released, 5));
        assert!(
            !state.process_seat_key_input(Keycode::new(XKB_RIGHT), KeyState::Pressed, 6),
            "Meta+Right must not be intercepted while locked"
        );
        assert!(!state.process_seat_key_input(Keycode::new(XKB_RIGHT), KeyState::Released, 7));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Released, 8));
        assert!(
            state.running,
            "compositor must remain running after Meta+Shift+Q while locked"
        );
        assert_eq!(
            (
                state.workspaces.workspace_summaries(),
                state
                    .workspaces
                    .focused_window()
                    .and_then(|id| state.workspaces.window_rect(id)),
            ),
            layout_before,
            "workspace layout must not change while locked"
        );

        // Unlock -> session unlocks and focus + Activated return to normal toplevel.
        lock_a.unlock_and_destroy();
        locker_a.roundtrip(&mut display, &mut state);
        app.roundtrip(&mut display, &mut state);

        assert!(!state.is_session_locked(), "session must be unlocked");
        assert_eq!(
            state
                .seat
                .get_keyboard()
                .expect("seat keyboard")
                .current_focus()
                .map(|s| s.id()),
            Some(app_focus_before_lock.id()),
            "keyboard focus must return to normal toplevel on unlock"
        );
        assert!(
            app.state
                .toplevel_states
                .last()
                .is_some_and(|s| s.contains(&activated_val)),
            "toplevel must regain Activated on unlock"
        );

        // Lock again and drop locker client without unlock_and_destroy -> session MUST remain locked and active_lock_surface is None.
        let mut locker_c = ClientHandle::connect(&mut display);
        locker_c.roundtrip(&mut display, &mut state);
        let lock_c_qh = locker_c.queue.handle();
        let lock_c = locker_c
            .state
            .lock_manager
            .as_ref()
            .expect("ext_session_lock_manager_v1")
            .lock(&lock_c_qh, ());
        locker_c.roundtrip(&mut display, &mut state);
        assert!(state.confirm_pending_session_lock());
        let lock_c_wl = locker_c
            .state
            .compositor
            .as_ref()
            .expect("wl_compositor")
            .create_surface(&lock_c_qh, ());
        let lock_c_out = locker_c.state.output.as_ref().expect("wl_output").clone();
        let _lock_c_surface = lock_c.get_lock_surface(&lock_c_wl, &lock_c_out, &lock_c_qh, ());
        locker_c.roundtrip(&mut display, &mut state);
        assert!(state.active_lock_surface().is_some());

        drop(_lock_c_surface);
        drop(lock_c);
        drop(locker_c);

        for _ in 0..20 {
            display
                .dispatch_clients(&mut state)
                .expect("failed to dispatch after locker disconnect");
            display
                .flush_clients()
                .expect("failed to flush after locker disconnect");
            if state.active_lock_surface().is_none() {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }

        assert!(
            state.is_session_locked(),
            "session must remain locked if locker disconnects without unlock_and_destroy"
        );
        assert!(
            state.active_lock_surface().is_none(),
            "dead LockSurface must not be returned by active_lock_surface()"
        );
    }

    #[test]
    fn idle_notify_fires_idled_and_resumes_on_unified_input() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let runtime_dir = std::env::temp_dir().join(format!(
            "tycho-idle-notify-test-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&runtime_dir).expect("failed to create temp runtime directory");
        let ipc_path = runtime_dir.join("tycho-compositor.sock");

        let bootstrap_result = {
            let _guard = crate::state::TEST_ENV_LOCK
                .lock()
                .expect("env mutex poisoned");
            let prev_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
            std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);
            let result = init_headless_compositor(
                DEFAULT_OUTPUT_WIDTH,
                DEFAULT_OUTPUT_HEIGHT,
                ipc_path.clone(),
            );
            match prev_runtime_dir {
                Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
                None => std::env::remove_var("XDG_RUNTIME_DIR"),
            }
            result
        };
        let mut bootstrap = bootstrap_result.expect("init_headless_compositor failed");

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set nonblocking");
        bootstrap.state.accept_wayland_client(server_stream);

        let conn = Connection::from_socket(client_stream)
            .expect("failed to create wayland-client Connection");
        let mut queue = conn.new_event_queue::<TestClient>();
        let qh = queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = TestClient::default();

        let dispatch_once = |bootstrap: &mut crate::state::HeadlessBootstrap,
                             conn: &Connection,
                             queue: &mut EventQueue<TestClient>,
                             client: &mut TestClient| {
            let _ = conn.flush();
            bootstrap
                .event_loop
                .dispatch(Some(Duration::from_millis(5)), &mut bootstrap.state)
                .expect("event loop dispatch failed");
            let _ = bootstrap.state.display_handle.flush_clients();
            if let Some(guard) = conn.prepare_read() {
                let _ = guard.read();
            }
            queue
                .dispatch_pending(client)
                .expect("client dispatch failed");
        };

        let deadline = Instant::now() + Duration::from_secs(2);
        while (client.idle_notifier.is_none() || client.seat.is_none()) && Instant::now() < deadline
        {
            dispatch_once(&mut bootstrap, &conn, &mut queue, &mut client);
        }

        let notifier = client
            .idle_notifier
            .clone()
            .expect("ext_idle_notifier_v1 must be advertised");
        let seat = client.seat.clone().expect("wl_seat must be advertised");
        let _notification = notifier.get_idle_notification(30, &seat, &qh, ());

        // Wait for first `idled`.
        let deadline = Instant::now() + Duration::from_secs(2);
        while client.idle_idled_count < 1 && Instant::now() < deadline {
            dispatch_once(&mut bootstrap, &conn, &mut queue, &mut client);
        }
        assert_eq!(
            client.idle_idled_count, 1,
            "idle notification must fire idled after 30ms timeout"
        );

        // Resume via unified pointer motion.
        bootstrap
            .state
            .handle_pointer_motion_logical((120.0, 120.0), 10);
        let deadline = Instant::now() + Duration::from_secs(2);
        while client.idle_resumed_count < 1 && Instant::now() < deadline {
            dispatch_once(&mut bootstrap, &conn, &mut queue, &mut client);
        }
        assert_eq!(
            client.idle_resumed_count, 1,
            "pointer motion must trigger ext_idle_notification_v1.resumed"
        );

        // Wait for second `idled`, then resume via unified touch down.
        let deadline = Instant::now() + Duration::from_secs(2);
        while client.idle_idled_count < 2 && Instant::now() < deadline {
            dispatch_once(&mut bootstrap, &conn, &mut queue, &mut client);
        }
        assert_eq!(
            client.idle_idled_count, 2,
            "idle notification must fire idled a second time after timeout"
        );

        bootstrap
            .state
            .handle_touch_down(TouchSlot::from(Some(0)), (64.0, 64.0), 20);
        let deadline = Instant::now() + Duration::from_secs(2);
        while client.idle_resumed_count < 2 && Instant::now() < deadline {
            dispatch_once(&mut bootstrap, &conn, &mut queue, &mut client);
        }
        assert_eq!(
            client.idle_resumed_count, 2,
            "touch down must trigger ext_idle_notification_v1.resumed"
        );

        drop(bootstrap);
        let _ = std::fs::remove_dir_all(&runtime_dir);
    }

    #[test]
    fn data_control_and_primary_selection_globals_and_offer_roundtrip() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        let mut manager = ClientHandle::connect(&mut display);
        let mut regular = ClientHandle::connect(&mut display);

        manager.roundtrip(&mut display, &mut state);
        regular.roundtrip(&mut display, &mut state);

        for global in [
            "zwlr_data_control_manager_v1",
            "ext_data_control_manager_v1",
            "zwp_primary_selection_device_manager_v1",
        ] {
            assert!(
                manager.state.globals.contains(global),
                "missing advertised global `{global}`"
            );
        }
        assert!(
            manager.state.wlr_data_control_manager.is_some(),
            "zwlr_data_control_manager_v1 must bind"
        );
        assert!(
            manager.state.ext_data_control_manager.is_some(),
            "ext_data_control_manager_v1 must bind"
        );
        assert!(
            regular.state.primary_selection_manager.is_some(),
            "zwp_primary_selection_device_manager_v1 must bind"
        );

        // Regular client creates data_device + primary_selection_device and maps an xdg_toplevel.
        let reg_qh = regular.queue.handle();
        let reg_seat = regular.state.seat.as_ref().expect("wl_seat").clone();
        let _reg_data_device = regular
            .state
            .data_device_manager
            .as_ref()
            .expect("wl_data_device_manager")
            .get_data_device(&reg_seat, &reg_qh, ());
        let _reg_primary_device = regular
            .state
            .primary_selection_manager
            .as_ref()
            .expect("zwp_primary_selection_device_manager_v1")
            .get_device(&reg_seat, &reg_qh, ());
        regular.roundtrip(&mut display, &mut state);

        // Clipboard manager sets clipboard and primary selections via zwlr_data_control_manager_v1.
        let mgr_qh = manager.queue.handle();
        let mgr_seat = manager.state.seat.as_ref().expect("wl_seat").clone();
        let wlr_mgr = manager
            .state
            .wlr_data_control_manager
            .as_ref()
            .expect("zwlr_data_control_manager_v1")
            .clone();
        let wlr_device = wlr_mgr.get_data_device(&mgr_seat, &mgr_qh, ());

        let clip_source = wlr_mgr.create_data_source(&mgr_qh, ());
        clip_source.offer("text/plain;charset=utf-8".to_string());
        wlr_device.set_selection(Some(&clip_source));

        let primary_source = wlr_mgr.create_data_source(&mgr_qh, ());
        primary_source.offer("text/x-tycho-primary".to_string());
        wlr_device.set_primary_selection(Some(&primary_source));
        manager.roundtrip(&mut display, &mut state);

        // Focus regular client's surface by mapping its xdg_toplevel.
        let reg_surface = regular
            .state
            .compositor
            .as_ref()
            .expect("wl_compositor")
            .create_surface(&reg_qh, ());
        let reg_xdg = regular
            .state
            .wm_base
            .as_ref()
            .expect("xdg_wm_base")
            .get_xdg_surface(&reg_surface, &reg_qh, ());
        let _reg_toplevel = reg_xdg.get_toplevel(&reg_qh, ());
        reg_surface.commit();
        regular.roundtrip(&mut display, &mut state);
        regular.flush_and_read();

        assert!(
            regular.state.clipboard_selections.iter().any(|sel| {
                sel.as_ref()
                    .is_some_and(|mimes| mimes.iter().any(|m| m == "text/plain;charset=utf-8"))
            }),
            "focused client must receive wl_data_device.selection offer with clipboard MIME type; got {:?}",
            regular.state.clipboard_selections
        );
        assert!(
            regular.state.primary_selections.iter().any(|sel| {
                sel.as_ref()
                    .is_some_and(|mimes| mimes.iter().any(|m| m == "text/x-tycho-primary"))
            }),
            "focused client must receive zwp_primary_selection_device_v1.selection offer with primary MIME type; got {:?}",
            regular.state.primary_selections
        );

        // Lock the session -> selection focus must clear while locked (new selections must not reach regular client).
        let lock_qh = manager.queue.handle();
        let _lock = manager
            .state
            .lock_manager
            .as_ref()
            .expect("ext_session_lock_manager_v1")
            .lock(&lock_qh, ());
        manager.roundtrip(&mut display, &mut state);
        regular.roundtrip(&mut display, &mut state);

        assert!(state.is_session_locked());
        let clip_count_before = regular.state.clipboard_selections.len();
        let primary_count_before = regular.state.primary_selections.len();

        // Update selections via ext_data_control_manager_v1 while locked: regular client must NOT receive them.
        let ext_mgr = manager
            .state
            .ext_data_control_manager
            .as_ref()
            .expect("ext_data_control_manager_v1")
            .clone();
        let ext_device = ext_mgr.get_data_device(&mgr_seat, &mgr_qh, ());
        let locked_clip = ext_mgr.create_data_source(&mgr_qh, ());
        locked_clip.offer("text/x-locked-secret".to_string());
        ext_device.set_selection(Some(&locked_clip));
        let locked_primary = ext_mgr.create_data_source(&mgr_qh, ());
        locked_primary.offer("text/x-locked-primary".to_string());
        ext_device.set_primary_selection(Some(&locked_primary));

        manager.roundtrip(&mut display, &mut state);
        regular.roundtrip(&mut display, &mut state);

        assert_eq!(
            regular.state.clipboard_selections.len(),
            clip_count_before,
            "regular client must not receive clipboard selections while session is locked"
        );
        assert_eq!(
            regular.state.primary_selections.len(),
            primary_count_before,
            "regular client must not receive primary selections while session is locked"
        );
    }

    #[test]
    fn session_lock_clears_pointer_focus_touch_contacts_and_suppressed_input() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        let mut app = ClientHandle::connect(&mut display);
        let mut locker = ClientHandle::connect(&mut display);
        app.roundtrip(&mut display, &mut state);
        locker.roundtrip(&mut display, &mut state);

        // Bind wl_pointer and wl_touch on app's wl_seat.
        let app_qh = app.queue.handle();
        let app_seat = app.state.seat.as_ref().expect("wl_seat").clone();
        let _app_pointer = app_seat.get_pointer(&app_qh, ());
        let _app_touch = app_seat.get_touch(&app_qh, ());
        app.roundtrip(&mut display, &mut state);

        // Create a hit-testable wl_shm buffer and map an xdg_toplevel on app.
        let compositor = app
            .state
            .compositor
            .as_ref()
            .expect("wl_compositor")
            .clone();
        let shm = app.state.shm.as_ref().expect("wl_shm").clone();
        let wm_base = app.state.wm_base.as_ref().expect("xdg_wm_base").clone();

        let buf_w = 1200i32;
        let buf_h = 800i32;
        let stride = buf_w * 4;
        let buf_size = (stride * buf_h) as usize;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let shm_path = std::env::temp_dir().join(format!(
            "tycho-session-lock-shm-{}-{}.bin",
            std::process::id(),
            nanos
        ));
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
        let pool = shm.create_pool(shm_file.as_fd(), buf_size as i32, &app_qh, ());
        let _ = fs::remove_file(&shm_path);
        let buffer = pool.create_buffer(
            0,
            buf_w,
            buf_h,
            stride,
            wl_shm::Format::Argb8888,
            &app_qh,
            (),
        );

        let app_surface = compositor.create_surface(&app_qh, ());
        let app_xdg = wm_base.get_xdg_surface(&app_surface, &app_qh, ());
        let _app_toplevel = app_xdg.get_toplevel(&app_qh, ());
        app_surface.commit();
        app.roundtrip(&mut display, &mut state);

        app_surface.attach(Some(&buffer), 0, 0);
        app_surface.commit();
        app.roundtrip(&mut display, &mut state);
        state.space.refresh();

        // Move pointer onto (100.0, 100.0) and verify enter + pointer focus.
        state.handle_pointer_motion_logical((100.0, 100.0), 1);
        app.roundtrip(&mut display, &mut state);
        assert!(
            state
                .seat
                .get_pointer()
                .expect("seat pointer")
                .current_focus()
                .is_some(),
            "pointer focus must be set on mapped app surface"
        );
        assert_eq!(
            app.state.pointer_enter_count, 1,
            "app must receive wl_pointer.enter"
        );

        // Press a touch contact at (100.0, 100.0) and verify wl_touch.down.
        let slot0 = TouchSlot::from(Some(0));
        state.handle_touch_down(slot0, (100.0, 100.0), 2);
        state.handle_touch_frame();
        app.roundtrip(&mut display, &mut state);
        assert_eq!(
            app.state.touch_down_count, 1,
            "app must receive wl_touch.down"
        );

        // Press Meta + W to populate intercepted_keycodes and InputRouter chord state.
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Pressed, 3));
        assert!(
            state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Pressed, 4),
            "Meta + W must be intercepted as an edge-resize chord"
        );

        // Toggle floating and start a Meta + BTN_LEFT drag to populate suppressed_pointer_buttons
        // and floating_drag.
        let focused_tile = state
            .workspaces
            .focused_window()
            .expect("mapped app window must be focused");
        let _ = state.apply_action(CompositorAction::ToggleFloating);
        state.space.refresh();
        let float_rect = state
            .workspaces
            .window_rect(focused_tile)
            .expect("floating window must have rect");
        let float_hit = (
            f64::from(float_rect.x) + 20.0,
            f64::from(float_rect.y) + 20.0,
        );
        state.handle_pointer_motion_logical(float_hit, 5);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 6);
        app.roundtrip(&mut display, &mut state);
        assert!(
            app.state.pointer_buttons.is_empty(),
            "Meta + BTN_LEFT floating drag press must be suppressed from app"
        );

        // Locker requests session lock -> pointer focus cleared, leave + touch cancel delivered.
        let lock_qh = locker.queue.handle();
        let lock = locker
            .state
            .lock_manager
            .as_ref()
            .expect("ext_session_lock_manager_v1")
            .lock(&lock_qh, ());
        locker.roundtrip(&mut display, &mut state);
        app.roundtrip(&mut display, &mut state);

        assert!(state.is_session_locked(), "session must be locked");
        assert!(
            state
                .seat
                .get_pointer()
                .expect("seat pointer")
                .current_focus()
                .is_none(),
            "seat pointer focus must be cleared on session lock"
        );
        assert_eq!(
            app.state.pointer_leave_count, 1,
            "app must receive wl_pointer.leave on session lock"
        );
        assert_eq!(
            app.state.touch_cancel_count, 1,
            "app must receive wl_touch.cancel on session lock"
        );

        // While locked (without moving pointer), pointer buttons and touch motion/up must NOT
        // reach the unlocked desktop app.
        let buttons_before = app.state.pointer_buttons.len();
        let touch_motion_before = app.state.touch_motion_count;
        let touch_up_before = app.state.touch_up_count;

        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 7);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 8);
        state.handle_touch_motion(slot0, (120.0, 120.0), 9);
        state.handle_touch_up(slot0, 10);
        state.handle_touch_frame();
        app.roundtrip(&mut display, &mut state);

        assert_eq!(
            app.state.pointer_buttons.len(),
            buttons_before,
            "app must receive zero wl_pointer.button events while locked"
        );
        assert_eq!(
            app.state.touch_motion_count, touch_motion_before,
            "app must receive zero wl_touch.motion events while locked"
        );
        assert_eq!(
            app.state.touch_up_count, touch_up_before,
            "app must receive zero wl_touch.up events while locked"
        );

        // Release W and Meta while locked.
        assert!(!state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Released, 11));
        assert!(!state.process_seat_key_input(Keycode::new(XKB_SUPER_L), KeyState::Released, 12));

        // Confirm lock and unlock_and_destroy.
        assert!(state.confirm_pending_session_lock());
        locker.roundtrip(&mut display, &mut state);
        lock.unlock_and_destroy();
        locker.roundtrip(&mut display, &mut state);
        app.roundtrip(&mut display, &mut state);
        assert!(!state.is_session_locked(), "session must be unlocked");

        // Move pointer back onto app and send a normal BTN_LEFT press + release -> both must arrive.
        state.handle_pointer_motion_logical(float_hit, 13);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 14);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 15);
        app.roundtrip(&mut display, &mut state);

        assert_eq!(
            app.state.pointer_buttons,
            vec![
                (BTN_LEFT, wl_pointer::ButtonState::Pressed),
                (BTN_LEFT, wl_pointer::ButtonState::Released),
            ],
            "app must receive both normal BTN_LEFT press and release after unlock"
        );

        // Send a normal unlocked W press + release -> neither must be intercepted.
        assert!(
            !state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Pressed, 16),
            "unlocked W press must not be intercepted"
        );
        assert!(
            !state.process_seat_key_input(Keycode::new(XKB_W), KeyState::Released, 17),
            "unlocked W release must not be intercepted"
        );
    }

    #[test]
    fn session_lock_unsets_active_click_grab_and_blocks_leaks() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        let mut app = ClientHandle::connect(&mut display);
        let mut locker = ClientHandle::connect(&mut display);
        app.roundtrip(&mut display, &mut state);
        locker.roundtrip(&mut display, &mut state);

        // Bind wl_pointer on both app and locker seats.
        let app_qh = app.queue.handle();
        let app_seat = app.state.seat.as_ref().expect("app wl_seat").clone();
        let _app_pointer = app_seat.get_pointer(&app_qh, ());
        app.roundtrip(&mut display, &mut state);

        let locker_qh = locker.queue.handle();
        let locker_seat = locker.state.seat.as_ref().expect("locker wl_seat").clone();
        let _locker_pointer = locker_seat.get_pointer(&locker_qh, ());
        locker.roundtrip(&mut display, &mut state);

        let create_shm_buffer = |shm: &wl_shm::WlShm,
                                 qh: &QueueHandle<TestClient>,
                                 width: i32,
                                 height: i32,
                                 tag: &str| {
            let stride = width * 4;
            let buf_size = (stride * height) as usize;
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock")
                .as_nanos();
            let shm_path = std::env::temp_dir().join(format!(
                "tycho-session-click-grab-{}-{}-{}.bin",
                tag,
                std::process::id(),
                nanos
            ));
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
            let pool = shm.create_pool(shm_file.as_fd(), buf_size as i32, qh, ());
            let _ = fs::remove_file(&shm_path);
            let buffer =
                pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, qh, ());
            (pool, buffer)
        };

        // Map an unlocked xdg_toplevel on app.
        let app_compositor = app
            .state
            .compositor
            .as_ref()
            .expect("wl_compositor")
            .clone();
        let app_shm = app.state.shm.as_ref().expect("wl_shm").clone();
        let app_wm_base = app.state.wm_base.as_ref().expect("xdg_wm_base").clone();
        let (_app_pool, app_buffer) = create_shm_buffer(&app_shm, &app_qh, 1200, 800, "app");

        let app_surface = app_compositor.create_surface(&app_qh, ());
        let app_xdg = app_wm_base.get_xdg_surface(&app_surface, &app_qh, ());
        let _app_toplevel = app_xdg.get_toplevel(&app_qh, ());
        app_surface.commit();
        app.roundtrip(&mut display, &mut state);

        app_surface.attach(Some(&app_buffer), 0, 0);
        app_surface.commit();
        app.roundtrip(&mut display, &mut state);
        state.space.refresh();

        // Move pointer onto app and send an unsuppressed BTN_LEFT press -> ClickGrab active.
        state.handle_pointer_motion_logical((100.0, 100.0), 1);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 2);
        app.roundtrip(&mut display, &mut state);

        assert_eq!(
            app.state.pointer_enter_count, 1,
            "app must receive wl_pointer.enter"
        );
        assert_eq!(
            app.state.pointer_buttons,
            vec![(BTN_LEFT, wl_pointer::ButtonState::Pressed)],
            "app must receive unsuppressed BTN_LEFT press"
        );
        assert!(
            state.seat.get_pointer().expect("seat pointer").is_grabbed(),
            "unsuppressed BTN_LEFT press must activate pointer ClickGrab"
        );

        // Request ext_session_lock_manager_v1.lock(...) while BTN_LEFT is held.
        let lock = locker
            .state
            .lock_manager
            .as_ref()
            .expect("ext_session_lock_manager_v1")
            .lock(&locker_qh, ());
        locker.roundtrip(&mut display, &mut state);
        app.roundtrip(&mut display, &mut state);

        assert!(state.is_session_locked(), "session must be locked");
        {
            let pointer = state.seat.get_pointer().expect("seat pointer");
            assert!(
                !pointer.is_grabbed(),
                "session lock must unset active pointer ClickGrab"
            );
            assert!(
                pointer.current_focus().is_none(),
                "session lock must clear seat pointer focus"
            );
        }
        assert_eq!(
            app.state.pointer_leave_count, 1,
            "app must receive wl_pointer.leave on session lock"
        );

        // While locked, move pointer, release BTN_LEFT, and press/release BTN_LEFT again ->
        // zero additional button or enter events may leak to app.
        let app_buttons_before = app.state.pointer_buttons.len();
        let app_enters_before = app.state.pointer_enter_count;

        state.handle_pointer_motion_logical((140.0, 140.0), 3);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 4);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 5);
        state.handle_pointer_button(BTN_LEFT, ButtonState::Released, 6);
        app.roundtrip(&mut display, &mut state);

        assert_eq!(
            app.state.pointer_buttons.len(),
            app_buttons_before,
            "app must receive zero additional wl_pointer.button events while locked"
        );
        assert_eq!(
            app.state.pointer_enter_count, app_enters_before,
            "app must receive zero new wl_pointer.enter events while locked"
        );

        // Confirm lock, attach a LockSurface from locker, and move pointer over LockSurface.
        assert!(
            state.confirm_pending_session_lock(),
            "confirm_pending_session_lock must succeed"
        );
        locker.roundtrip(&mut display, &mut state);

        let locker_compositor = locker
            .state
            .compositor
            .as_ref()
            .expect("locker wl_compositor")
            .clone();
        let locker_shm = locker.state.shm.as_ref().expect("locker wl_shm").clone();
        let locker_output = locker
            .state
            .output
            .as_ref()
            .expect("locker wl_output")
            .clone();
        let lock_wl_surface = locker_compositor.create_surface(&locker_qh, ());
        let _lock_surface = lock.get_lock_surface(&lock_wl_surface, &locker_output, &locker_qh, ());
        locker.roundtrip(&mut display, &mut state);

        let (lock_w, lock_h) = locker
            .state
            .lock_surface_configures
            .last()
            .copied()
            .expect("lock surface must receive configure");
        let (_lock_pool, lock_buffer) = create_shm_buffer(
            &locker_shm,
            &locker_qh,
            lock_w as i32,
            lock_h as i32,
            "lock",
        );
        lock_wl_surface.attach(Some(&lock_buffer), 0, 0);
        lock_wl_surface.commit();
        locker.roundtrip(&mut display, &mut state);

        let active_lock_id = state
            .active_lock_surface()
            .expect("active lock surface must exist")
            .wl_surface()
            .id();

        state.handle_pointer_motion_logical((200.0, 200.0), 7);
        locker.roundtrip(&mut display, &mut state);

        assert_eq!(
            locker.state.pointer_enter_count, 1,
            "locker must receive wl_pointer.enter when pointer moves over LockSurface"
        );
        assert_eq!(
            state
                .seat
                .get_pointer()
                .expect("seat pointer")
                .current_focus()
                .map(|s| s.id()),
            Some(active_lock_id),
            "pointer focus must move to LockSurface"
        );

        // Send unsuppressed BTN_LEFT press onto LockSurface -> ClickGrab active, then unlock.
        state.handle_pointer_button(BTN_LEFT, ButtonState::Pressed, 8);
        locker.roundtrip(&mut display, &mut state);
        assert!(
            state.seat.get_pointer().expect("seat pointer").is_grabbed(),
            "unsuppressed BTN_LEFT press on LockSurface must activate pointer ClickGrab"
        );

        lock.unlock_and_destroy();
        locker.roundtrip(&mut display, &mut state);
        app.roundtrip(&mut display, &mut state);

        assert!(!state.is_session_locked(), "session must be unlocked");
        {
            let pointer = state.seat.get_pointer().expect("seat pointer");
            assert!(
                !pointer.is_grabbed(),
                "unlock_and_destroy must unset active pointer ClickGrab on LockSurface"
            );
            assert!(
                pointer.current_focus().is_none(),
                "unlock_and_destroy must clear seat pointer focus"
            );
        }
        assert_eq!(
            locker.state.pointer_leave_count, 1,
            "locker must receive wl_pointer.leave on unlock_and_destroy"
        );
    }

    #[test]
    fn secondary_lock_surface_receives_rotated_dimensions_and_secondary_fractional_scale() {
        use smithay::utils::Transform;
        use tycho_tiler::{AspectProfile, PixelRect};

        use crate::output_config::{ResolvedOutput, VrrMode};

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);

        let resolved = vec![
            (
                ResolvedOutput {
                    connector: "DP-1".to_string(),
                    physical_px: (1920, 1080),
                    refresh_mhz: 60_000,
                    scale: 1.0,
                    logical_rect: PixelRect {
                        x: 0,
                        y: 0,
                        width: 1920,
                        height: 1080,
                    },
                    aspect_profile: AspectProfile::from_dimensions(1920, 1080),
                    vrr: VrrMode::Off,
                    allow_tearing: false,
                },
                Transform::Normal,
            ),
            (
                ResolvedOutput {
                    connector: "HDMI-A-1".to_string(),
                    physical_px: (3840, 2160),
                    refresh_mhz: 60_000,
                    scale: 2.0,
                    logical_rect: PixelRect {
                        x: 1920,
                        y: 0,
                        width: 1080,
                        height: 1920,
                    },
                    aspect_profile: AspectProfile::from_dimensions(1080, 1920),
                    vrr: VrrMode::Off,
                    allow_tearing: false,
                },
                Transform::_90,
            ),
        ];
        state.apply_resolved_outputs_with_transforms(&resolved, true);

        let mut locker = ClientHandle::connect(&mut display);
        locker.roundtrip(&mut display, &mut state);
        locker.roundtrip(&mut display, &mut state);

        let hdmi_output = locker
            .state
            .outputs
            .values()
            .find(|(_, name)| name.as_deref() == Some("HDMI-A-1"))
            .map(|(out, _)| out.clone())
            .expect("HDMI-A-1 wl_output global must be advertised");
        let lock_manager = locker
            .state
            .lock_manager
            .as_ref()
            .expect("ext_session_lock_manager_v1 must be advertised")
            .clone();
        let fractional_scale_manager = locker
            .state
            .fractional_scale_manager
            .as_ref()
            .expect("wp_fractional_scale_manager_v1 must be advertised")
            .clone();
        let compositor = locker
            .state
            .compositor
            .as_ref()
            .expect("wl_compositor must be advertised")
            .clone();

        let qh = locker.queue.handle();
        let lock = lock_manager.lock(&qh, ());
        locker.roundtrip(&mut display, &mut state);
        assert!(
            state.confirm_pending_session_lock(),
            "confirm_pending_session_lock must succeed"
        );
        locker.roundtrip(&mut display, &mut state);

        let lock_wl_surface = compositor.create_surface(&qh, ());
        let _fractional_scale =
            fractional_scale_manager.get_fractional_scale(&lock_wl_surface, &qh, ());
        let _lock_surface = lock.get_lock_surface(&lock_wl_surface, &hdmi_output, &qh, ());
        locker.roundtrip(&mut display, &mut state);

        assert_eq!(
            locker.state.lock_surface_configures.last().copied(),
            Some((1080, 1920)),
            "secondary rotated LockSurface must receive configure(1080, 1920), got {:?}",
            locker.state.lock_surface_configures
        );
        assert!(
            locker.state.preferred_scales.contains(&240),
            "secondary LockSurface must receive wp_fractional_scale_v1::Event::PreferredScale(240), got {:?}",
            locker.state.preferred_scales
        );
        assert_eq!(
            locker.state.preferred_scales.last().copied(),
            Some(240),
            "last preferred scale for secondary LockSurface must be 240, got {:?}",
            locker.state.preferred_scales
        );

        lock.unlock_and_destroy();
        locker.roundtrip(&mut display, &mut state);
    }
}
