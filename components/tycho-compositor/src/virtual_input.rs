use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use smithay::backend::input::{Axis, AxisSource, ButtonState, KeyState};
use smithay::input::keyboard::Keycode;
use smithay::input::pointer::AxisFrame;
use smithay::reexports::wayland_server::backend::GlobalId;
use smithay::reexports::wayland_server::protocol::{wl_keyboard, wl_pointer};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::server::zwp_virtual_keyboard_manager_v1::{
    self, ZwpVirtualKeyboardManagerV1,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::server::zwp_virtual_keyboard_v1::{
    self, ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::server::zwlr_virtual_pointer_manager_v1::{
    self, ZwlrVirtualPointerManagerV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::server::zwlr_virtual_pointer_v1::{
    self, ZwlrVirtualPointerV1,
};

use crate::state::TychoCompositorState;

const VIRTUAL_KEYBOARD_MANAGER_VERSION: u32 = 1;
const VIRTUAL_POINTER_MANAGER_VERSION: u32 = 2;

const XKB_MOD_LOCK_CAPS: u32 = 0x02;
const XKB_MOD_LOCK_NUM: u32 = 0x10;

/// Owns the advertised `zwp_virtual_keyboard_manager_v1` (v1) and
/// `zwlr_virtual_pointer_manager_v1` (v2) Wayland globals.
pub struct VirtualInputState {
    _virtual_keyboard_manager_global: GlobalId,
    _virtual_pointer_manager_global: GlobalId,
}

impl VirtualInputState {
    /// Registers `zwp_virtual_keyboard_manager_v1` (v1) and
    /// `zwlr_virtual_pointer_manager_v1` (v2) globals on `display_handle`.
    pub fn new(display_handle: &DisplayHandle) -> Self {
        let virtual_keyboard_manager_global = display_handle
            .create_global::<TychoCompositorState, ZwpVirtualKeyboardManagerV1, ()>(
                VIRTUAL_KEYBOARD_MANAGER_VERSION,
                (),
            );
        let virtual_pointer_manager_global = display_handle
            .create_global::<TychoCompositorState, ZwlrVirtualPointerManagerV1, ()>(
                VIRTUAL_POINTER_MANAGER_VERSION,
                (),
            );

        Self {
            _virtual_keyboard_manager_global: virtual_keyboard_manager_global,
            _virtual_pointer_manager_global: virtual_pointer_manager_global,
        }
    }
}

/// Per-resource state for an active `zwp_virtual_keyboard_v1` instance.
#[derive(Default)]
pub struct VirtualKeyboardData {
    keymap_initialized: AtomicBool,
}

impl VirtualKeyboardData {
    fn new() -> Self {
        Self {
            keymap_initialized: AtomicBool::new(false),
        }
    }

    fn is_keymap_initialized(&self) -> bool {
        self.keymap_initialized.load(Ordering::Acquire)
    }

    fn mark_keymap_initialized(&self) {
        self.keymap_initialized.store(true, Ordering::Release);
    }
}

/// Per-resource state for an active `zwlr_virtual_pointer_v1` instance.
#[derive(Default)]
pub struct VirtualPointerData {
    pending_axis: Mutex<Option<AxisFrame>>,
}

impl VirtualPointerData {
    fn update_axis_frame(&self, time: u32, update: impl FnOnce(AxisFrame) -> AxisFrame) {
        if let Ok(mut guard) = self.pending_axis.lock() {
            let current = guard.take().unwrap_or_else(|| AxisFrame::new(time));
            *guard = Some(update(current));
        }
    }

    fn take_axis_frame(&self) -> Option<AxisFrame> {
        self.pending_axis.lock().ok().and_then(|mut g| g.take())
    }
}

fn convert_wl_axis(axis: WEnum<wl_pointer::Axis>) -> Option<Axis> {
    match axis {
        WEnum::Value(wl_pointer::Axis::VerticalScroll) => Some(Axis::Vertical),
        WEnum::Value(wl_pointer::Axis::HorizontalScroll) => Some(Axis::Horizontal),
        _ => None,
    }
}

fn convert_wl_axis_source(source: WEnum<wl_pointer::AxisSource>) -> Option<AxisSource> {
    match source {
        WEnum::Value(wl_pointer::AxisSource::Wheel) => Some(AxisSource::Wheel),
        WEnum::Value(wl_pointer::AxisSource::Finger) => Some(AxisSource::Finger),
        WEnum::Value(wl_pointer::AxisSource::Continuous) => Some(AxisSource::Continuous),
        WEnum::Value(wl_pointer::AxisSource::WheelTilt) => Some(AxisSource::WheelTilt),
        _ => None,
    }
}

impl GlobalDispatch<ZwpVirtualKeyboardManagerV1, ()> for TychoCompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwpVirtualKeyboardManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwpVirtualKeyboardManagerV1, ()> for TychoCompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &ZwpVirtualKeyboardManagerV1,
        request: zwp_virtual_keyboard_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        if let zwp_virtual_keyboard_manager_v1::Request::CreateVirtualKeyboard { seat: _, id } =
            request
        {
            data_init.init(id, VirtualKeyboardData::new());
        }
    }
}

impl Dispatch<ZwpVirtualKeyboardV1, VirtualKeyboardData> for TychoCompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwpVirtualKeyboardV1,
        request: zwp_virtual_keyboard_v1::Request,
        data: &VirtualKeyboardData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwp_virtual_keyboard_v1::Request::Keymap {
                format,
                fd: _fd,
                size,
            } => {
                if format == wl_keyboard::KeymapFormat::XkbV1 as u32 && size > 0 {
                    data.mark_keymap_initialized();
                }
            }
            zwp_virtual_keyboard_v1::Request::Key {
                time,
                key,
                state: key_state_raw,
            } => {
                if !data.is_keymap_initialized() {
                    resource.post_error(
                        zwp_virtual_keyboard_v1::Error::NoKeymap,
                        "keymap must be initialized before sending key events",
                    );
                    return;
                }
                let keycode = Keycode::new(key.saturating_add(8));
                let key_state = if key_state_raw == 1 {
                    KeyState::Pressed
                } else {
                    KeyState::Released
                };
                let _ = state.process_seat_key_input(keycode, key_state, time);
            }
            zwp_virtual_keyboard_v1::Request::Modifiers {
                mods_depressed: _,
                mods_latched: _,
                mods_locked,
                group: _,
            } => {
                if !data.is_keymap_initialized() {
                    resource.post_error(
                        zwp_virtual_keyboard_v1::Error::NoKeymap,
                        "keymap must be initialized before sending modifier events",
                    );
                    return;
                }
                let mut modifiers = state.input_router.modifiers();
                modifiers.caps_lock = (mods_locked & XKB_MOD_LOCK_CAPS) != 0;
                modifiers.num_lock = (mods_locked & XKB_MOD_LOCK_NUM) != 0;
                if let Some(ipc_event) = state.input_router.update_modifiers(modifiers) {
                    state.broadcast_ipc_event(&ipc_event);
                }
            }
            zwp_virtual_keyboard_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

impl GlobalDispatch<ZwlrVirtualPointerManagerV1, ()> for TychoCompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrVirtualPointerManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for TychoCompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &ZwlrVirtualPointerManagerV1,
        request: zwlr_virtual_pointer_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointer { seat: _, id } => {
                data_init.init(id, VirtualPointerData::default());
            }
            zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointerWithOutput {
                seat: _,
                output: _,
                id,
            } => {
                data_init.init(id, VirtualPointerData::default());
            }
            zwlr_virtual_pointer_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

impl Dispatch<ZwlrVirtualPointerV1, VirtualPointerData> for TychoCompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwlrVirtualPointerV1,
        request: zwlr_virtual_pointer_v1::Request,
        data: &VirtualPointerData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_virtual_pointer_v1::Request::Motion { time, dx, dy } => {
                state.handle_pointer_motion_delta((dx, dy), time);
            }
            zwlr_virtual_pointer_v1::Request::MotionAbsolute {
                time,
                x,
                y,
                x_extent,
                y_extent,
            } => {
                if x_extent == 0 || y_extent == 0 {
                    resource.post_error(
                        zwlr_virtual_pointer_v1::Error::InvalidAxis,
                        "motion_absolute x_extent and y_extent must be non-zero",
                    );
                    return;
                }
                let (output_w, output_h) = state.workspaces.output_dimensions();
                let logical_x = (f64::from(x) / f64::from(x_extent)) * f64::from(output_w);
                let logical_y = (f64::from(y) / f64::from(y_extent)) * f64::from(output_h);
                state.handle_pointer_motion_logical(
                    (
                        logical_x.clamp(0.0, f64::from(output_w)),
                        logical_y.clamp(0.0, f64::from(output_h)),
                    ),
                    time,
                );
            }
            zwlr_virtual_pointer_v1::Request::Button {
                time,
                button,
                state: button_state,
            } => {
                let converted = match button_state {
                    WEnum::Value(wl_pointer::ButtonState::Pressed) => ButtonState::Pressed,
                    WEnum::Value(wl_pointer::ButtonState::Released) => ButtonState::Released,
                    _ => return,
                };
                state.handle_pointer_button(button, converted, time);
            }
            zwlr_virtual_pointer_v1::Request::Axis { time, axis, value } => {
                let Some(converted_axis) = convert_wl_axis(axis) else {
                    resource.post_error(
                        zwlr_virtual_pointer_v1::Error::InvalidAxis,
                        "invalid virtual pointer axis",
                    );
                    return;
                };
                data.update_axis_frame(time, |frame| frame.value(converted_axis, value));
            }
            zwlr_virtual_pointer_v1::Request::AxisSource { axis_source } => {
                let Some(converted_source) = convert_wl_axis_source(axis_source) else {
                    resource.post_error(
                        zwlr_virtual_pointer_v1::Error::InvalidAxisSource,
                        "invalid virtual pointer axis source",
                    );
                    return;
                };
                data.update_axis_frame(0, |frame| frame.source(converted_source));
            }
            zwlr_virtual_pointer_v1::Request::AxisStop { time, axis } => {
                let Some(converted_axis) = convert_wl_axis(axis) else {
                    resource.post_error(
                        zwlr_virtual_pointer_v1::Error::InvalidAxis,
                        "invalid virtual pointer axis",
                    );
                    return;
                };
                data.update_axis_frame(time, |frame| frame.stop(converted_axis));
            }
            zwlr_virtual_pointer_v1::Request::AxisDiscrete {
                time,
                axis,
                value,
                discrete,
            } => {
                let Some(converted_axis) = convert_wl_axis(axis) else {
                    resource.post_error(
                        zwlr_virtual_pointer_v1::Error::InvalidAxis,
                        "invalid virtual pointer axis",
                    );
                    return;
                };
                data.update_axis_frame(time, |frame| {
                    frame
                        .value(converted_axis, value)
                        .v120(converted_axis, discrete.saturating_mul(120))
                });
            }
            zwlr_virtual_pointer_v1::Request::Frame => {
                if let Some(frame) = data.take_axis_frame() {
                    if let Some(pointer) = state.seat.get_pointer() {
                        pointer.axis(state, frame);
                        pointer.frame(state);
                    }
                }
            }
            zwlr_virtual_pointer_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use smithay::backend::input::TouchSlot;
    use smithay::reexports::wayland_server::Display;
    use tycho_tiler::TileId;
    use wayland_client::protocol::{
        wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat,
        wl_shm, wl_shm_pool, wl_surface, wl_touch,
    };
    use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
    use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
        zwp_virtual_keyboard_manager_v1, zwp_virtual_keyboard_v1,
    };
    use wayland_protocols_wlr::virtual_pointer::v1::client::{
        zwlr_virtual_pointer_manager_v1, zwlr_virtual_pointer_v1,
    };

    use crate::input::BTN_LEFT;
    use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
    use crate::state::{ClientState, TychoCompositorState};

    #[derive(Default)]
    struct VirtualInputTestClient {
        globals: HashSet<String>,
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        seat: Option<wl_seat::WlSeat>,
        vk_manager: Option<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1>,
        vp_manager: Option<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1>,
        keyboard: Option<wl_keyboard::WlKeyboard>,
        pointer: Option<wl_pointer::WlPointer>,
        touch: Option<wl_touch::WlTouch>,
        seat_capabilities: Option<wl_seat::Capability>,
        received_keys: Vec<(u32, u32)>,
        received_buttons: Vec<(u32, u32)>,
        touch_down_events: Vec<(i32, f64, f64)>,
        touch_up_events: Vec<i32>,
        touch_frame_count: usize,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for VirtualInputTestClient {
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
                    "wl_seat" => {
                        state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                    }
                    "zwp_virtual_keyboard_manager_v1" => {
                        state.vk_manager = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "zwlr_virtual_pointer_manager_v1" => {
                        state.vp_manager = Some(registry.bind(name, version.min(2), qh, ()));
                    }
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for VirtualInputTestClient {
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

    impl Dispatch<wl_compositor::WlCompositor, ()> for VirtualInputTestClient {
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

    impl Dispatch<wl_shm::WlShm, ()> for VirtualInputTestClient {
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

    impl Dispatch<wl_shm_pool::WlShmPool, ()> for VirtualInputTestClient {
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

    impl Dispatch<wl_buffer::WlBuffer, ()> for VirtualInputTestClient {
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

    impl Dispatch<wl_surface::WlSurface, ()> for VirtualInputTestClient {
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

    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for VirtualInputTestClient {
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

    impl Dispatch<xdg_surface::XdgSurface, ()> for VirtualInputTestClient {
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

    impl Dispatch<xdg_toplevel::XdgToplevel, ()> for VirtualInputTestClient {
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

    impl Dispatch<wl_seat::WlSeat, ()> for VirtualInputTestClient {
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
                state.seat_capabilities = Some(caps);
                if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                    state.keyboard = Some(seat.get_keyboard(qh, ()));
                }
                if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                    state.pointer = Some(seat.get_pointer(qh, ()));
                }
                if caps.contains(wl_seat::Capability::Touch) && state.touch.is_none() {
                    state.touch = Some(seat.get_touch(qh, ()));
                }
            }
        }
    }

    impl Dispatch<wl_keyboard::WlKeyboard, ()> for VirtualInputTestClient {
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
                state.received_keys.push((key, raw_state));
            }
        }
    }

    impl Dispatch<wl_pointer::WlPointer, ()> for VirtualInputTestClient {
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
                state: button_state,
                ..
            } = event
            {
                let raw_state = match button_state {
                    WEnum::Value(wl_pointer::ButtonState::Pressed) => 1,
                    _ => 0,
                };
                state.received_buttons.push((button, raw_state));
            }
        }
    }

    impl Dispatch<wl_touch::WlTouch, ()> for VirtualInputTestClient {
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
                    state.touch_down_events.push((id, x, y));
                }
                wl_touch::Event::Up { id, .. } => {
                    state.touch_up_events.push(id);
                }
                wl_touch::Event::Frame => {
                    state.touch_frame_count += 1;
                }
                _ => {}
            }
        }
    }

    impl Dispatch<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, ()>
        for VirtualInputTestClient
    {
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

    impl Dispatch<zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1, ()> for VirtualInputTestClient {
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

    impl Dispatch<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, ()>
        for VirtualInputTestClient
    {
        fn event(
            _state: &mut Self,
            _proxy: &zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
            _event: zwlr_virtual_pointer_manager_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1, ()> for VirtualInputTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
            _event: zwlr_virtual_pointer_v1::Event,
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
        event_queue: &mut wayland_client::EventQueue<VirtualInputTestClient>,
        client: &mut VirtualInputTestClient,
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

    #[test]
    fn virtual_keyboard_pointer_and_touch_route_through_unified_seat() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock error")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tycho-virtual-input-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("failed to create temp dir");

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland Display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert client");

        let conn = Connection::from_socket(client_stream).expect("failed to connect client");
        let mut event_queue = conn.new_event_queue::<VirtualInputTestClient>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut client = VirtualInputTestClient::default();

        // First roundtrip binds globals; second receives wl_seat capabilities and binds devices.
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

        assert!(
            client.globals.contains("zwp_virtual_keyboard_manager_v1"),
            "zwp_virtual_keyboard_manager_v1 global must be advertised"
        );
        assert!(
            client.globals.contains("zwlr_virtual_pointer_manager_v1"),
            "zwlr_virtual_pointer_manager_v1 global must be advertised"
        );
        let caps = client
            .seat_capabilities
            .expect("wl_seat capabilities event must be received");
        assert!(
            caps.contains(wl_seat::Capability::Keyboard)
                && caps.contains(wl_seat::Capability::Pointer)
                && caps.contains(wl_seat::Capability::Touch),
            "wl_seat must advertise Keyboard, Pointer, and Touch; got {caps:?}"
        );

        // Create and map two SHM-backed xdg_toplevel windows (tile1 on left, tile2 on right).
        let compositor = client.compositor.clone().expect("missing wl_compositor");
        let shm = client.shm.clone().expect("missing wl_shm");
        let wm_base = client.wm_base.clone().expect("missing xdg_wm_base");

        let buf_w: i32 = 960;
        let buf_h: i32 = 1080;
        let stride = buf_w * 4;
        let pool_size = stride * buf_h;
        let shm_path = dir.join("shm.bin");
        let shm_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&shm_path)
            .expect("failed to create shm backing file");
        shm_file
            .set_len(pool_size as u64)
            .expect("failed to size shm file");
        let pool = shm.create_pool(shm_file.as_fd(), pool_size, &qh, ());
        let buf1 = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());
        let buf2 = pool.create_buffer(0, buf_w, buf_h, stride, wl_shm::Format::Argb8888, &qh, ());

        let surf1 = compositor.create_surface(&qh, ());
        let xdg_surf1 = wm_base.get_xdg_surface(&surf1, &qh, ());
        let _top1 = xdg_surf1.get_toplevel(&qh, ());
        surf1.commit();

        let surf2 = compositor.create_surface(&qh, ());
        let xdg_surf2 = wm_base.get_xdg_surface(&surf2, &qh, ());
        let _top2 = xdg_surf2.get_toplevel(&qh, ());
        surf2.commit();

        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        surf1.attach(Some(&buf1), 0, 0);
        surf1.commit();
        surf2.attach(Some(&buf2), 0, 0);
        surf2.commit();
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

        // Focus tile1 (on the left) so Super_L + Right moves tile1 to the right side.
        assert!(state.workspaces.focus_window(tile1));
        state.refresh_keyboard_focus();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        let tile1_rect_before = state
            .workspaces
            .window_rect(tile1)
            .expect("tile1 must have committed rect");

        // Create zwp_virtual_keyboard_v1 and initialize keymap.
        let seat = client.seat.clone().expect("missing wl_seat");
        let vk_manager = client
            .vk_manager
            .clone()
            .expect("missing zwp_virtual_keyboard_manager_v1");
        let vk = vk_manager.create_virtual_keyboard(&seat, &qh, ());

        let keymap_path = dir.join("keymap.xkb");
        let mut keymap_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&keymap_path)
            .expect("failed to create keymap file");
        let dummy_keymap = b"xkb_keymap { };\0";
        keymap_file
            .write_all(dummy_keymap)
            .expect("failed to write keymap");
        vk.keymap(
            wl_keyboard::KeymapFormat::XkbV1 as u32,
            keymap_file.as_fd(),
            dummy_keymap.len() as u32,
        );

        // Send Super_L (125) + Right (106) press/release via virtual keyboard.
        const EVDEV_SUPER_L: u32 = 125;
        const EVDEV_RIGHT: u32 = 106;
        const EVDEV_A: u32 = 30;

        vk.key(1, EVDEV_SUPER_L, 1);
        vk.key(2, EVDEV_RIGHT, 1);
        vk.key(3, EVDEV_RIGHT, 0);
        vk.key(4, EVDEV_SUPER_L, 0);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        let tile1_rect_after = state
            .workspaces
            .window_rect(tile1)
            .expect("tile1 must still have rect after MoveTile(Right)");
        assert_ne!(
            tile1_rect_after.x, tile1_rect_before.x,
            "Meta + Right over virtual keyboard must move tile1 across the grid"
        );
        assert!(
            client
                .received_keys
                .iter()
                .all(|&(evdev_key, _)| evdev_key != EVDEV_RIGHT),
            "Meta + Right press and release must not leak to client; got {:?}",
            client.received_keys
        );

        // Plain `a` (evdev 30) press & release must forward cleanly to the focused client.
        vk.key(5, EVDEV_A, 1);
        vk.key(6, EVDEV_A, 0);
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert!(
            client.received_keys.contains(&(EVDEV_A, 1))
                && client.received_keys.contains(&(EVDEV_A, 0)),
            "plain `a` press/release must forward to client; got {:?}",
            client.received_keys
        );

        // Switch focus to tile2 first, then use zwlr_virtual_pointer_v1 motion_absolute + BTN_LEFT
        // over tile1 to verify focus switches back to tile1.
        assert!(state.workspaces.focus_window(tile2));
        state.refresh_keyboard_focus();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );
        assert_eq!(state.workspaces.focused_window(), Some(tile2));

        let vp_manager = client
            .vp_manager
            .clone()
            .expect("missing zwlr_virtual_pointer_manager_v1");
        let vp = vp_manager.create_virtual_pointer(Some(&seat), &qh, ());
        let target_x = (tile1_rect_after.x + tile1_rect_after.width as i32 / 2) as u32;
        let target_y = (tile1_rect_after.y + tile1_rect_after.height as i32 / 2) as u32;
        vp.motion_absolute(
            10,
            target_x,
            target_y,
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
        );
        vp.button(11, BTN_LEFT, wl_pointer::ButtonState::Pressed);
        vp.button(12, BTN_LEFT, wl_pointer::ButtonState::Released);
        vp.frame();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(
            state.workspaces.focused_window(),
            Some(tile1),
            "virtual pointer click over tile1 must switch focus back to tile1"
        );
        assert!(
            client.received_buttons.contains(&(BTN_LEFT, 1)),
            "virtual pointer BTN_LEFT press must be delivered to client"
        );

        // Touch down + frame + up over tile1 must deliver wl_touch down, frame, and up events.
        let slot = TouchSlot::from(Some(0));
        let touch_pos = (f64::from(target_x), f64::from(target_y));
        state.handle_touch_down(slot, touch_pos, 20);
        state.handle_touch_frame();
        state.handle_touch_up(slot, 21);
        state.handle_touch_frame();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut client,
        );

        assert_eq!(
            client.touch_down_events.len(),
            1,
            "wl_touch down event must be delivered to target client surface"
        );
        assert_eq!(
            client.touch_up_events,
            vec![0],
            "wl_touch up event must be delivered to target client surface"
        );
        assert!(
            client.touch_frame_count >= 2,
            "wl_touch frame events must be delivered; got {}",
            client.touch_frame_count
        );

        drop(state);
        let _ = fs::remove_dir_all(&dir);
    }
}
