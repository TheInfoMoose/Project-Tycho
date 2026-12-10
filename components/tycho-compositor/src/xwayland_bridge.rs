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
        pub(super) override_redirect_windows: HashMap<u32, Window>,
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
                    self.apply_window_rect_no_z_order(moved_id, moved_rect);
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
                    self.clear_stale_floating_drag();
                    for (id, rect) in deduplicate_commits(commits) {
                        self.apply_window_rect_no_z_order(id, rect);
                    }
                    self.reapply_active_workspace_z_order();
                    self.refresh_keyboard_focus();
                }
            } else {
                let _ = window.set_fullscreen(true);
            }
        }

        fn unfullscreen_request(&mut self, _xwm: XwmId, window: X11Surface) {
            if let Some(&tile_id) = self.x11_window_to_tile.get(&window.window_id()) {
                if let Ok(commits) = self.workspaces.set_fullscreen(tile_id, false) {
                    self.clear_stale_floating_drag();
                    for (id, rect) in deduplicate_commits(commits) {
                        self.apply_window_rect_no_z_order(id, rect);
                    }
                    self.reapply_active_workspace_z_order();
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

    #[cfg(feature = "xwayland")]
    #[test]
    fn xwayland_managed_floating_override_redirect_and_disconnect_lifecycle() {
        use std::ffi::OsString;
        use std::fs;
        use std::path::PathBuf;
        use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

        use smithay::reexports::wayland_server::Resource;
        use smithay::xwayland::XwmHandler;
        use tycho_tiler::PixelRect;
        use x11rb::connection::Connection as X11Connection;
        use x11rb::protocol::xproto::{
            ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, WindowClass,
        };
        use x11rb::rust_connection::RustConnection;

        use crate::input::CompositorAction;
        use crate::state::{init_headless_compositor, HeadlessBootstrap, TEST_ENV_LOCK};

        struct RuntimeDirGuard {
            dir: PathBuf,
            prev_xdg_runtime_dir: Option<OsString>,
        }

        impl RuntimeDirGuard {
            fn new() -> Self {
                let nanos = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("system clock before epoch")
                    .as_nanos();
                let dir = std::env::temp_dir().join(format!(
                    "tycho-compositor-xwayland-e2e-{}-{nanos}",
                    std::process::id()
                ));
                fs::create_dir_all(&dir).expect("failed to create temp XDG_RUNTIME_DIR");
                let prev_xdg_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
                std::env::set_var("XDG_RUNTIME_DIR", &dir);
                Self {
                    dir,
                    prev_xdg_runtime_dir,
                }
            }
        }

        impl Drop for RuntimeDirGuard {
            fn drop(&mut self) {
                match self.prev_xdg_runtime_dir.as_ref() {
                    Some(val) => std::env::set_var("XDG_RUNTIME_DIR", val),
                    None => std::env::remove_var("XDG_RUNTIME_DIR"),
                }
                let _ = fs::remove_dir_all(&self.dir);
            }
        }

        fn drive_until(
            bootstrap: &mut HeadlessBootstrap,
            timeout: Duration,
            description: &str,
            mut predicate: impl FnMut(&mut crate::state::TychoCompositorState) -> bool,
        ) {
            let deadline = Instant::now() + timeout;
            loop {
                bootstrap
                    .event_loop
                    .dispatch(Some(Duration::from_millis(5)), &mut bootstrap.state)
                    .expect("event loop dispatch failed");
                let _ = bootstrap.state.display_handle.flush_clients();
                if predicate(&mut bootstrap.state) {
                    return;
                }
                assert!(
                    Instant::now() < deadline,
                    "timed out after {timeout:?} waiting for: {description}"
                );
            }
        }

        fn find_xwayland_in_path() -> bool {
            use std::os::unix::fs::PermissionsExt;

            let Some(path_var) = std::env::var_os("PATH") else {
                return false;
            };
            std::env::split_paths(&path_var).any(|dir| {
                let candidate = dir.join("Xwayland");
                fs::metadata(&candidate)
                    .is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
            })
        }

        fn x11_unix_socket_dir_accessible() -> Result<(), String> {
            use std::os::unix::net::UnixListener;

            let x11_dir = PathBuf::from("/tmp/.X11-unix");
            if !x11_dir.exists() {
                if let Err(err) = fs::create_dir(&x11_dir) {
                    if err.kind() != std::io::ErrorKind::AlreadyExists {
                        return Err(format!("cannot create /tmp/.X11-unix: {err}"));
                    }
                }
            }
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let probe_path = x11_dir.join(format!(".tycho-probe-{}-{nanos}", std::process::id()));
            match UnixListener::bind(&probe_path) {
                Ok(listener) => {
                    drop(listener);
                    let _ = fs::remove_file(&probe_path);
                    Ok(())
                }
                Err(err) => Err(format!("cannot bind socket in /tmp/.X11-unix: {err}")),
            }
        }

        if !find_xwayland_in_path() {
            eprintln!("skipping xwayland live test: `Xwayland` binary not found on PATH");
            return;
        }
        if let Err(reason) = x11_unix_socket_dir_accessible() {
            eprintln!("skipping xwayland live test in restricted sandbox: {reason}");
            return;
        }

        let _env_guard = TEST_ENV_LOCK.lock().expect("env mutex poisoned");
        let runtime_guard = RuntimeDirGuard::new();
        let ipc_sock = runtime_guard.dir.join("tycho-compositor.sock");

        let mut bootstrap = init_headless_compositor(1920, 1080, ipc_sock)
            .expect("init_headless_compositor should succeed");
        if let Err(err) = bootstrap
            .state
            .spawn_xwayland(bootstrap.event_loop.handle())
        {
            if err.contains("Permission denied")
                || err.contains("Read-only file system")
                || err.contains("Operation not permitted")
            {
                eprintln!("skipping xwayland live test in restricted sandbox: {err}");
                return;
            }
            panic!("spawn_xwayland should succeed: {err}");
        }

        drive_until(
            &mut bootstrap,
            Duration::from_secs(10),
            "XWayland display readiness",
            |state| state.xwayland_display().is_some(),
        );
        let display_num = bootstrap
            .state
            .xwayland_display()
            .expect("XWayland display number should be set");

        let (x11_conn, screen_num) = RustConnection::connect(Some(&format!(":{display_num}")))
            .expect("failed to connect x11rb client to rootless XWayland");
        let screen = &x11_conn.setup().roots[screen_num];
        let root = screen.root;
        let white_pixel = screen.white_pixel;
        let black_pixel = screen.black_pixel;

        // 1. Managed X11 window mapping (BUG-0041).
        let managed_win = x11_conn
            .generate_id()
            .expect("failed to allocate managed X11 window id");
        x11_conn
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                managed_win,
                root,
                0,
                0,
                320,
                240,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new().background_pixel(white_pixel),
            )
            .expect("create_window failed for managed X11 window");
        x11_conn
            .map_window(managed_win)
            .expect("map_window failed for managed X11 window");
        x11_conn
            .flush()
            .expect("flush failed after mapping managed X11 window");

        drive_until(
            &mut bootstrap,
            Duration::from_secs(10),
            "managed X11 window mapping and wl_surface association",
            |state| {
                let Some(&tile_id) = state.x11_window_to_tile.get(&managed_win) else {
                    return false;
                };
                state
                    .tile_to_window
                    .get(&tile_id)
                    .and_then(|win| win.x11_surface())
                    .and_then(|x11| x11.wl_surface())
                    .is_some_and(|wl| state.surface_to_tile.get(&wl.id()) == Some(&tile_id))
            },
        );

        let tile_id = *bootstrap
            .state
            .x11_window_to_tile
            .get(&managed_win)
            .expect("managed X11 window should have a TileId");
        assert!(
            bootstrap.state.workspaces.window_rect(tile_id).is_some(),
            "allocated TileId {tile_id:?} should exist in WorkspaceSet"
        );
        let managed_window = bootstrap
            .state
            .tile_to_window
            .get(&tile_id)
            .expect("managed TileId should exist in tile_to_window")
            .clone();
        assert!(
            bootstrap
                .state
                .space
                .elements()
                .any(|elem| elem == &managed_window),
            "managed X11 Window should be mapped in Space"
        );
        let managed_wl_surface = managed_window
            .x11_surface()
            .and_then(|x11| x11.wl_surface())
            .expect("managed X11 window should have an associated wl_surface");
        let keyboard_focus = bootstrap
            .state
            .seat
            .get_keyboard()
            .expect("seat should have keyboard")
            .current_focus();
        assert_eq!(
            keyboard_focus.map(|surface| surface.id()),
            Some(managed_wl_surface.id()),
            "seat keyboard focus should match the managed X11 window's wl_surface"
        );

        // 2. Floating configure_request WorkspaceSet sync (BUG-0045).
        let _ = bootstrap
            .state
            .apply_action(CompositorAction::ToggleFloating);
        let _ = bootstrap.state.display_handle.flush_clients();

        let requested_rect = PixelRect {
            x: 120,
            y: 140,
            width: 640,
            height: 480,
        };
        x11_conn
            .configure_window(
                managed_win,
                &ConfigureWindowAux::new()
                    .x(requested_rect.x)
                    .y(requested_rect.y)
                    .width(requested_rect.width)
                    .height(requested_rect.height),
            )
            .expect("configure_window failed for floating managed X11 window");
        x11_conn
            .flush()
            .expect("flush failed after floating configure_window");

        drive_until(
            &mut bootstrap,
            Duration::from_secs(10),
            "floating X11 configure_request sync into WorkspaceSet",
            |state| state.workspaces.window_rect(tile_id) == Some(requested_rect),
        );

        bootstrap.state.sync_active_workspace_space();
        assert_eq!(
            bootstrap.state.workspaces.window_rect(tile_id),
            Some(requested_rect),
            "sync_active_workspace_space must preserve the floating X11 rect without snap-back"
        );

        // 3. Override-redirect Window::on_commit() & top z-order (BUG-0044).
        let or_win = x11_conn
            .generate_id()
            .expect("failed to allocate override-redirect X11 window id");
        x11_conn
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                or_win,
                root,
                200,
                200,
                160,
                120,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new()
                    .override_redirect(1)
                    .background_pixel(black_pixel),
            )
            .expect("create_window failed for override-redirect X11 window");
        x11_conn
            .map_window(or_win)
            .expect("map_window failed for override-redirect X11 window");
        x11_conn
            .flush()
            .expect("flush failed after mapping override-redirect X11 window");

        drive_until(
            &mut bootstrap,
            Duration::from_secs(10),
            "override-redirect X11 window commit and non-empty bbox",
            |state| {
                let Some(window) = state
                    .xwayland_runtime
                    .override_redirect_windows
                    .get(&or_win)
                else {
                    return false;
                };
                let has_wl_surface = window
                    .x11_surface()
                    .and_then(|x11| x11.wl_surface())
                    .is_some();
                let bbox = window.bbox();
                has_wl_surface && bbox.size.w > 0 && bbox.size.h > 0
            },
        );

        let or_window = bootstrap
            .state
            .xwayland_runtime
            .override_redirect_windows
            .get(&or_win)
            .expect("override-redirect window should be tracked")
            .clone();
        let or_wl_surface = or_window
            .x11_surface()
            .and_then(|x11| x11.wl_surface())
            .expect("override-redirect window should have a committed wl_surface");
        assert!(
            bootstrap
                .state
                .window_for_wl_surface(&or_wl_surface)
                .is_some(),
            "window_for_wl_surface must resolve the override-redirect wl_surface"
        );

        bootstrap.state.reapply_active_workspace_z_order();
        let elements: Vec<_> = bootstrap.state.space.elements().cloned().collect();
        let managed_pos = elements
            .iter()
            .position(|elem| elem == &managed_window)
            .expect("managed X11 window should remain in Space");
        let or_pos = elements
            .iter()
            .position(|elem| elem == &or_window)
            .expect("override-redirect X11 window should be in Space");
        assert!(
            or_pos > managed_pos,
            "override-redirect window (idx {or_pos}) must sit strictly above managed window (idx {managed_pos})"
        );
        let (hit_window, _hit_loc) = bootstrap
            .state
            .space
            .element_under((220.0, 220.0))
            .expect("space.element_under(220, 220) should hit the override-redirect window");
        assert_eq!(
            hit_window, &or_window,
            "space.element_under(220, 220) must hit the override-redirect window first"
        );

        // 4. XwmHandler::disconnected cleanup (BUG-0045).
        let xwm_id = bootstrap
            .state
            .xwayland_runtime
            .wm
            .as_ref()
            .expect("active X11Wm should exist before disconnect")
            .id();
        XwmHandler::disconnected(&mut bootstrap.state, xwm_id);

        assert_eq!(bootstrap.state.xwayland_display(), None);
        assert!(bootstrap.state.x11_window_to_tile.is_empty());
        assert!(bootstrap
            .state
            .xwayland_runtime
            .override_redirect_windows
            .is_empty());
        assert!(bootstrap.state.tile_to_window.is_empty());
        assert!(bootstrap.state.surface_to_tile.is_empty());
        assert_eq!(bootstrap.state.workspaces.focused_window(), None);
        assert_eq!(bootstrap.state.space.elements().count(), 0);

        drop(x11_conn);
        drop(bootstrap);
        drop(runtime_guard);
    }
}
