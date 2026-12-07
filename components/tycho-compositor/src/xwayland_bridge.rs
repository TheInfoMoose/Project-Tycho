//! Optional rootless `XWayland` bridge (`--features xwayland`) for Project-Tycho.
//!
//! Provides XSETTINGS HiDPI `Xft/DPI` scaling helpers unconditionally, and under
//! `#[cfg(feature = "xwayland")]` integrates Smithay's `XWayland`, `XWaylandShellState`,
//! and `X11Wm` with [`crate::state::TychoCompositorState`], [`crate::layout_bridge::WorkspaceSet`],
//! and [`smithay::desktop::Space`].

/// Computes the XSETTINGS `Xft/DPI` fixed-point integer (`96 * scale * 1024`)
/// for a given output scale factor.
///
/// Non-finite or non-positive scales clamp safely to `1.0` (`98_304`).
pub fn xft_dpi_for_scale(scale: f64) -> i32 {
    let effective_scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    (96.0 * effective_scale * 1024.0).round() as i32
}

/// Clamps an X11 `ConfigureRequest` dimension to `[1, i32::MAX]`.
pub fn clamp_x11_dimension(value: u32) -> i32 {
    value.clamp(1, i32::MAX as u32) as i32
}

#[cfg(feature = "xwayland")]
mod runtime {
    use std::collections::HashMap;
    use std::os::unix::io::OwnedFd;
    use std::process::Stdio;

    use calloop::LoopHandle;
    use smithay::delegate_xwayland_shell;
    use smithay::desktop::Window;
    use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
    use smithay::reexports::wayland_server::{Client, Resource};
    use smithay::utils::{Logical, Rectangle};
    use smithay::wayland::selection::SelectionTarget;
    use smithay::wayland::xwayland_shell::{XWaylandShellHandler, XWaylandShellState};
    use smithay::xwayland::xwm::settings::Value;
    use smithay::xwayland::xwm::{Reorder, ResizeEdge, X11Window, XwmId};
    use smithay::xwayland::{
        X11Surface, X11Wm, XWayland, XWaylandClientData, XWaylandEvent, XwmHandler,
    };
    use tycho_tiler::PixelRect;

    use crate::layout_bridge::WindowMode;
    use crate::state::{deduplicate_commits, TychoCompositorState};

    use super::{clamp_x11_dimension, xft_dpi_for_scale};

    /// Runtime state for the optional rootless `XWayland` server and `X11Wm`.
    #[derive(Default)]
    pub(crate) struct XWaylandRuntime {
        pub(crate) client: Option<Client>,
        pub(crate) wm: Option<X11Wm>,
        pub(crate) display_number: Option<u32>,
        override_redirect_windows: HashMap<u32, Window>,
        override_redirect_order: Vec<u32>,
    }

    impl XWaylandRuntime {
        pub(crate) fn override_redirect_window_for_surface(
            &self,
            surface: &WlSurface,
        ) -> Option<Window> {
            let target_id = surface.id();
            self.override_redirect_windows
                .values()
                .find(|window| {
                    window
                        .x11_surface()
                        .and_then(|x11| x11.wl_surface())
                        .is_some_and(|wl| wl.id() == target_id)
                })
                .cloned()
        }

        pub(crate) fn override_redirect_windows_in_order(&self) -> Vec<Window> {
            self.override_redirect_order
                .iter()
                .filter_map(|id| self.override_redirect_windows.get(id).cloned())
                .collect()
        }
    }

    impl TychoCompositorState {
        /// Spawns a rootless `XWayland` server on `loop_handle`, applies the
        /// primary output's HiDPI `client_scale`, and starts `X11Wm` once ready.
        pub fn spawn_xwayland(
            &mut self,
            loop_handle: LoopHandle<'static, Self>,
        ) -> Result<(), String> {
            let (xwayland, client) = XWayland::spawn(
                &self.display_handle,
                None,
                std::iter::empty::<(String, String)>(),
                true,
                Stdio::null(),
                Stdio::null(),
                |_| {},
            )
            .map_err(|err| format!("failed to spawn XWayland: {err}"))?;

            let scale = self.output.current_scale().fractional_scale();
            if let Some(data) = client.get_data::<XWaylandClientData>() {
                data.compositor_state.set_client_scale(scale);
            }
            self.xwayland_runtime.client = Some(client.clone());

            let wm_loop_handle = loop_handle.clone();
            loop_handle
                .insert_source(xwayland, move |event, _, state| match event {
                    XWaylandEvent::Ready {
                        x11_socket,
                        display_number,
                    } => {
                        match X11Wm::start_wm(wm_loop_handle.clone(), x11_socket, client.clone()) {
                            Ok(mut wm) => {
                                let _ = wm.set_randr_primary_output(Some(&state.output));
                                let current_scale = state.output.current_scale().fractional_scale();
                                let _ = wm.set_xsettings(std::iter::once((
                                    String::from("Xft/DPI"),
                                    Value::Integer(xft_dpi_for_scale(current_scale)),
                                )));
                                state.xwayland_runtime.wm = Some(wm);
                                state.xwayland_runtime.display_number = Some(display_number);
                                state.sync_xwayland_scale();
                            }
                            Err(err) => {
                                tracing::error!("failed to start X11Wm: {err}");
                            }
                        }
                    }
                    XWaylandEvent::Error => {
                        tracing::error!("XWayland exited unexpectedly during startup");
                        state.cleanup_xwayland_state();
                    }
                })
                .map_err(|err| format!("failed to register XWayland event source: {err}"))?;

            Ok(())
        }

        /// Synchronizes the primary output's HiDPI scale to the running
        /// `XWayland` client (`client_scale`) and XSETTINGS (`Xft/DPI`).
        pub fn sync_xwayland_scale(&mut self) {
            let scale = self.output.current_scale().fractional_scale();
            if let Some(client) = self.xwayland_runtime.client.as_ref() {
                if let Some(data) = client.get_data::<XWaylandClientData>() {
                    data.compositor_state.set_client_scale(scale);
                }
            }
            if let Some(xwm) = self.xwayland_runtime.wm.as_mut() {
                let _ = xwm.set_xsettings(std::iter::once((
                    String::from("Xft/DPI"),
                    Value::Integer(xft_dpi_for_scale(scale)),
                )));
            }
        }

        fn map_managed_x11_window(&mut self, x11: X11Surface) {
            let x11_id = x11.window_id();
            if let Some(&existing_tile_id) = self.x11_window_to_tile.get(&x11_id) {
                let committed = self
                    .workspaces
                    .window_rect(existing_tile_id)
                    .unwrap_or_else(|| self.workspaces.usable_area());
                let is_fullscreen = matches!(
                    self.workspaces.window_mode(existing_tile_id),
                    Some(WindowMode::Fullscreen { .. })
                );
                let rect = Rectangle::<i32, Logical>::new(
                    (committed.x, committed.y).into(),
                    (committed.width as i32, committed.height as i32).into(),
                );
                let _ = x11.configure(rect);
                let _ = x11.set_fullscreen(is_fullscreen);
                let _ = x11.set_mapped(true);
                if let Some(wl_surface) = x11.wl_surface() {
                    self.surface_to_tile
                        .insert(wl_surface.id(), existing_tile_id);
                }
                let window = Window::new_x11_window(x11);
                self.tile_to_window.insert(existing_tile_id, window);
                self.sync_active_workspace_space();
                self.refresh_keyboard_focus();
                self.broadcast_focus_changed();
                self.request_redraw();
                return;
            }

            let tile_id = self.allocate_tile_id();
            let class = x11.class();
            let app_id = if !class.is_empty() {
                class
            } else {
                x11.instance()
            };
            let raw_title = x11.title();
            let title = if raw_title.is_empty() {
                None
            } else {
                Some(raw_title)
            };

            let commits = self
                .workspaces
                .map_window(tile_id, &app_id, title.as_deref());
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
            let mapped_on_active_workspace = self.workspaces.window_workspace(tile_id)
                == Some(self.workspaces.active_workspace());
            if mapped_on_active_workspace {
                self.on_demand_layer_focus = None;
            }

            let rect = Rectangle::<i32, Logical>::new(
                (initial_rect.x, initial_rect.y).into(),
                (initial_rect.width as i32, initial_rect.height as i32).into(),
            );
            let _ = x11.configure(rect);
            let _ = x11.set_fullscreen(is_fullscreen);
            let _ = x11.set_mapped(true);

            let wl_surface_id = x11.wl_surface().map(|surface| surface.id());
            let window = Window::new_x11_window(x11);
            self.x11_window_to_tile.insert(x11_id, tile_id);
            if let Some(surface_id) = wl_surface_id {
                self.surface_to_tile.insert(surface_id, tile_id);
            }
            self.tile_to_window.insert(tile_id, window);

            for (moved_id, moved_rect) in deduped_commits {
                if moved_id != tile_id {
                    self.apply_window_rect(moved_id, moved_rect);
                }
            }

            self.sync_active_workspace_space();
            self.refresh_keyboard_focus();
            self.broadcast_focus_changed();
            self.request_redraw();
        }

        fn unmap_x11_window(&mut self, window: &X11Surface) {
            let x11_id = window.window_id();
            self.xwayland_runtime
                .override_redirect_order
                .retain(|&id| id != x11_id);

            if let Some(or_window) = self
                .xwayland_runtime
                .override_redirect_windows
                .remove(&x11_id)
            {
                self.space.unmap_elem(&or_window);
                self.request_redraw();
            }

            if let Some(tile_id) = self.x11_window_to_tile.remove(&x11_id) {
                if let Some(wl_surface) = window.wl_surface() {
                    self.surface_to_tile.remove(&wl_surface.id());
                }
                self.surface_to_tile.retain(|_, id| *id != tile_id);
                if self
                    .floating_drag
                    .is_some_and(|drag| drag.tile_id == tile_id)
                {
                    self.floating_drag = None;
                }
                self.floating_z_order.retain(|&id| id != tile_id);
                if let Some(desktop_window) = self.tile_to_window.remove(&tile_id) {
                    self.space.unmap_elem(&desktop_window);
                }
                let _ = self.workspaces.unmap_window(tile_id);
                self.refresh_keyboard_focus();
                self.broadcast_focus_changed();
                self.request_redraw();
            }
        }

        pub(crate) fn cleanup_xwayland_state(&mut self) {
            self.xwayland_runtime.wm = None;
            self.xwayland_runtime.display_number = None;
            self.xwayland_runtime.client = None;

            let or_windows: Vec<Window> = self
                .xwayland_runtime
                .override_redirect_windows
                .drain()
                .map(|(_, window)| window)
                .collect();
            self.xwayland_runtime.override_redirect_order.clear();
            for window in or_windows {
                self.space.unmap_elem(&window);
            }

            let tile_ids: Vec<_> = self
                .x11_window_to_tile
                .drain()
                .map(|(_, tile_id)| tile_id)
                .collect();
            for tile_id in tile_ids {
                self.surface_to_tile.retain(|_, id| *id != tile_id);
                if self
                    .floating_drag
                    .is_some_and(|drag| drag.tile_id == tile_id)
                {
                    self.floating_drag = None;
                }
                self.floating_z_order.retain(|&id| id != tile_id);
                if let Some(desktop_window) = self.tile_to_window.remove(&tile_id) {
                    self.space.unmap_elem(&desktop_window);
                }
                let _ = self.workspaces.unmap_window(tile_id);
            }

            self.sync_active_workspace_space();
            self.refresh_keyboard_focus();
            self.broadcast_focus_changed();
            self.request_redraw();
        }
    }

    impl XWaylandShellHandler for TychoCompositorState {
        fn xwayland_shell_state(&mut self) -> &mut XWaylandShellState {
            &mut self.xwayland_shell_state
        }

        fn surface_associated(&mut self, _xwm: XwmId, wl_surface: WlSurface, surface: X11Surface) {
            let x11_id = surface.window_id();
            if surface.is_override_redirect() {
                if let Some(window) = self.xwayland_runtime.override_redirect_windows.get(&x11_id) {
                    window.on_commit();
                }
                self.request_redraw();
                return;
            }

            if let Some(&tile_id) = self.x11_window_to_tile.get(&x11_id) {
                self.surface_to_tile.insert(wl_surface.id(), tile_id);
                if let Some(desktop_window) = self.tile_to_window.get(&tile_id) {
                    desktop_window.on_commit();
                }
                self.refresh_keyboard_focus();
                self.request_redraw();
            }
        }
    }

    impl XwmHandler for TychoCompositorState {
        fn xwm_state(&mut self, _xwm: XwmId) -> &mut X11Wm {
            self.xwayland_runtime
                .wm
                .as_mut()
                .expect("XwmHandler invoked without an active X11Wm")
        }

        fn new_window(&mut self, _xwm: XwmId, _window: X11Surface) {}

        fn new_override_redirect_window(&mut self, _xwm: XwmId, _window: X11Surface) {}

        fn map_window_request(&mut self, _xwm: XwmId, window: X11Surface) {
            if window.is_override_redirect() {
                return;
            }
            self.map_managed_x11_window(window);
        }

        fn mapped_override_redirect_window(&mut self, _xwm: XwmId, window: X11Surface) {
            let loc = window.geometry().loc;
            let x11_id = window.window_id();
            let desktop_window = Window::new_x11_window(window);
            desktop_window.on_commit();
            self.space.map_element(desktop_window.clone(), loc, false);
            self.xwayland_runtime
                .override_redirect_windows
                .insert(x11_id, desktop_window);
            self.xwayland_runtime
                .override_redirect_order
                .retain(|&id| id != x11_id);
            self.xwayland_runtime.override_redirect_order.push(x11_id);
            self.reapply_active_workspace_z_order();
            self.request_redraw();
        }

        fn unmapped_window(&mut self, _xwm: XwmId, window: X11Surface) {
            self.unmap_x11_window(&window);
        }

        fn destroyed_window(&mut self, _xwm: XwmId, window: X11Surface) {
            self.unmap_x11_window(&window);
        }

        fn configure_request(
            &mut self,
            _xwm: XwmId,
            window: X11Surface,
            x: Option<i32>,
            y: Option<i32>,
            w: Option<u32>,
            h: Option<u32>,
            _reorder: Option<Reorder>,
        ) {
            if window.is_override_redirect() {
                let mut geo = window.geometry();
                if let Some(x) = x {
                    geo.loc.x = x;
                }
                if let Some(y) = y {
                    geo.loc.y = y;
                }
                if let Some(w) = w {
                    geo.size.w = clamp_x11_dimension(w);
                }
                if let Some(h) = h {
                    geo.size.h = clamp_x11_dimension(h);
                }
                let _ = window.configure(geo);
                return;
            }

            if let Some(&tile_id) = self.x11_window_to_tile.get(&window.window_id()) {
                match self.workspaces.window_mode(tile_id) {
                    Some(WindowMode::Floating(current_rect)) => {
                        let req_w = w
                            .map(clamp_x11_dimension)
                            .unwrap_or_else(|| clamp_x11_dimension(current_rect.width));
                        let req_h = h
                            .map(clamp_x11_dimension)
                            .unwrap_or_else(|| clamp_x11_dimension(current_rect.height));
                        let proposed = PixelRect {
                            x: x.unwrap_or(current_rect.x),
                            y: y.unwrap_or(current_rect.y),
                            width: req_w as u32,
                            height: req_h as u32,
                        };
                        let committed = self
                            .workspaces
                            .set_floating_rect(tile_id, proposed)
                            .unwrap_or(proposed);
                        let req_rect = Rectangle::<i32, Logical>::new(
                            (committed.x, committed.y).into(),
                            (
                                clamp_x11_dimension(committed.width),
                                clamp_x11_dimension(committed.height),
                            )
                                .into(),
                        );
                        let _ = window.configure(req_rect);
                        if self.workspaces.window_workspace(tile_id)
                            == Some(self.workspaces.active_workspace())
                        {
                            if let Some(desktop_window) = self.tile_to_window.get(&tile_id).cloned()
                            {
                                self.space.map_element(desktop_window, req_rect.loc, false);
                                self.reapply_active_workspace_z_order();
                                self.request_redraw();
                            }
                        }
                    }
                    _ => {
                        let committed = self
                            .workspaces
                            .window_rect(tile_id)
                            .unwrap_or_else(|| self.workspaces.usable_area());
                        let rect = Rectangle::<i32, Logical>::new(
                            (committed.x, committed.y).into(),
                            (committed.width as i32, committed.height as i32).into(),
                        );
                        let _ = window.configure(rect);
                    }
                }
            } else {
                let mut geo = window.geometry();
                if let Some(x) = x {
                    geo.loc.x = x;
                }
                if let Some(y) = y {
                    geo.loc.y = y;
                }
                if let Some(w) = w {
                    geo.size.w = clamp_x11_dimension(w);
                }
                if let Some(h) = h {
                    geo.size.h = clamp_x11_dimension(h);
                }
                let _ = window.configure(geo);
            }
        }

        fn configure_notify(
            &mut self,
            _xwm: XwmId,
            window: X11Surface,
            geometry: Rectangle<i32, Logical>,
            _above: Option<X11Window>,
        ) {
            if window.is_override_redirect() {
                if let Some(desktop_window) = self
                    .xwayland_runtime
                    .override_redirect_windows
                    .get(&window.window_id())
                    .cloned()
                {
                    self.space
                        .map_element(desktop_window.clone(), geometry.loc, false);
                    desktop_window.on_commit();
                    self.reapply_active_workspace_z_order();
                    self.request_redraw();
                }
            }
        }

        fn fullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
            if let Some(&tile_id) = self.x11_window_to_tile.get(&window.window_id()) {
                if let Ok(commits) = self.workspaces.set_fullscreen(tile_id, true) {
                    for (id, rect) in deduplicate_commits(commits) {
                        self.apply_window_rect(id, rect);
                    }
                    self.refresh_keyboard_focus();
                }
            } else {
                let _ = window.set_fullscreen(true);
            }
        }

        fn unfullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
            if let Some(&tile_id) = self.x11_window_to_tile.get(&window.window_id()) {
                if let Ok(commits) = self.workspaces.set_fullscreen(tile_id, false) {
                    for (id, rect) in deduplicate_commits(commits) {
                        self.apply_window_rect(id, rect);
                    }
                    self.refresh_keyboard_focus();
                }
            } else {
                let _ = window.set_fullscreen(false);
            }
        }

        fn resize_request(
            &mut self,
            _xwm: XwmId,
            _window: X11Surface,
            _button: u32,
            _resize_edge: ResizeEdge,
        ) {
        }

        fn move_request(&mut self, _xwm: XwmId, _window: X11Surface, _button: u32) {}

        fn new_selection(
            &mut self,
            _xwm: XwmId,
            _selection: SelectionTarget,
            _mime_types: Vec<String>,
        ) {
        }

        fn send_selection(
            &mut self,
            _xwm: XwmId,
            _selection: SelectionTarget,
            _mime_type: String,
            _fd: OwnedFd,
        ) {
        }

        fn disconnected(&mut self, _xwm: XwmId) {
            self.cleanup_xwayland_state();
        }
    }

    delegate_xwayland_shell!(TychoCompositorState);
}

#[cfg(feature = "xwayland")]
pub(crate) use runtime::XWaylandRuntime;

#[cfg(test)]
mod tests {
    use super::{clamp_x11_dimension, xft_dpi_for_scale};

    #[test]
    fn xft_dpi_for_scale_computes_xsettings_fixed_point() {
        assert_eq!(xft_dpi_for_scale(1.0), 98_304);
        assert_eq!(xft_dpi_for_scale(1.5), 147_456);
        assert_eq!(xft_dpi_for_scale(2.0), 196_608);
        assert_eq!(xft_dpi_for_scale(0.0), 98_304);
        assert_eq!(xft_dpi_for_scale(-1.0), 98_304);
        assert_eq!(xft_dpi_for_scale(f64::NAN), 98_304);
        assert_eq!(xft_dpi_for_scale(f64::INFINITY), 98_304);
    }

    #[test]
    fn clamp_x11_dimension_enforces_positive_i32_bounds() {
        assert_eq!(clamp_x11_dimension(0), 1);
        assert_eq!(clamp_x11_dimension(1), 1);
        assert_eq!(clamp_x11_dimension(640), 640);
        assert_eq!(clamp_x11_dimension(u32::MAX), i32::MAX);
    }

    #[cfg(feature = "xwayland")]
    #[test]
    fn xwayland_shell_global_hidden_from_regular_clients_and_defaults_inactive() {
        use std::collections::HashSet;
        use std::os::unix::net::UnixStream;
        use std::sync::Arc;
        use std::thread;
        use std::time::Duration;

        use smithay::reexports::wayland_server::Display;
        use wayland_client::protocol::{wl_callback, wl_registry};
        use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};

        use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
        use crate::state::{ClientState, TychoCompositorState};

        #[derive(Default)]
        struct GlobalCollector {
            globals: HashSet<String>,
            sync_done: bool,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for GlobalCollector {
            fn event(
                state: &mut Self,
                _registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if let wl_registry::Event::Global { interface, .. } = event {
                    state.globals.insert(interface);
                }
            }
        }

        impl Dispatch<wl_callback::WlCallback, ()> for GlobalCollector {
            fn event(
                state: &mut Self,
                _callback: &wl_callback::WlCallback,
                event: wl_callback::Event,
                _: &(),
                _: &Connection,
                _qh: &QueueHandle<Self>,
            ) {
                if matches!(event, wl_callback::Event::Done { .. }) {
                    state.sync_done = true;
                }
            }
        }

        fn roundtrip(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            event_queue: &mut EventQueue<GlobalCollector>,
            client: &mut GlobalCollector,
        ) {
            client.sync_done = false;
            let _cb = conn.display().sync(&event_queue.handle(), ());
            let _ = conn.flush();
            for _ in 0..400 {
                let _ = display.dispatch_clients(state);
                let _ = display.flush_clients();
                let _ = event_queue.dispatch_pending(client);
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                let _ = event_queue.dispatch_pending(client);
                if client.sync_done {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            }
            panic!("Wayland roundtrip did not complete");
        }

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(
            display.handle(),
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            None,
        );
        assert_eq!(state.xwayland_display(), None);

        let (server_stream, client_stream) =
            UnixStream::pair().expect("failed to create UnixStream pair");
        client_stream
            .set_nonblocking(true)
            .expect("failed to set client stream nonblocking");

        display
            .handle()
            .insert_client(server_stream, Arc::new(ClientState::default()))
            .expect("failed to insert regular Wayland client");

        let conn = Connection::from_socket(client_stream)
            .expect("failed to construct wayland-client Connection");
        let mut event_queue = conn.new_event_queue::<GlobalCollector>();
        let qh = event_queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut collector = GlobalCollector::default();
        roundtrip(
            &mut display,
            &mut state,
            &conn,
            &mut event_queue,
            &mut collector,
        );

        assert!(
            !collector.globals.contains("xwayland_shell_v1"),
            "xwayland_shell_v1 must not be advertised to regular non-XWayland clients; got {:?}",
            collector.globals
        );
        for expected in [
            "wl_compositor",
            "wl_shm",
            "wl_output",
            "wl_seat",
            "xdg_wm_base",
            "zwlr_layer_shell_v1",
            "wp_viewporter",
            "wp_fractional_scale_manager_v1",
            "ext_session_lock_manager_v1",
            "zwlr_screencopy_manager_v1",
        ] {
            assert!(
                collector.globals.contains(expected),
                "expected regular Wayland global `{expected}` to remain advertised; got {:?}",
                collector.globals
            );
        }
    }
}
