//! Wayland IME bridge (`zwp_text_input_v3` and `zwp_input_method_v2`) for
//! [`TychoCompositorState`], including candidate popup tracking and
//! `ext-session-lock-v1` isolation.

use smithay::delegate_text_input_manager;
use smithay::desktop::{layer_map_for_output, PopupKind, PopupManager, WindowSurfaceType};
use smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::{
    zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2,
    zwp_input_method_manager_v2::{self, ZwpInputMethodManagerV2},
    zwp_input_method_v2::{self, ZwpInputMethodV2},
    zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    delegate_dispatch, delegate_global_dispatch, Client, DataInit, Dispatch, DisplayHandle,
};
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::input_method::{
    self, InputMethodHandler, InputMethodKeyboardUserData, InputMethodManagerGlobalData,
    InputMethodManagerState, InputMethodPopupSurfaceUserData, InputMethodUserData,
};
use smithay::wayland::text_input::TextInputManagerState;

use crate::state::TychoCompositorState;

/// Owns the `zwp_text_input_manager_v3` (v1) and `zwp_input_method_manager_v2` (v1)
/// Wayland globals and tracks the active IME client's [`ClientId`].
pub struct TychoImeState {
    _text_input_manager_state: TextInputManagerState,
    _input_method_manager_state: InputMethodManagerState,
    active_ime_client_id: Option<ClientId>,
}

impl TychoImeState {
    /// Registers `zwp_text_input_manager_v3` and `zwp_input_method_manager_v2`
    /// globals on `display_handle`.
    pub fn new(display_handle: &DisplayHandle) -> Self {
        let text_input_manager_state =
            TextInputManagerState::new::<TychoCompositorState>(display_handle);
        let input_method_manager_state =
            InputMethodManagerState::new::<TychoCompositorState, _>(display_handle, |_| true);
        Self {
            _text_input_manager_state: text_input_manager_state,
            _input_method_manager_state: input_method_manager_state,
            active_ime_client_id: None,
        }
    }

    /// Returns the [`ClientId`] of the currently bound `zwp_input_method_v2` daemon, if any.
    pub fn active_ime_client_id(&self) -> Option<ClientId> {
        self.active_ime_client_id.clone()
    }

    pub(crate) fn set_active_ime_client_id(&mut self, client_id: Option<ClientId>) {
        self.active_ime_client_id = client_id;
    }

    pub(crate) fn clear_active_ime_client_id_if(&mut self, client_id: &ClientId) {
        if self.active_ime_client_id.as_ref() == Some(client_id) {
            self.active_ime_client_id = None;
        }
    }
}

delegate_text_input_manager!(TychoCompositorState);

delegate_global_dispatch!(TychoCompositorState: [
    ZwpInputMethodManagerV2: InputMethodManagerGlobalData
] => InputMethodManagerState);

delegate_dispatch!(TychoCompositorState: [
    ZwpInputMethodKeyboardGrabV2: InputMethodKeyboardUserData<Self>
] => InputMethodManagerState);

delegate_dispatch!(TychoCompositorState: [
    ZwpInputPopupSurfaceV2: InputMethodPopupSurfaceUserData
] => InputMethodManagerState);

impl Dispatch<ZwpInputMethodManagerV2, ()> for TychoCompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        resource: &ZwpInputMethodManagerV2,
        request: zwp_input_method_manager_v2::Request,
        data: &(),
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if matches!(
            request,
            zwp_input_method_manager_v2::Request::GetInputMethod { .. }
        ) && state.ime_state.active_ime_client_id().is_none()
        {
            state.ime_state.set_active_ime_client_id(Some(client.id()));
        }

        <InputMethodManagerState as Dispatch<ZwpInputMethodManagerV2, (), Self>>::request(
            state, client, resource, request, data, dhandle, data_init,
        );
    }
}

impl Dispatch<ZwpInputMethodV2, InputMethodUserData<Self>> for TychoCompositorState {
    fn request(
        state: &mut Self,
        client: &Client,
        resource: &ZwpInputMethodV2,
        request: zwp_input_method_v2::Request,
        data: &InputMethodUserData<Self>,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if state.is_session_locked() {
            match request {
                zwp_input_method_v2::Request::CommitString { .. }
                | zwp_input_method_v2::Request::SetPreeditString { .. }
                | zwp_input_method_v2::Request::DeleteSurroundingText { .. }
                | zwp_input_method_v2::Request::Commit { .. } => {
                    return;
                }
                zwp_input_method_v2::Request::GrabKeyboard { .. } => {
                    <InputMethodManagerState as Dispatch<
                        ZwpInputMethodV2,
                        InputMethodUserData<Self>,
                        Self,
                    >>::request(
                        state, client, resource, request, data, dhandle, data_init
                    );
                    if let Some(keyboard) = state.seat.get_keyboard() {
                        keyboard.unset_grab(state);
                    }
                    return;
                }
                zwp_input_method_v2::Request::GetInputPopupSurface { .. } => {
                    <InputMethodManagerState as Dispatch<
                        ZwpInputMethodV2,
                        InputMethodUserData<Self>,
                        Self,
                    >>::request(
                        state, client, resource, request, data, dhandle, data_init
                    );
                    return;
                }
                _ => {}
            }
        }

        <InputMethodManagerState as Dispatch<ZwpInputMethodV2, InputMethodUserData<Self>, Self>>::request(
            state, client, resource, request, data, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Self,
        client: ClientId,
        resource: &ZwpInputMethodV2,
        data: &InputMethodUserData<Self>,
    ) {
        state.ime_state.clear_active_ime_client_id_if(&client);
        <InputMethodManagerState as Dispatch<ZwpInputMethodV2, InputMethodUserData<Self>, Self>>::destroyed(
            state, client, resource, data,
        );
    }
}

impl InputMethodHandler for TychoCompositorState {
    fn new_popup(&mut self, surface: input_method::PopupSurface) {
        if !self.is_session_locked() {
            let _ = self.popups.track_popup(PopupKind::from(surface));
            self.request_redraw();
        }
    }

    fn dismiss_popup(&mut self, surface: input_method::PopupSurface) {
        if let Some(parent) = surface.get_parent().cloned() {
            let _ = PopupManager::dismiss_popup(&parent.surface, &PopupKind::from(surface));
        }
        self.request_redraw();
    }

    fn popup_repositioned(&mut self, _surface: input_method::PopupSurface) {
        self.request_redraw();
    }

    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        if let Some(window) = self.window_for_wl_surface(parent) {
            if let Some(geo) = self.space.element_geometry(&window) {
                return geo;
            }
        }

        for out in self.active_outputs() {
            let map = layer_map_for_output(&out);
            if let Some(layer) = map.layer_for_surface(parent, WindowSurfaceType::ALL) {
                if let Some(layer_geo) = map.layer_geometry(layer) {
                    let out_origin = self
                        .space
                        .output_geometry(&out)
                        .map(|geo| geo.loc)
                        .unwrap_or_default();
                    return Rectangle::new(out_origin + layer_geo.loc, layer_geo.size);
                }
            }
        }

        Rectangle::default()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs::{self, File, OpenOptions};
    use std::io::{Seek, SeekFrom, Write};
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use smithay::backend::input::KeyState;
    use smithay::input::keyboard::{xkb, Keycode};
    use smithay::reexports::wayland_server::Display;
    use wayland_client::protocol::{
        wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_output, wl_registry, wl_seat,
        wl_shm, wl_shm_pool, wl_surface,
    };
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
    use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1,
    };
    use wayland_protocols::wp::text_input::zv3::client::{
        zwp_text_input_manager_v3, zwp_text_input_v3,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
    use wayland_protocols_misc::zwp_input_method_v2::client::{
        zwp_input_method_keyboard_grab_v2, zwp_input_method_manager_v2, zwp_input_method_v2,
        zwp_input_popup_surface_v2,
    };
    use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
        zwp_virtual_keyboard_manager_v1, zwp_virtual_keyboard_v1,
    };

    use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
    use crate::state::{ClientState, TychoCompositorState};

    #[derive(Default)]
    struct ImeTestClient {
        globals: HashSet<String>,
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        output: Option<wl_output::WlOutput>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        seat: Option<wl_seat::WlSeat>,
        keyboard: Option<wl_keyboard::WlKeyboard>,
        text_input_manager: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
        input_method_manager: Option<zwp_input_method_manager_v2::ZwpInputMethodManagerV2>,
        vk_manager: Option<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1>,
        lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
        // App text-input events
        text_input_enter_count: usize,
        text_input_leave_count: usize,
        received_preedits: Vec<(Option<String>, i32, i32)>,
        received_commits: Vec<Option<String>>,
        text_input_done_serials: Vec<u32>,
        // IME input-method events
        ime_activate_count: usize,
        ime_deactivate_count: usize,
        ime_done_count: usize,
        // Keyboard events
        wl_keyboard_keys: Vec<(u32, u32)>,
        ime_grab_keys: Vec<(u32, u32)>,
        // Session lock events
        session_locked: bool,
        lock_surface_configured: bool,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for ImeTestClient {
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
                    "wl_output" => {
                        state.output = Some(registry.bind(name, version.min(4), qh, ()));
                    }
                    "xdg_wm_base" => {
                        state.wm_base = Some(registry.bind(name, version.min(2), qh, ()));
                    }
                    "wl_seat" => {
                        state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                    }
                    "zwp_text_input_manager_v3" => {
                        state.text_input_manager =
                            Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "zwp_input_method_manager_v2" => {
                        state.input_method_manager =
                            Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "zwp_virtual_keyboard_manager_v1" => {
                        state.vk_manager = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "ext_session_lock_manager_v1" => {
                        state.lock_manager = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for ImeTestClient {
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

    impl Dispatch<wl_compositor::WlCompositor, ()> for ImeTestClient {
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

    impl Dispatch<wl_shm::WlShm, ()> for ImeTestClient {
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

    impl Dispatch<wl_shm_pool::WlShmPool, ()> for ImeTestClient {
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

    impl Dispatch<wl_buffer::WlBuffer, ()> for ImeTestClient {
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

    impl Dispatch<wl_output::WlOutput, ()> for ImeTestClient {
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

    impl Dispatch<wl_surface::WlSurface, ()> for ImeTestClient {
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

    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for ImeTestClient {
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

    impl Dispatch<xdg_surface::XdgSurface, ()> for ImeTestClient {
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

    impl Dispatch<xdg_toplevel::XdgToplevel, ()> for ImeTestClient {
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

    impl Dispatch<wl_seat::WlSeat, ()> for ImeTestClient {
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
            }
        }
    }

    impl Dispatch<wl_keyboard::WlKeyboard, ()> for ImeTestClient {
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
                let raw_state = match key_state {
                    WEnum::Value(wl_keyboard::KeyState::Pressed) => 1,
                    _ => 0,
                };
                state.wl_keyboard_keys.push((key, raw_state));
            }
        }
    }

    impl Dispatch<zwp_text_input_manager_v3::ZwpTextInputManagerV3, ()> for ImeTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &zwp_text_input_manager_v3::ZwpTextInputManagerV3,
            _event: zwp_text_input_manager_v3::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for ImeTestClient {
        fn event(
            state: &mut Self,
            _proxy: &zwp_text_input_v3::ZwpTextInputV3,
            event: zwp_text_input_v3::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            match event {
                zwp_text_input_v3::Event::Enter { .. } => {
                    state.text_input_enter_count += 1;
                }
                zwp_text_input_v3::Event::Leave { .. } => {
                    state.text_input_leave_count += 1;
                }
                zwp_text_input_v3::Event::PreeditString {
                    text,
                    cursor_begin,
                    cursor_end,
                } => {
                    state
                        .received_preedits
                        .push((text, cursor_begin, cursor_end));
                }
                zwp_text_input_v3::Event::CommitString { text } => {
                    state.received_commits.push(text);
                }
                zwp_text_input_v3::Event::Done { serial } => {
                    state.text_input_done_serials.push(serial);
                }
                _ => {}
            }
        }
    }

    impl Dispatch<zwp_input_method_manager_v2::ZwpInputMethodManagerV2, ()> for ImeTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &zwp_input_method_manager_v2::ZwpInputMethodManagerV2,
            _event: zwp_input_method_manager_v2::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<zwp_input_method_v2::ZwpInputMethodV2, ()> for ImeTestClient {
        fn event(
            state: &mut Self,
            _proxy: &zwp_input_method_v2::ZwpInputMethodV2,
            event: zwp_input_method_v2::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            match event {
                zwp_input_method_v2::Event::Activate => {
                    state.ime_activate_count += 1;
                }
                zwp_input_method_v2::Event::Deactivate => {
                    state.ime_deactivate_count += 1;
                }
                zwp_input_method_v2::Event::Done => {
                    state.ime_done_count += 1;
                }
                _ => {}
            }
        }
    }

    impl Dispatch<zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2, ()>
        for ImeTestClient
    {
        fn event(
            state: &mut Self,
            _proxy: &zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2,
            event: zwp_input_method_keyboard_grab_v2::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let zwp_input_method_keyboard_grab_v2::Event::Key {
                key,
                state: key_state,
                ..
            } = event
            {
                let raw_state = match key_state {
                    WEnum::Value(wl_keyboard::KeyState::Pressed) => 1,
                    _ => 0,
                };
                state.ime_grab_keys.push((key, raw_state));
            }
        }
    }

    impl Dispatch<zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2, ()> for ImeTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2,
            _event: zwp_input_popup_surface_v2::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, ()> for ImeTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
            _event: zwp_virtual_keyboard_manager_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1, ()> for ImeTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
            _event: zwp_virtual_keyboard_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for ImeTestClient {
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

    impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for ImeTestClient {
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

    impl Dispatch<ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ()> for ImeTestClient {
        fn event(
            state: &mut Self,
            surface: &ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
            event: ext_session_lock_surface_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            if let ext_session_lock_surface_v1::Event::Configure { serial, .. } = event {
                surface.ack_configure(serial);
                state.lock_surface_configured = true;
            }
        }
    }

    fn connect_client(
        display: &mut Display<TychoCompositorState>,
    ) -> (Connection, EventQueue<ImeTestClient>, ImeTestClient) {
        let (server_sock, client_sock) = UnixStream::pair().expect("UnixStream::pair failed");
        display
            .handle()
            .insert_client(server_sock, Arc::new(ClientState::default()))
            .expect("insert_client failed");
        let conn = Connection::from_socket(client_sock).expect("Connection::from_socket failed");
        let event_queue = conn.new_event_queue::<ImeTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        (conn, event_queue, ImeTestClient::default())
    }

    fn roundtrip(
        display: &mut Display<TychoCompositorState>,
        state: &mut TychoCompositorState,
        conn: &Connection,
        event_queue: &mut EventQueue<ImeTestClient>,
        client: &mut ImeTestClient,
    ) {
        let done = Arc::new(AtomicBool::new(false));
        let qh = event_queue.handle();
        let _cb = conn.display().sync(&qh, Arc::clone(&done));
        conn.flush().expect("client flush failed");

        for _ in 0..200 {
            display
                .dispatch_clients(state)
                .expect("server dispatch_clients failed");
            display
                .flush_clients()
                .expect("server flush_clients failed");
            if let Some(guard) = conn.prepare_read() {
                let _ = guard.read();
            }
            event_queue
                .dispatch_pending(client)
                .expect("client dispatch_pending failed");
            let _ = conn.flush();
            if done.load(Ordering::Acquire) {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("roundtrip timed out");
    }

    fn attach_shm_buffer(
        shm: &wl_shm::WlShm,
        surface: &wl_surface::WlSurface,
        qh: &QueueHandle<ImeTestClient>,
        tag: &str,
        width: i32,
        height: i32,
    ) -> (
        wl_shm_pool::WlShmPool,
        wl_buffer::WlBuffer,
        std::path::PathBuf,
    ) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock error")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "tycho-ime-{tag}-{}-{nanos}.shm",
            std::process::id()
        ));
        let stride = width * 4;
        let size = stride * height;
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .expect("failed to create shm file");
        file.write_all(&vec![0xFFu8; size as usize])
            .expect("failed to write shm buffer");
        file.seek(SeekFrom::Start(0)).expect("failed to seek shm");
        let pool = shm.create_pool(file.as_fd(), size, qh, ());
        let buffer = pool.create_buffer(0, width, height, stride, wl_shm::Format::Argb8888, qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        (pool, buffer, path)
    }

    fn compile_xkb_keymap_file(tag: &str) -> (File, u32, std::path::PathBuf) {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            "",
            "",
            "us",
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .expect("failed to compile XKB keymap");
        let keymap_string = keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
        let mut bytes = keymap_string.into_bytes();
        bytes.push(0);

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock error")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "tycho-ime-keymap-{tag}-{}-{nanos}.xkb",
            std::process::id()
        ));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .expect("failed to create keymap file");
        file.write_all(&bytes).expect("failed to write keymap");
        file.seek(SeekFrom::Start(0))
            .expect("failed to rewind keymap file");
        let len = bytes.len() as u32;
        (file, len, path)
    }

    fn cleanup_temp_file(path: &Path) {
        let _ = fs::remove_file(path);
    }

    #[test]
    fn text_input_v3_and_input_method_v2_roundtrip_commit_preedit_and_passthrough() {
        let mut display = Display::<TychoCompositorState>::new().expect("display init failed");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        let (app_conn, mut app_queue, mut app_client) = connect_client(&mut display);
        let (ime_conn, mut ime_queue, mut ime_client) = connect_client(&mut display);

        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        // Second roundtrip for wl_seat capabilities -> wl_keyboard binding.
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );

        assert!(
            app_client.globals.contains("zwp_text_input_manager_v3"),
            "zwp_text_input_manager_v3 must be advertised"
        );
        assert!(
            ime_client.globals.contains("zwp_input_method_manager_v2"),
            "zwp_input_method_manager_v2 must be advertised"
        );

        // Bind zwp_input_method_v2 and zwp_virtual_keyboard_v1 on IME client.
        let ime_qh = ime_queue.handle();
        let ime_seat = ime_client.seat.as_ref().expect("IME seat missing").clone();
        let input_method = ime_client
            .input_method_manager
            .as_ref()
            .expect("IME manager missing")
            .get_input_method(&ime_seat, &ime_qh, ());
        let virtual_keyboard = ime_client
            .vk_manager
            .as_ref()
            .expect("virtual keyboard manager missing")
            .create_virtual_keyboard(&ime_seat, &ime_qh, ());
        let (keymap_file, keymap_len, keymap_path) = compile_xkb_keymap_file("roundtrip");
        virtual_keyboard.keymap(
            wl_keyboard::KeymapFormat::XkbV1 as u32,
            keymap_file.as_fd(),
            keymap_len,
        );
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        assert!(
            state.active_ime_client_id().is_some(),
            "active_ime_client_id must be tracked after get_input_method"
        );

        // Create and map an xdg_toplevel + zwp_text_input_v3 on the app client.
        let app_qh = app_queue.handle();
        let app_compositor = app_client
            .compositor
            .as_ref()
            .expect("compositor missing")
            .clone();
        let app_shm = app_client.shm.as_ref().expect("shm missing").clone();
        let app_wm_base = app_client
            .wm_base
            .as_ref()
            .expect("wm_base missing")
            .clone();
        let app_seat = app_client.seat.as_ref().expect("app seat missing").clone();
        let text_input = app_client
            .text_input_manager
            .as_ref()
            .expect("text_input_manager missing")
            .get_text_input(&app_seat, &app_qh, ());

        let app_surface = app_compositor.create_surface(&app_qh, ());
        let xdg_surface = app_wm_base.get_xdg_surface(&app_surface, &app_qh, ());
        let _xdg_toplevel = xdg_surface.get_toplevel(&app_qh, ());
        app_surface.commit();
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );

        let (_pool, _buf, shm_path) =
            attach_shm_buffer(&app_shm, &app_surface, &app_qh, "app", 32, 32);
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );
        state.refresh_keyboard_focus();
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );

        assert!(
            app_client.text_input_enter_count >= 1,
            "focused app must receive zwp_text_input_v3::Event::Enter"
        );

        // App enables text input, sets cursor rectangle, and commits.
        text_input.enable();
        text_input.set_cursor_rectangle(10, 20, 2, 16);
        text_input.commit();
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );

        assert!(
            ime_client.ime_activate_count >= 1,
            "IME must receive zwp_input_method_v2::Event::Activate"
        );
        assert!(
            ime_client.ime_done_count >= 1,
            "IME must receive zwp_input_method_v2::Event::Done"
        );

        // IME sends preedit_string + commit_string("tycho") + commit(serial).
        let ime_serial = ime_client.ime_done_count as u32;
        input_method.set_preedit_string("ty".to_string(), 0, 2);
        input_method.commit_string("tycho".to_string());
        input_method.commit(ime_serial);
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );

        assert_eq!(
            app_client.received_preedits,
            vec![(Some("ty".to_string()), 0, 2)],
            "app must receive PreeditString from IME"
        );
        assert_eq!(
            app_client.received_commits,
            vec![Some("tycho".to_string())],
            "app must receive CommitString(\"tycho\") from IME"
        );
        assert!(
            !app_client.text_input_done_serials.is_empty(),
            "app must receive Done event after IME commit"
        );

        // IME grabs the keyboard; physical key presses go to IME grab (not app).
        let _grab = input_method.grab_keyboard(&ime_qh, ());
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        assert!(
            state
                .seat
                .get_keyboard()
                .expect("seat keyboard missing")
                .is_grabbed(),
            "keyboard must be grabbed by IME"
        );

        app_client.wl_keyboard_keys.clear();
        ime_client.ime_grab_keys.clear();

        // Evdev key 30 (KEY_A) -> XKB keycode 38.
        let _ = state.process_seat_key_input(Keycode::new(38), KeyState::Pressed, 100);
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );

        assert_eq!(
            ime_client.ime_grab_keys,
            vec![(30, 1)],
            "physical key press must be delivered to IME keyboard grab"
        );
        assert!(
            app_client.wl_keyboard_keys.is_empty(),
            "app wl_keyboard must not receive physical key while IME holds grab"
        );

        // IME forwards a synthetic pass-through key via zwp_virtual_keyboard_v1 while grab is held.
        ime_client.ime_grab_keys.clear();
        virtual_keyboard.key(101, 30, 1);
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );

        assert_eq!(
            app_client.wl_keyboard_keys,
            vec![(30, 1)],
            "app wl_keyboard must receive IME virtual-keyboard pass-through key once"
        );
        assert!(
            ime_client.ime_grab_keys.is_empty(),
            "IME virtual-keyboard pass-through must not echo back into IME keyboard grab"
        );

        cleanup_temp_file(&shm_path);
        cleanup_temp_file(&keymap_path);
    }

    #[test]
    fn ime_grab_and_commit_blocked_while_session_locked() {
        let mut display = Display::<TychoCompositorState>::new().expect("display init failed");
        let mut state = TychoCompositorState::new(display.handle(), 64, 64, None);

        let (app_conn, mut app_queue, mut app_client) = connect_client(&mut display);
        let (ime_conn, mut ime_queue, mut ime_client) = connect_client(&mut display);
        let (lock_conn, mut lock_queue, mut lock_client) = connect_client(&mut display);

        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );
        // Second roundtrip for wl_seat capabilities -> wl_keyboard binding.
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );

        // Bind IME on IME client.
        let ime_qh = ime_queue.handle();
        let ime_seat = ime_client.seat.as_ref().expect("IME seat missing").clone();
        let input_method = ime_client
            .input_method_manager
            .as_ref()
            .expect("IME manager missing")
            .get_input_method(&ime_seat, &ime_qh, ());
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );

        // Map and focus background app client with zwp_text_input_v3 enabled.
        let app_qh = app_queue.handle();
        let app_compositor = app_client
            .compositor
            .as_ref()
            .expect("compositor missing")
            .clone();
        let app_shm = app_client.shm.as_ref().expect("shm missing").clone();
        let app_wm_base = app_client
            .wm_base
            .as_ref()
            .expect("wm_base missing")
            .clone();
        let app_seat = app_client.seat.as_ref().expect("app seat missing").clone();
        let text_input = app_client
            .text_input_manager
            .as_ref()
            .expect("text_input_manager missing")
            .get_text_input(&app_seat, &app_qh, ());

        let app_surface = app_compositor.create_surface(&app_qh, ());
        let xdg_surface = app_wm_base.get_xdg_surface(&app_surface, &app_qh, ());
        let _xdg_toplevel = xdg_surface.get_toplevel(&app_qh, ());
        app_surface.commit();
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );
        let (_app_pool, _app_buf, app_shm_path) =
            attach_shm_buffer(&app_shm, &app_surface, &app_qh, "lock-app", 32, 32);
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );
        state.refresh_keyboard_focus();
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );

        text_input.enable();
        text_input.commit();
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );

        // Lock the session via ext-session-lock-v1 and map a LockSurface.
        let lock_qh = lock_queue.handle();
        let lock_manager = lock_client
            .lock_manager
            .as_ref()
            .expect("ext_session_lock_manager_v1 missing")
            .clone();
        let lock_compositor = lock_client
            .compositor
            .as_ref()
            .expect("lock compositor missing")
            .clone();
        let lock_shm = lock_client.shm.as_ref().expect("lock shm missing").clone();
        let lock_output = lock_client
            .output
            .as_ref()
            .expect("lock output missing")
            .clone();

        let session_lock = lock_manager.lock(&lock_qh, ());
        let lock_wl_surface = lock_compositor.create_surface(&lock_qh, ());
        let _lock_surface =
            session_lock.get_lock_surface(&lock_wl_surface, &lock_output, &lock_qh, ());
        roundtrip(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );
        let (_lock_pool, _lock_buf, lock_shm_path) = attach_shm_buffer(
            &lock_shm,
            &lock_wl_surface,
            &lock_qh,
            "lock-surface",
            64,
            64,
        );
        roundtrip(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );
        state.confirm_pending_session_lock();
        roundtrip(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );
        assert!(state.is_session_locked(), "session must be locked");
        assert!(
            lock_client.session_locked,
            "lock client must receive locked event"
        );

        // While locked, IME attempts grab_keyboard and commit_string("leak").
        app_client.received_commits.clear();
        ime_client.ime_grab_keys.clear();
        lock_client.wl_keyboard_keys.clear();

        let ime_serial = ime_client.ime_done_count as u32;
        let _grab = input_method.grab_keyboard(&ime_qh, ());
        input_method.commit_string("leak".to_string());
        input_method.commit(ime_serial);
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &app_conn,
            &mut app_queue,
            &mut app_client,
        );

        let keyboard = state.seat.get_keyboard().expect("seat keyboard missing");
        assert!(
            !keyboard.is_grabbed(),
            "keyboard.is_grabbed() must remain false when IME requests grab_keyboard while locked"
        );
        assert!(
            app_client.received_commits.is_empty(),
            "no CommitString may reach the background app client while session is locked"
        );

        // Physical key press while locked must go exclusively to LockSurface.
        let _ = state.process_seat_key_input(Keycode::new(38), KeyState::Pressed, 200);
        roundtrip(
            &mut display,
            &mut state,
            &ime_conn,
            &mut ime_queue,
            &mut ime_client,
        );
        roundtrip(
            &mut display,
            &mut state,
            &lock_conn,
            &mut lock_queue,
            &mut lock_client,
        );

        assert_eq!(
            lock_client.wl_keyboard_keys,
            vec![(30, 1)],
            "physical key press while locked must be delivered exclusively to LockSurface"
        );
        assert!(
            ime_client.ime_grab_keys.is_empty(),
            "zero keys may be delivered to ZwpInputMethodKeyboardGrabV2 while session is locked"
        );

        cleanup_temp_file(&app_shm_path);
        cleanup_temp_file(&lock_shm_path);
    }
}
