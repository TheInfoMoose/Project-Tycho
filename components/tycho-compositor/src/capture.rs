use std::sync::Mutex;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::{Buffer as AllocatorBuffer, Fourcc};
use smithay::backend::renderer::utils::RendererSurfaceStateUserData;
use smithay::desktop::{layer_map_for_output, PopupManager};
use smithay::output::Output;
use smithay::reexports::wayland_server::backend::GlobalId;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_shm;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Logical, Physical, Point, Rectangle, Size, Transform};
use smithay::wayland::compositor::{with_surface_tree_upward, TraversalAction};
use smithay::wayland::dmabuf::{
    get_dmabuf, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier,
};
use smithay::wayland::fractional_scale::FractionalScaleHandler;
use smithay::wayland::shell::wlr_layer::Layer;
use smithay::wayland::shm::{with_buffer_contents, with_buffer_contents_mut, BufferAccessError};
use smithay::{delegate_dmabuf, delegate_fractional_scale, delegate_viewporter};
use wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_frame_v1::{
    self, Flags as ScreencopyFlags, ZwlrScreencopyFrameV1,
};
use wayland_protocols_wlr::screencopy::v1::server::zwlr_screencopy_manager_v1::{
    self, ZwlrScreencopyManagerV1,
};

use crate::state::TychoCompositorState;

const SCREENCOPY_MANAGER_VERSION: u32 = 3;

/// Background clear color `[R, G, B, A]` matching the compositor's winit/DRM clear color.
#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
const CLEAR_COLOR_F32: [f32; 4] = [0.08, 0.09, 0.11, 1.0];

/// Solid-black RGBA clear color used while `ext-session-lock-v1` is active.
#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
const LOCK_BLACKOUT_COLOR_F32: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Pre-quantized little-endian BGRA clear pixel for `[0.08, 0.09, 0.11, 1.0]`.
const CLEAR_BGRA: [u8; 4] = [28, 23, 20, 255];

/// Solid-black little-endian BGRA clear pixel used while `ext-session-lock-v1` is active.
const LOCK_BLACKOUT_BGRA: [u8; 4] = [0, 0, 0, 255];

/// Owns the advertised `zwlr_screencopy_manager_v1` (v3) global and queued frame captures.
pub struct ScreencopyManagerState {
    _global: GlobalId,
    pending: Vec<PendingScreencopy>,
}

impl ScreencopyManagerState {
    /// Registers the `zwlr_screencopy_manager_v1` (v3) global on `display_handle`.
    pub fn new(display_handle: &DisplayHandle) -> Self {
        let global = display_handle
            .create_global::<TychoCompositorState, ZwlrScreencopyManagerV1, ()>(
                SCREENCOPY_MANAGER_VERSION,
                (),
            );
        Self {
            _global: global,
            pending: Vec::new(),
        }
    }

    /// Returns `true` when at least one live non-damage-gated capture is waiting.
    pub(crate) fn has_immediate(&self) -> bool {
        self.pending
            .iter()
            .any(|capture| !capture.wait_for_damage && capture.frame.is_alive())
    }

    fn push_pending(&mut self, capture: PendingScreencopy) {
        self.pending.push(capture);
    }

    fn remove_frame(&mut self, frame: &ZwlrScreencopyFrameV1) {
        self.pending.retain(|capture| capture.frame != *frame);
    }

    fn take_ready(&mut self, damaged: bool) -> Vec<PendingScreencopy> {
        let mut ready = Vec::new();
        let mut remaining = Vec::new();
        for capture in self.pending.drain(..) {
            if !capture.frame.is_alive() {
                continue;
            }
            if capture.wait_for_damage && !damaged {
                remaining.push(capture);
            } else {
                ready.push(capture);
            }
        }
        self.pending = remaining;
        ready
    }
}

#[derive(Debug, Clone, Copy)]
struct CaptureGeometry {
    physical_region: Rectangle<i32, Physical>,
    phys_w: u32,
    phys_h: u32,
}

#[derive(Debug)]
struct ScreencopyFrameInner {
    used_or_terminated: bool,
    geometry: Option<CaptureGeometry>,
    output_name: Option<String>,
    overlay_cursor: bool,
}

/// Per-resource state attached to each `zwlr_screencopy_frame_v1` object.
pub struct ScreencopyFrameData {
    inner: Mutex<ScreencopyFrameInner>,
}

impl ScreencopyFrameData {
    fn new(
        geometry: Option<CaptureGeometry>,
        output_name: Option<String>,
        terminated: bool,
        overlay_cursor: bool,
    ) -> Self {
        Self {
            inner: Mutex::new(ScreencopyFrameInner {
                used_or_terminated: terminated,
                geometry,
                output_name,
                overlay_cursor,
            }),
        }
    }
}

enum CaptureTarget {
    Shm {
        buffer: WlBuffer,
        format: wl_shm::Format,
    },
    Dmabuf {
        _buffer: WlBuffer,
        #[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
        dmabuf: Dmabuf,
    },
}

struct PendingScreencopy {
    frame: ZwlrScreencopyFrameV1,
    output_name: String,
    target: CaptureTarget,
    physical_region: Rectangle<i32, Physical>,
    phys_w: u32,
    phys_h: u32,
    wait_for_damage: bool,
    overlay_cursor: bool,
}

impl FractionalScaleHandler for TychoCompositorState {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        self.track_fractional_scale_surface(&surface);
        self.sync_surface_fractional_scale(&surface);
    }
}

impl DmabufHandler for TychoCompositorState {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: Dmabuf,
        notifier: ImportNotifier,
    ) {
        let size = dmabuf.size();
        if size.w > 0
            && size.h > 0
            && self.supports_dmabuf_format(dmabuf.format())
            && self.validate_dmabuf_import(&dmabuf)
        {
            let _ = notifier.successful::<Self>();
        } else {
            notifier.failed();
        }
    }
}

delegate_viewporter!(TychoCompositorState);
delegate_fractional_scale!(TychoCompositorState);
delegate_dmabuf!(TychoCompositorState);

fn output_logical_dimensions(state: &TychoCompositorState, output: &Output) -> (u32, u32) {
    if let Some(rect) = state.output_logical_rect(&output.name()) {
        return (rect.width.max(1), rect.height.max(1));
    }
    if output == &state.output {
        return state.workspaces.output_dimensions();
    }
    let scale = output.current_scale().fractional_scale();
    let effective_scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    if let Some(mode) = output.current_mode() {
        (
            ((mode.size.w.max(1) as f64) / effective_scale)
                .round()
                .max(1.0) as u32,
            ((mode.size.h.max(1) as f64) / effective_scale)
                .round()
                .max(1.0) as u32,
        )
    } else {
        state.workspaces.output_dimensions()
    }
}

fn output_logical_origin(state: &TychoCompositorState, output: &Output) -> Point<i32, Logical> {
    if let Some(rect) = state.output_logical_rect(&output.name()) {
        Point::from((rect.x, rect.y))
    } else {
        output.current_location()
    }
}

fn output_physical_dimensions_for(state: &TychoCompositorState, output: &Output) -> (u32, u32) {
    if let Some(mode) = output.current_mode() {
        let w = u32::try_from(mode.size.w).unwrap_or(1).max(1);
        let h = u32::try_from(mode.size.h).unwrap_or(1).max(1);
        if matches!(
            output.current_transform(),
            Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
        ) {
            (h, w)
        } else {
            (w, h)
        }
    } else {
        let (lw, lh) = output_logical_dimensions(state, output);
        let scale = output.current_scale().fractional_scale();
        let w = ((lw as f64) * scale).round().max(1.0) as u32;
        let h = ((lh as f64) * scale).round().max(1.0) as u32;
        (w, h)
    }
}

fn compute_capture_geometry(
    state: &TychoCompositorState,
    output: &Output,
    requested: Rectangle<i32, Logical>,
) -> Option<CaptureGeometry> {
    if requested.size.w <= 0 || requested.size.h <= 0 {
        return None;
    }

    let (out_w, out_h) = output_logical_dimensions(state, output);
    let out_w_i32 = i32::try_from(out_w).unwrap_or(i32::MAX);
    let out_h_i32 = i32::try_from(out_h).unwrap_or(i32::MAX);

    let x0 = requested.loc.x.max(0);
    let y0 = requested.loc.y.max(0);
    let x1 = requested
        .loc
        .x
        .saturating_add(requested.size.w)
        .min(out_w_i32);
    let y1 = requested
        .loc
        .y
        .saturating_add(requested.size.h)
        .min(out_h_i32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }

    let clip_w = (x1 - x0) as u32;
    let clip_h = (y1 - y0) as u32;
    let scale = output.current_scale().fractional_scale();

    let (out_phys_w, out_phys_h) = output_physical_dimensions_for(state, output);
    let max_x = out_phys_w.saturating_sub(1) as i32;
    let max_y = out_phys_h.saturating_sub(1) as i32;

    let phys_x = (((x0 as f64) * scale).round().max(0.0) as i32).min(max_x);
    let phys_y = (((y0 as f64) * scale).round().max(0.0) as i32).min(max_y);
    let remaining_w = out_phys_w.saturating_sub(phys_x as u32).max(1);
    let remaining_h = out_phys_h.saturating_sub(phys_y as u32).max(1);
    let phys_w = (((clip_w as f64) * scale).round().max(1.0) as u32).min(remaining_w);
    let phys_h = (((clip_h as f64) * scale).round().max(1.0) as u32).min(remaining_h);

    Some(CaptureGeometry {
        physical_region: Rectangle::new(
            Point::from((phys_x, phys_y)),
            Size::from((phys_w as i32, phys_h as i32)),
        ),
        phys_w,
        phys_h,
    })
}

fn start_capture_frame(
    state: &TychoCompositorState,
    frame_new: New<ZwlrScreencopyFrameV1>,
    data_init: &mut DataInit<'_, TychoCompositorState>,
    wl_output: &smithay::reexports::wayland_server::protocol::wl_output::WlOutput,
    requested: Option<Rectangle<i32, Logical>>,
    overlay_cursor: bool,
) {
    let target_output = Output::from_resource(wl_output).and_then(|bound| {
        state
            .active_outputs()
            .into_iter()
            .find(|active| active == &bound)
    });
    let (geometry, output_name) = if let Some(target_output) = target_output {
        let req = requested.unwrap_or_else(|| {
            let (out_w, out_h) = output_logical_dimensions(state, &target_output);
            Rectangle::new(
                Point::from((0, 0)),
                Size::from((out_w as i32, out_h as i32)),
            )
        });
        let geom = compute_capture_geometry(state, &target_output, req);
        let name = geom.map(|_| target_output.name());
        (geom, name)
    } else {
        (None, None)
    };

    let terminated = geometry.is_none();
    let frame = data_init.init(
        frame_new,
        ScreencopyFrameData::new(geometry, output_name, terminated, overlay_cursor),
    );

    let Some(geom) = geometry else {
        frame.failed();
        return;
    };

    let stride = geom.phys_w.saturating_mul(4);
    frame.buffer(wl_shm::Format::Argb8888, geom.phys_w, geom.phys_h, stride);
    frame.buffer(wl_shm::Format::Xrgb8888, geom.phys_w, geom.phys_h, stride);
    if frame.version() >= 3 {
        if state.dmabuf_global.is_some() && state.supports_dmabuf_fourcc(Fourcc::Argb8888) {
            frame.linux_dmabuf(Fourcc::Argb8888 as u32, geom.phys_w, geom.phys_h);
        }
        frame.buffer_done();
    }
}

impl GlobalDispatch<ZwlrScreencopyManagerV1, ()> for TychoCompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<ZwlrScreencopyManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for TychoCompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        _resource: &ZwlrScreencopyManagerV1,
        request: zwlr_screencopy_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_screencopy_manager_v1::Request::CaptureOutput {
                frame,
                overlay_cursor,
                output,
            } => {
                start_capture_frame(state, frame, data_init, &output, None, overlay_cursor != 0);
            }
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                overlay_cursor,
                output,
                x,
                y,
                width,
                height,
            } => {
                let requested = Rectangle::new(Point::from((x, y)), Size::from((width, height)));
                start_capture_frame(
                    state,
                    frame,
                    data_init,
                    &output,
                    Some(requested),
                    overlay_cursor != 0,
                );
            }
            zwlr_screencopy_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

fn validate_capture_buffer(
    state: &TychoCompositorState,
    buffer: WlBuffer,
    phys_w: u32,
    phys_h: u32,
) -> Option<CaptureTarget> {
    let expected_w = i32::try_from(phys_w).ok()?;
    let expected_h = i32::try_from(phys_h).ok()?;
    let min_stride = expected_w.checked_mul(4)?;

    match with_buffer_contents(&buffer, |_ptr, _len, data| data) {
        Ok(data) => {
            if matches!(
                data.format,
                wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888
            ) && data.width == expected_w
                && data.height == expected_h
                && data.stride >= min_stride
                && data.offset >= 0
            {
                Some(CaptureTarget::Shm {
                    buffer,
                    format: data.format,
                })
            } else {
                None
            }
        }
        Err(BufferAccessError::NotManaged) => {
            let dmabuf = get_dmabuf(&buffer).ok()?;
            let size = dmabuf.size();
            if state.dmabuf_global.is_some()
                && state.supports_dmabuf_fourcc(Fourcc::Argb8888)
                && dmabuf.format().code == Fourcc::Argb8888
                && size.w == expected_w
                && size.h == expected_h
            {
                Some(CaptureTarget::Dmabuf {
                    #[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
                    dmabuf: dmabuf.clone(),
                    _buffer: buffer,
                })
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ScreencopyFrameData> for TychoCompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwlrScreencopyFrameV1,
        request: zwlr_screencopy_frame_v1::Request,
        data: &ScreencopyFrameData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_screencopy_frame_v1::Request::Copy { buffer } => {
                handle_copy_request(state, resource, data, buffer, false);
            }
            zwlr_screencopy_frame_v1::Request::CopyWithDamage { buffer } => {
                handle_copy_request(state, resource, data, buffer, true);
            }
            zwlr_screencopy_frame_v1::Request::Destroy => {
                state.screencopy_state.remove_frame(resource);
            }
            _ => {}
        }
    }
}

fn handle_copy_request(
    state: &mut TychoCompositorState,
    frame: &ZwlrScreencopyFrameV1,
    data: &ScreencopyFrameData,
    buffer: WlBuffer,
    wait_for_damage: bool,
) {
    let (geometry, output_name, overlay_cursor) = {
        let Ok(guard) = data.inner.lock() else {
            frame.failed();
            return;
        };
        if guard.used_or_terminated {
            frame.post_error(
                zwlr_screencopy_frame_v1::Error::AlreadyUsed,
                "screencopy frame has already been used or failed",
            );
            return;
        }
        (
            guard.geometry,
            guard.output_name.clone(),
            guard.overlay_cursor,
        )
    };

    let (Some(geom), Some(output_name)) = (geometry, output_name) else {
        frame.post_error(
            zwlr_screencopy_frame_v1::Error::AlreadyUsed,
            "screencopy frame has already failed",
        );
        return;
    };

    let Some(target) = validate_capture_buffer(state, buffer, geom.phys_w, geom.phys_h) else {
        frame.post_error(
            zwlr_screencopy_frame_v1::Error::InvalidBuffer,
            "buffer format or dimensions do not match screencopy frame",
        );
        return;
    };

    if let Ok(mut guard) = data.inner.lock() {
        guard.used_or_terminated = true;
    }

    state.screencopy_state.push_pending(PendingScreencopy {
        frame: frame.clone(),
        output_name,
        target,
        physical_region: geom.physical_region,
        phys_w: geom.phys_w,
        phys_h: geom.phys_h,
        wait_for_damage,
        overlay_cursor,
    });
}

fn emit_frame_ready(
    frame: &ZwlrScreencopyFrameV1,
    phys_w: u32,
    phys_h: u32,
    wait_for_damage: bool,
    elapsed: std::time::Duration,
) {
    frame.flags(ScreencopyFlags::empty());
    if wait_for_damage && frame.version() >= 2 {
        frame.damage(0, 0, phys_w, phys_h);
    }
    let secs = elapsed.as_secs();
    let tv_sec_hi = (secs >> 32) as u32;
    let tv_sec_lo = (secs & 0xFFFF_FFFF) as u32;
    let tv_nsec = elapsed.subsec_nanos();
    frame.ready(tv_sec_hi, tv_sec_lo, tv_nsec);
}

#[derive(Clone)]
struct SoftwareSurfaceLayer {
    surface: WlSurface,
    location: Point<i32, Logical>,
}

fn push_surface_with_popups(
    surfaces: &mut Vec<SoftwareSurfaceLayer>,
    root_surface: &WlSurface,
    surface_loc: Point<i32, Logical>,
    popup_parent_origin: Point<i32, Logical>,
) {
    surfaces.push(SoftwareSurfaceLayer {
        surface: root_surface.clone(),
        location: surface_loc,
    });
    for (popup, popup_offset) in PopupManager::popups_for_surface(root_surface) {
        let popup_loc = popup_parent_origin + popup_offset - popup.geometry().loc;
        surfaces.push(SoftwareSurfaceLayer {
            surface: popup.wl_surface().clone(),
            location: popup_loc,
        });
    }
}

fn collect_software_surfaces(
    state: &TychoCompositorState,
    output: &Output,
) -> Vec<SoftwareSurfaceLayer> {
    let mut surfaces = Vec::new();
    let out_origin = output_logical_origin(state, output);

    if state.is_session_locked() {
        if let Some(lock_surface) = state.lock_surface_for_output(&output.name()) {
            surfaces.push(SoftwareSurfaceLayer {
                surface: lock_surface.wl_surface().clone(),
                location: Point::from((0, 0)),
            });
        }
        return surfaces;
    }

    {
        let layer_map = layer_map_for_output(output);
        for layer_kind in [Layer::Background, Layer::Bottom] {
            for layer in layer_map.layers_on(layer_kind) {
                if let Some(geo) = layer_map.layer_geometry(layer) {
                    push_surface_with_popups(&mut surfaces, layer.wl_surface(), geo.loc, geo.loc);
                }
            }
        }
    }

    for window in state.space.elements() {
        let Some(loc) = state.space.element_location(window) else {
            continue;
        };
        let surface = window.toplevel().map(|t| t.wl_surface().clone());
        #[cfg(feature = "xwayland")]
        let surface = surface.or_else(|| window.x11_surface().and_then(|x| x.wl_surface()));
        if let Some(surface) = surface {
            let geom_loc = window.geometry().loc;
            let local_loc = loc - out_origin;
            push_surface_with_popups(&mut surfaces, &surface, local_loc - geom_loc, local_loc);
        }
    }

    {
        let layer_map = layer_map_for_output(output);
        for layer_kind in [Layer::Top, Layer::Overlay] {
            for layer in layer_map.layers_on(layer_kind) {
                if let Some(geo) = layer_map.layer_geometry(layer) {
                    push_surface_with_popups(&mut surfaces, layer.wl_surface(), geo.loc, geo.loc);
                }
            }
        }
    }

    surfaces
}

struct SoftwareCanvas<'a> {
    pixels: &'a mut [u8],
    width: u32,
    height: u32,
    format: wl_shm::Format,
    physical_region: Rectangle<i32, Physical>,
    scale: f64,
}

fn composite_surface_tree_software(
    root: &WlSurface,
    root_loc: Point<i32, Logical>,
    canvas: &mut SoftwareCanvas<'_>,
) {
    let dst_w = canvas.width;
    let dst_h = canvas.height;
    let dst_format = canvas.format;
    let scale = canvas.scale;
    let dst_stride = (dst_w as usize) * 4;
    let phys_x0 = canvas.physical_region.loc.x;
    let phys_y0 = canvas.physical_region.loc.y;
    let dst_pixels = &mut *canvas.pixels;

    with_surface_tree_upward(
        root,
        root_loc,
        |_, states, loc| {
            let mut next_loc = *loc;
            if let Some(data) = states.data_map.get::<RendererSurfaceStateUserData>() {
                if let Ok(guard) = data.lock() {
                    if let Some(view) = guard.view() {
                        next_loc += view.offset;
                    }
                }
            }
            TraversalAction::DoChildren(next_loc)
        },
        |_, states, loc| {
            let Some(data) = states.data_map.get::<RendererSurfaceStateUserData>() else {
                return;
            };
            let (wl_buffer, view) = {
                let Ok(guard) = data.lock() else {
                    return;
                };
                let (Some(buffer), Some(view)) = (guard.buffer(), guard.view()) else {
                    return;
                };
                ((*buffer).clone(), view)
            };

            if view.dst.w <= 0 || view.dst.h <= 0 {
                return;
            }

            let surface_loc = *loc + view.offset;
            let surf_x = surface_loc.x as f64;
            let surf_y = surface_loc.y as f64;
            let surf_w = view.dst.w as f64;
            let surf_h = view.dst.h as f64;

            let _ = with_buffer_contents(&wl_buffer, |src_ptr, src_len, src_data| {
                if !matches!(
                    src_data.format,
                    wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888
                ) || src_data.width <= 0
                    || src_data.height <= 0
                    || src_data.stride < src_data.width.saturating_mul(4)
                    || src_data.offset < 0
                {
                    return;
                }

                let required_end = (src_data.offset as usize)
                    .saturating_add((src_data.height as usize - 1) * (src_data.stride as usize))
                    .saturating_add((src_data.width as usize) * 4);
                if required_end > src_len {
                    return;
                }

                // Compute destination pixel bounding box overlapping this surface.
                let min_dx = ((surf_x * scale).floor() as i32 - phys_x0).max(0) as u32;
                let min_dy = ((surf_y * scale).floor() as i32 - phys_y0).max(0) as u32;
                let max_dx = (((surf_x + surf_w) * scale).ceil() as i32 - phys_x0)
                    .clamp(0, dst_w as i32) as u32;
                let max_dy = (((surf_y + surf_h) * scale).ceil() as i32 - phys_y0)
                    .clamp(0, dst_h as i32) as u32;

                if min_dx >= max_dx || min_dy >= max_dy {
                    return;
                }

                let src_src = view.src;
                let opaque_src = src_data.format == wl_shm::Format::Xrgb8888;
                let opaque_dst = dst_format == wl_shm::Format::Xrgb8888;

                for dy in min_dy..max_dy {
                    let ly = ((phys_y0 + dy as i32) as f64 + 0.5) / scale;
                    if ly < surf_y || ly >= surf_y + surf_h {
                        continue;
                    }
                    let v = (ly - surf_y) / surf_h;
                    let sy = ((src_src.loc.y + v * src_src.size.h).floor() as i32)
                        .clamp(0, src_data.height - 1);
                    let src_row_off = (src_data.offset as usize)
                        .saturating_add((sy as usize) * (src_data.stride as usize));
                    let dst_row_off = (dy as usize) * dst_stride;

                    for dx in min_dx..max_dx {
                        let lx = ((phys_x0 + dx as i32) as f64 + 0.5) / scale;
                        if lx < surf_x || lx >= surf_x + surf_w {
                            continue;
                        }
                        let u = (lx - surf_x) / surf_w;
                        let sx = ((src_src.loc.x + u * src_src.size.w).floor() as i32)
                            .clamp(0, src_data.width - 1);
                        let src_off = src_row_off + (sx as usize) * 4;
                        let dst_off = dst_row_off + (dx as usize) * 4;

                        // SAFETY: `required_end <= src_len` verified above, so `src_off..src_off+4`
                        // lies inside the mapped SHM pool for the duration of `with_buffer_contents`.
                        let (sb, sg, sr, sa) = unsafe {
                            let p = src_ptr.add(src_off);
                            (
                                *p,
                                *p.add(1),
                                *p.add(2),
                                if opaque_src { 255 } else { *p.add(3) },
                            )
                        };

                        if sa == 255 {
                            dst_pixels[dst_off] = sb;
                            dst_pixels[dst_off + 1] = sg;
                            dst_pixels[dst_off + 2] = sr;
                            dst_pixels[dst_off + 3] = 255;
                        } else if sa > 0 {
                            let inv = 255 - u16::from(sa);
                            let db = u16::from(dst_pixels[dst_off]);
                            let dg = u16::from(dst_pixels[dst_off + 1]);
                            let dr = u16::from(dst_pixels[dst_off + 2]);
                            let da = u16::from(dst_pixels[dst_off + 3]);

                            dst_pixels[dst_off] = sb.saturating_add(((db * inv + 127) / 255) as u8);
                            dst_pixels[dst_off + 1] =
                                sg.saturating_add(((dg * inv + 127) / 255) as u8);
                            dst_pixels[dst_off + 2] =
                                sr.saturating_add(((dr * inv + 127) / 255) as u8);
                            dst_pixels[dst_off + 3] = if opaque_dst {
                                255
                            } else {
                                sa.saturating_add(((da * inv + 127) / 255) as u8)
                            };
                        }
                    }
                }
            });
        },
        |_, _, _| true,
    );
}

fn write_bgra_pixels_to_shm(
    buffer: &WlBuffer,
    phys_w: u32,
    phys_h: u32,
    src_pixels: &[u8],
    flip_y: bool,
) -> bool {
    let row_bytes = (phys_w as usize) * 4;
    if phys_h == 0 || src_pixels.len() < row_bytes * (phys_h as usize) {
        return false;
    }

    with_buffer_contents_mut(buffer, |dst_ptr, dst_len, dst_data| {
        if dst_data.width != phys_w as i32
            || dst_data.height != phys_h as i32
            || dst_data.stride < row_bytes as i32
            || dst_data.offset < 0
        {
            return false;
        }
        let required_end = (dst_data.offset as usize)
            .saturating_add((phys_h as usize - 1) * (dst_data.stride as usize))
            .saturating_add(row_bytes);
        if required_end > dst_len {
            return false;
        }

        for row in 0..(phys_h as usize) {
            let src_row = if flip_y {
                (phys_h as usize) - 1 - row
            } else {
                row
            };
            let src_off = src_row * row_bytes;
            let dst_off = (dst_data.offset as usize) + row * (dst_data.stride as usize);
            // SAFETY: `required_end <= dst_len` verified above and `src_pixels` does not alias
            // the client's SHM pool.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    src_pixels.as_ptr().add(src_off),
                    dst_ptr.add(dst_off),
                    row_bytes,
                );
            }
        }
        true
    })
    .unwrap_or(false)
}

/// Fulfills queued `zwlr_screencopy_frame_v1` captures using CPU software compositing.
pub(crate) fn fulfill_pending_screencopies_software_impl(
    state: &mut TychoCompositorState,
    damaged: bool,
) {
    let ready = state.screencopy_state.take_ready(damaged);
    if ready.is_empty() {
        return;
    }

    let clear_bgra = if state.is_session_locked() {
        LOCK_BLACKOUT_BGRA
    } else {
        CLEAR_BGRA
    };
    let elapsed = state.start_time.elapsed();

    for capture in ready {
        let Some(target_output) = state
            .active_outputs()
            .into_iter()
            .find(|out| out.name() == capture.output_name)
        else {
            capture.frame.failed();
            continue;
        };
        let surfaces = collect_software_surfaces(state, &target_output);
        let scale = target_output.current_scale().fractional_scale();
        let out_origin = output_logical_origin(state, &target_output);

        match capture.target {
            CaptureTarget::Dmabuf { .. } => {
                capture.frame.failed();
            }
            CaptureTarget::Shm { buffer, format } => {
                let pixel_count = (capture.phys_w as usize) * (capture.phys_h as usize);
                let mut canvas_buf = vec![0u8; pixel_count * 4];
                for chunk in canvas_buf.as_chunks_mut::<4>().0 {
                    *chunk = clear_bgra;
                }

                let mut canvas = SoftwareCanvas {
                    pixels: &mut canvas_buf,
                    width: capture.phys_w,
                    height: capture.phys_h,
                    format,
                    physical_region: capture.physical_region,
                    scale,
                };
                for layer in &surfaces {
                    composite_surface_tree_software(&layer.surface, layer.location, &mut canvas);
                }
                if capture.overlay_cursor {
                    if let smithay::input::pointer::CursorImageStatus::Surface(cursor_surface) =
                        state.cursor_status()
                    {
                        let (px, py) = state.input_router.pointer_position();
                        let hotspot =
                            smithay::wayland::compositor::with_states(&cursor_surface, |states| {
                                states
                                    .data_map
                                    .get::<smithay::input::pointer::CursorImageSurfaceData>()
                                    .and_then(|data| data.lock().ok())
                                    .map(|attrs| attrs.hotspot)
                                    .unwrap_or_default()
                            });
                        let cursor_loc = Point::from((
                            (px - f64::from(out_origin.x) - f64::from(hotspot.x)).round() as i32,
                            (py - f64::from(out_origin.y) - f64::from(hotspot.y)).round() as i32,
                        ));
                        composite_surface_tree_software(&cursor_surface, cursor_loc, &mut canvas);
                    }
                }

                if write_bgra_pixels_to_shm(
                    &buffer,
                    capture.phys_w,
                    capture.phys_h,
                    &canvas_buf,
                    false,
                ) {
                    emit_frame_ready(
                        &capture.frame,
                        capture.phys_w,
                        capture.phys_h,
                        capture.wait_for_damage,
                        elapsed,
                    );
                } else {
                    capture.frame.failed();
                }
            }
        }
    }
}

/// Error returned by [`render_output_or_lock_glow`].
#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
pub type GlowRenderError = smithay::backend::renderer::damage::Error<
    <smithay::backend::renderer::glow::GlowRenderer as smithay::backend::renderer::RendererSuper>::Error,
>;

#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
mod cursor_elements {
    use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
    use smithay::backend::renderer::element::surface::WaylandSurfaceRenderElement;
    use smithay::backend::renderer::{ImportAll, ImportMem};

    smithay::backend::renderer::element::render_elements! {
        pub CursorRenderElement<R> where R: ImportAll + ImportMem;
        Surface = WaylandSurfaceRenderElement<R>,
        Memory = MemoryRenderBufferRenderElement<R>,
    }
}

#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
use cursor_elements::CursorRenderElement;

#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
fn build_cursor_elements_glow(
    state: &mut TychoCompositorState,
    output: &Output,
    out_origin: Point<i32, Logical>,
    renderer: &mut smithay::backend::renderer::glow::GlowRenderer,
) -> Vec<CursorRenderElement<smithay::backend::renderer::glow::GlowRenderer>> {
    use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
    use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
    use smithay::backend::renderer::element::Kind;
    use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
    use smithay::utils::Scale;
    use smithay::wayland::compositor::with_states;

    let cursor_status = state.refresh_cursor_status();
    let (px, py) = state.input_router.pointer_position();
    let local_px = px - f64::from(out_origin.x);
    let local_py = py - f64::from(out_origin.y);
    let scale = Scale::from(output.current_scale().fractional_scale());

    match cursor_status {
        CursorImageStatus::Hidden => Vec::new(),
        CursorImageStatus::Named(_) => {
            let phys_pos: Point<i32, Physical> =
                Point::<f64, Logical>::from((local_px, local_py)).to_physical_precise_round(scale);
            MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                phys_pos.to_f64(),
                &state.default_cursor_buffer,
                None,
                None,
                None,
                Kind::Cursor,
            )
            .map(|elem| vec![CursorRenderElement::Memory(elem)])
            .unwrap_or_default()
        }
        CursorImageStatus::Surface(cursor_surface) => {
            let hotspot = with_states(&cursor_surface, |states| {
                states
                    .data_map
                    .get::<CursorImageSurfaceData>()
                    .and_then(|data| data.lock().ok())
                    .map(|attrs| attrs.hotspot)
                    .unwrap_or_default()
            });
            let logical_origin = Point::<f64, Logical>::from((
                local_px - f64::from(hotspot.x),
                local_py - f64::from(hotspot.y),
            ));
            let phys_pos: Point<i32, Physical> = logical_origin.to_physical_precise_round(scale);
            render_elements_from_surface_tree(
                renderer,
                &cursor_surface,
                phys_pos,
                scale,
                1.0,
                Kind::Cursor,
            )
        }
    }
}

/// Renders either the named output's active `ext-session-lock-v1` [`LockSurface`]
/// over solid black (when the session is locked) or that output's desktop `Space` +
/// layer-shell scene (when unlocked) into `framebuffer` using [`GlowRenderer`].
#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
pub fn render_named_output_or_lock_glow(
    state: &mut TychoCompositorState,
    output_name: &str,
    renderer: &mut smithay::backend::renderer::glow::GlowRenderer,
    framebuffer: &mut <smithay::backend::renderer::glow::GlowRenderer as smithay::backend::renderer::RendererSuper>::Framebuffer<'_>,
    age: usize,
    damage_tracker_override: Option<&mut smithay::backend::renderer::damage::OutputDamageTracker>,
    draw_cursor: bool,
) -> Result<Option<Vec<Rectangle<i32, Physical>>>, GlowRenderError> {
    use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
    use smithay::backend::renderer::element::Kind;
    use smithay::backend::renderer::glow::GlowRenderer;
    use smithay::desktop::space::render_output;
    use smithay::utils::Scale;

    let target_output = state
        .active_outputs()
        .into_iter()
        .find(|out| out.name() == output_name)
        .unwrap_or_else(|| state.output.clone());
    let resolved_name = target_output.name();
    let out_origin = output_logical_origin(state, &target_output);

    if state.is_session_locked() {
        let mut elements: Vec<CursorRenderElement<GlowRenderer>> = if draw_cursor {
            build_cursor_elements_glow(state, &target_output, out_origin, renderer)
        } else {
            Vec::new()
        };
        if let Some(lock_surface) = state.lock_surface_for_output(&resolved_name) {
            let scale = Scale::from(target_output.current_scale().fractional_scale());
            let lock_elements: Vec<CursorRenderElement<GlowRenderer>> =
                render_elements_from_surface_tree(
                    renderer,
                    lock_surface.wl_surface(),
                    (0, 0),
                    scale,
                    1.0,
                    Kind::Unspecified,
                );
            elements.extend(lock_elements);
        }
        let (_, default_tracker) = state.space_and_damage_tracker_mut(&resolved_name);
        let damage_tracker = damage_tracker_override.unwrap_or(default_tracker);
        let res = damage_tracker.render_output(
            renderer,
            framebuffer,
            age,
            &elements,
            LOCK_BLACKOUT_COLOR_F32,
        )?;
        Ok(res.damage.cloned())
    } else {
        let cursor_elements: Vec<CursorRenderElement<GlowRenderer>> = if draw_cursor {
            build_cursor_elements_glow(state, &target_output, out_origin, renderer)
        } else {
            Vec::new()
        };
        let (space, default_tracker) = state.space_and_damage_tracker_mut(&resolved_name);
        let damage_tracker = damage_tracker_override.unwrap_or(default_tracker);
        // `smithay::desktop::space::render_output` (with `wayland_frontend`
        // enabled) already partitions and renders `layer_map_for_output(&target_output)`
        // (`Overlay`/`Top` in front of `Space`, `Bottom`/`Background` behind `Space`),
        // and composites `custom_elements` in front of all layers/space elements.
        let res = render_output::<GlowRenderer, CursorRenderElement<GlowRenderer>, _, _>(
            &target_output,
            renderer,
            framebuffer,
            1.0,
            age,
            [space],
            &cursor_elements,
            damage_tracker,
            CLEAR_COLOR_F32,
        )?;
        Ok(res.damage.cloned())
    }
}

/// Renders either the active `ext-session-lock-v1` [`LockSurface`] over solid black
/// (when the session is locked) or the full desktop `Space` + layer-shell scene
/// (when unlocked) into `framebuffer` using [`GlowRenderer`].
///
/// When `draw_cursor` is `true`, software pointer cursor elements (client surface
/// cursor or built-in default arrow fallback) are composited in front of the scene
/// and lock surface. When `damage_tracker_override` is `None`, renders against
/// `state.damage_tracker`.
#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
pub fn render_output_or_lock_glow(
    state: &mut TychoCompositorState,
    renderer: &mut smithay::backend::renderer::glow::GlowRenderer,
    framebuffer: &mut <smithay::backend::renderer::glow::GlowRenderer as smithay::backend::renderer::RendererSuper>::Framebuffer<'_>,
    age: usize,
    damage_tracker_override: Option<&mut smithay::backend::renderer::damage::OutputDamageTracker>,
    draw_cursor: bool,
) -> Result<Option<Vec<Rectangle<i32, Physical>>>, GlowRenderError> {
    let primary_name = state.output.name();
    render_named_output_or_lock_glow(
        state,
        &primary_name,
        renderer,
        framebuffer,
        age,
        damage_tracker_override,
        draw_cursor,
    )
}

/// Fulfills queued `zwlr_screencopy_frame_v1` captures using [`GlowRenderer`].
#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
pub(crate) fn fulfill_pending_screencopies_glow_impl(
    state: &mut TychoCompositorState,
    renderer: &mut smithay::backend::renderer::glow::GlowRenderer,
    damaged: bool,
) {
    use smithay::backend::renderer::damage::OutputDamageTracker;
    use smithay::backend::renderer::gles::GlesRenderbuffer;
    use smithay::backend::renderer::{
        Bind, Blit, ExportMem, Offscreen, TextureFilter, TextureMapping,
    };
    use smithay::utils::Buffer as BufferCoord;

    let ready = state.screencopy_state.take_ready(damaged);
    if ready.is_empty() {
        return;
    }

    let elapsed = state.start_time.elapsed();

    for capture in ready {
        let Some(target_output) = state
            .active_outputs()
            .into_iter()
            .find(|out| out.name() == capture.output_name)
        else {
            capture.frame.failed();
            continue;
        };
        let (out_phys_w, out_phys_h) = output_physical_dimensions_for(state, &target_output);
        let mut capture_tracker = OutputDamageTracker::new(
            (out_phys_w as i32, out_phys_h as i32),
            target_output.current_scale().fractional_scale(),
            Transform::Normal,
        );
        let is_full_output = capture.physical_region.loc.x == 0
            && capture.physical_region.loc.y == 0
            && capture.phys_w == out_phys_w
            && capture.phys_h == out_phys_h;

        let ok = match capture.target {
            CaptureTarget::Dmabuf { mut dmabuf, .. } => {
                if is_full_output {
                    Bind::<Dmabuf>::bind(renderer, &mut dmabuf)
                        .ok()
                        .and_then(|mut fb| {
                            render_named_output_or_lock_glow(
                                state,
                                &capture.output_name,
                                renderer,
                                &mut fb,
                                0,
                                Some(&mut capture_tracker),
                                capture.overlay_cursor,
                            )
                            .ok()
                        })
                        .is_some()
                } else {
                    let offscreen_size: Size<i32, BufferCoord> =
                        (out_phys_w as i32, out_phys_h as i32).into();
                    Offscreen::<GlesRenderbuffer>::create_buffer(
                        renderer,
                        Fourcc::Abgr8888,
                        offscreen_size,
                    )
                    .ok()
                    .and_then(|mut offscreen| {
                        let mut offscreen_fb = renderer.bind(&mut offscreen).ok()?;
                        render_named_output_or_lock_glow(
                            state,
                            &capture.output_name,
                            renderer,
                            &mut offscreen_fb,
                            0,
                            Some(&mut capture_tracker),
                            capture.overlay_cursor,
                        )
                        .ok()?;

                        let mut dmabuf_fb = Bind::<Dmabuf>::bind(renderer, &mut dmabuf).ok()?;
                        let dst_rect = Rectangle::new(
                            Point::from((0, 0)),
                            Size::from((capture.phys_w as i32, capture.phys_h as i32)),
                        );
                        renderer
                            .blit(
                                &offscreen_fb,
                                &mut dmabuf_fb,
                                capture.physical_region,
                                dst_rect,
                                TextureFilter::Nearest,
                            )
                            .ok()
                    })
                    .is_some()
                }
            }
            CaptureTarget::Shm { buffer, format } => {
                let offscreen_size: Size<i32, BufferCoord> =
                    (out_phys_w as i32, out_phys_h as i32).into();
                let copy_region: Rectangle<i32, BufferCoord> = Rectangle::new(
                    Point::from((capture.physical_region.loc.x, capture.physical_region.loc.y)),
                    Size::from((capture.phys_w as i32, capture.phys_h as i32)),
                );
                let target_fourcc = match format {
                    wl_shm::Format::Xrgb8888 => Fourcc::Xrgb8888,
                    _ => Fourcc::Argb8888,
                };

                Offscreen::<GlesRenderbuffer>::create_buffer(
                    renderer,
                    Fourcc::Abgr8888,
                    offscreen_size,
                )
                .ok()
                .and_then(|mut offscreen| {
                    let mut offscreen_fb = renderer.bind(&mut offscreen).ok()?;
                    render_named_output_or_lock_glow(
                        state,
                        &capture.output_name,
                        renderer,
                        &mut offscreen_fb,
                        0,
                        Some(&mut capture_tracker),
                        capture.overlay_cursor,
                    )
                    .ok()?;

                    if let Ok(mapping) = ExportMem::copy_framebuffer(
                        renderer,
                        &offscreen_fb,
                        copy_region,
                        target_fourcc,
                    ) {
                        let flip_y = mapping.flipped();
                        let pixels = ExportMem::map_texture(renderer, &mapping).ok()?;
                        return Some(write_bgra_pixels_to_shm(
                            &buffer,
                            capture.phys_w,
                            capture.phys_h,
                            pixels,
                            flip_y,
                        ));
                    }

                    // Fallback to universally supported RGBA8 (`Abgr8888`) and swizzle R/B -> BGRA.
                    let mapping = ExportMem::copy_framebuffer(
                        renderer,
                        &offscreen_fb,
                        copy_region,
                        Fourcc::Abgr8888,
                    )
                    .ok()?;
                    let flip_y = mapping.flipped();
                    let rgba_pixels = ExportMem::map_texture(renderer, &mapping).ok()?;
                    let mut bgra = Vec::with_capacity(rgba_pixels.len());
                    for px in rgba_pixels.as_chunks::<4>().0 {
                        let alpha = if format == wl_shm::Format::Xrgb8888 {
                            255
                        } else {
                            px[3]
                        };
                        bgra.extend_from_slice(&[px[2], px[1], px[0], alpha]);
                    }
                    Some(write_bgra_pixels_to_shm(
                        &buffer,
                        capture.phys_w,
                        capture.phys_h,
                        &bgra,
                        flip_y,
                    ))
                })
                .unwrap_or(false)
            }
        };

        if ok {
            emit_frame_ready(
                &capture.frame,
                capture.phys_w,
                capture.phys_h,
                capture.wait_for_damage,
                elapsed,
            );
        } else {
            capture.frame.failed();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use smithay::backend::allocator::{Format, Fourcc, Modifier};
    use smithay::backend::renderer::utils::RendererSurfaceStateUserData;
    use smithay::reexports::wayland_server::Display;
    use smithay::wayland::compositor::with_states;
    use wayland_client::protocol::{
        wl_buffer, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_subcompositor,
        wl_subsurface, wl_surface,
    };
    use wayland_client::{Connection, Dispatch, QueueHandle};
    use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1, ext_session_lock_surface_v1, ext_session_lock_v1,
    };
    use wayland_protocols::wp::fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
    };
    use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1;
    use wayland_protocols::wp::viewporter::client::wp_viewporter;
    use wayland_protocols::xdg::shell::client::{
        xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
    };
    use wayland_protocols_wlr::layer_shell::v1::client::{
        zwlr_layer_shell_v1, zwlr_layer_surface_v1,
    };
    use wayland_protocols_wlr::screencopy::v1::client::{
        zwlr_screencopy_frame_v1 as client_frame, zwlr_screencopy_manager_v1 as client_manager,
    };

    use crate::state::{ClientState, TychoCompositorState};

    #[derive(Default)]
    struct FrameRecord {
        buffers: Vec<(wl_shm::Format, u32, u32, u32)>,
        linux_dmabufs: Vec<(u32, u32, u32)>,
        buffer_done: bool,
        flags: Option<u32>,
        damages: Vec<(u32, u32, u32, u32)>,
        ready: bool,
        failed: bool,
    }

    #[derive(Default)]
    struct CaptureClientState {
        compositor: Option<wl_compositor::WlCompositor>,
        subcompositor: Option<wl_subcompositor::WlSubcompositor>,
        shm: Option<wl_shm::WlShm>,
        output: Option<wl_output::WlOutput>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
        lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
        viewporter: Option<wp_viewporter::WpViewporter>,
        fractional_scale_manager:
            Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
        screencopy_manager: Option<client_manager::ZwlrScreencopyManagerV1>,
        screencopy_version: u32,
        dmabuf: Option<zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1>,
        preferred_scales: Vec<u32>,
        configured_serial: Option<u32>,
        configured_size: Option<(i32, i32)>,
        layer_configured_serial: Option<u32>,
        lock_locked: bool,
        lock_surface_configured: Option<(u32, u32, u32)>,
        frames: Vec<FrameRecord>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for CaptureClientState {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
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
                        state.compositor = Some(registry.bind(name, version.min(5), qh, ()));
                    }
                    "wl_subcompositor" => {
                        state.subcompositor = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "wl_shm" => {
                        state.shm = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "wl_output" => {
                        state.output = Some(registry.bind(name, version.min(4), qh, ()));
                    }
                    "xdg_wm_base" => {
                        state.wm_base = Some(registry.bind(name, version.min(5), qh, ()));
                    }
                    "zwlr_layer_shell_v1" => {
                        state.layer_shell = Some(registry.bind(name, version.min(4), qh, ()));
                    }
                    "ext_session_lock_manager_v1" => {
                        state.lock_manager = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "wp_viewporter" => {
                        state.viewporter = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "wp_fractional_scale_manager_v1" => {
                        state.fractional_scale_manager =
                            Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "zwlr_screencopy_manager_v1" => {
                        state.screencopy_version = version;
                        state.screencopy_manager =
                            Some(registry.bind(name, version.min(3), qh, ()));
                    }
                    "zwp_linux_dmabuf_v1" => {
                        state.dmabuf = Some(registry.bind(name, version.min(3), qh, ()));
                    }
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
            _: zwlr_layer_shell_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for CaptureClientState {
        fn event(
            state: &mut Self,
            layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
            event: zwlr_layer_surface_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
                state.layer_configured_serial = Some(serial);
                layer_surface.ack_configure(serial);
            }
        }
    }

    impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &ext_session_lock_manager_v1::ExtSessionLockManagerV1,
            _: ext_session_lock_manager_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for CaptureClientState {
        fn event(
            state: &mut Self,
            _: &ext_session_lock_v1::ExtSessionLockV1,
            event: ext_session_lock_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if matches!(event, ext_session_lock_v1::Event::Locked) {
                state.lock_locked = true;
            }
        }
    }

    impl Dispatch<ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ()> for CaptureClientState {
        fn event(
            state: &mut Self,
            lock_surface: &ext_session_lock_surface_v1::ExtSessionLockSurfaceV1,
            event: ext_session_lock_surface_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let ext_session_lock_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } = event
            {
                state.lock_surface_configured = Some((serial, width, height));
                lock_surface.ack_configure(serial);
            }
        }
    }

    impl Dispatch<wl_compositor::WlCompositor, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wl_compositor::WlCompositor,
            _: wl_compositor::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_subcompositor::WlSubcompositor, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wl_subcompositor::WlSubcompositor,
            _: wl_subcompositor::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_subsurface::WlSubsurface, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wl_subsurface::WlSubsurface,
            _: wl_subsurface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_surface::WlSurface, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wl_surface::WlSurface,
            _: wl_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_shm::WlShm, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wl_shm::WlShm,
            _: wl_shm::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_shm_pool::WlShmPool, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wl_shm_pool::WlShmPool,
            _: wl_shm_pool::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_buffer::WlBuffer, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wl_buffer::WlBuffer,
            _: wl_buffer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_output::WlOutput, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wl_output::WlOutput,
            _: wl_output::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            wm_base: &xdg_wm_base::XdgWmBase,
            event: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = event {
                wm_base.pong(serial);
            }
        }
    }

    impl Dispatch<xdg_surface::XdgSurface, ()> for CaptureClientState {
        fn event(
            state: &mut Self,
            xdg_surface: &xdg_surface::XdgSurface,
            event: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = event {
                xdg_surface.ack_configure(serial);
                state.configured_serial = Some(serial);
            }
        }
    }

    impl Dispatch<xdg_toplevel::XdgToplevel, ()> for CaptureClientState {
        fn event(
            state: &mut Self,
            _: &xdg_toplevel::XdgToplevel,
            event: xdg_toplevel::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_toplevel::Event::Configure { width, height, .. } = event {
                if width > 0 && height > 0 {
                    state.configured_size = Some((width, height));
                }
            }
        }
    }

    impl Dispatch<xdg_positioner::XdgPositioner, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &xdg_positioner::XdgPositioner,
            _: xdg_positioner::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<xdg_popup::XdgPopup, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &xdg_popup::XdgPopup,
            _: xdg_popup::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wp_viewporter::WpViewporter, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &wp_viewporter::WpViewporter,
            _: wp_viewporter::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, ()>
        for CaptureClientState
    {
        fn event(
            _: &mut Self,
            _: &wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
            _: wp_fractional_scale_manager_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for CaptureClientState {
        fn event(
            state: &mut Self,
            _: &wp_fractional_scale_v1::WpFractionalScaleV1,
            event: wp_fractional_scale_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
                state.preferred_scales.push(scale);
            }
        }
    }

    impl Dispatch<zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
            _: zwp_linux_dmabuf_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<client_manager::ZwlrScreencopyManagerV1, ()> for CaptureClientState {
        fn event(
            _: &mut Self,
            _: &client_manager::ZwlrScreencopyManagerV1,
            _: client_manager::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<client_frame::ZwlrScreencopyFrameV1, usize> for CaptureClientState {
        fn event(
            state: &mut Self,
            _: &client_frame::ZwlrScreencopyFrameV1,
            event: client_frame::Event,
            idx: &usize,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            let Some(rec) = state.frames.get_mut(*idx) else {
                return;
            };
            match event {
                client_frame::Event::Buffer {
                    format: wayland_client::WEnum::Value(fmt),
                    width,
                    height,
                    stride,
                } => {
                    rec.buffers.push((fmt, width, height, stride));
                }
                client_frame::Event::LinuxDmabuf {
                    format,
                    width,
                    height,
                } => {
                    rec.linux_dmabufs.push((format, width, height));
                }
                client_frame::Event::BufferDone => {
                    rec.buffer_done = true;
                }
                client_frame::Event::Flags {
                    flags: wayland_client::WEnum::Value(f),
                } => {
                    rec.flags = Some(f.bits());
                }
                client_frame::Event::Damage {
                    x,
                    y,
                    width,
                    height,
                } => {
                    rec.damages.push((x, y, width, height));
                }
                client_frame::Event::Ready { .. } => {
                    rec.ready = true;
                }
                client_frame::Event::Failed => {
                    rec.failed = true;
                }
                _ => {}
            }
        }
    }

    fn pump_wayland(
        display: &mut Display<TychoCompositorState>,
        state: &mut TychoCompositorState,
        conn: &Connection,
        queue: &mut wayland_client::EventQueue<CaptureClientState>,
        client_state: &mut CaptureClientState,
    ) {
        for _ in 0..8 {
            let _ = conn.flush();
            let _ = display.dispatch_clients(state);
            let _ = display.flush_clients();
            if let Some(guard) = queue.prepare_read() {
                let _ = guard.read();
            }
            let _ = queue.dispatch_pending(client_state);
        }
    }

    fn create_shm_file(label: &str, bytes: &[u8]) -> (std::path::PathBuf, std::fs::File) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "tycho-capture-{label}-{}-{nanos}.shm",
            std::process::id()
        ));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .expect("failed to create temp shm file");
        file.write_all(bytes).expect("failed to write shm bytes");
        file.flush().expect("failed to flush shm file");
        (path, file)
    }

    fn pixel_at(buf: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let off = (y * width + x) * 4;
        [buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]
    }

    fn connect_test_client(
        display: &mut Display<TychoCompositorState>,
        state: &mut TychoCompositorState,
    ) -> (
        Connection,
        wayland_client::EventQueue<CaptureClientState>,
        CaptureClientState,
    ) {
        let (server_sock, client_sock) = UnixStream::pair().expect("socketpair failed");
        display
            .handle()
            .insert_client(server_sock, Arc::new(ClientState::default()))
            .expect("insert_client failed");

        let conn = Connection::from_socket(client_sock).expect("client connection failed");
        let mut queue = conn.new_event_queue::<CaptureClientState>();
        let qh = queue.handle();
        let mut client_state = CaptureClientState::default();

        let _registry = conn.display().get_registry(&qh, ());
        pump_wayland(display, state, &conn, &mut queue, &mut client_state);
        (conn, queue, client_state)
    }

    #[test]
    fn screencopy_viewporter_fractional_scale_and_dmabuf_roundtrip() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);

        let (conn, mut queue, mut client_state) = connect_test_client(&mut display, &mut state);
        let qh = queue.handle();

        // 1. Verify core globals advertised before dmabuf global is initialized.
        assert!(
            client_state.viewporter.is_some(),
            "wp_viewporter must be advertised"
        );
        assert!(
            client_state.fractional_scale_manager.is_some(),
            "wp_fractional_scale_manager_v1 must be advertised"
        );
        assert!(
            client_state.screencopy_manager.is_some(),
            "zwlr_screencopy_manager_v1 must be advertised"
        );
        assert_eq!(
            client_state.screencopy_version, 3,
            "zwlr_screencopy_manager_v1 must advertise version 3"
        );
        assert!(
            client_state.dmabuf.is_none(),
            "zwp_linux_dmabuf_v1 should not be advertised before init_dmabuf_global"
        );
        assert!(!state.supports_dmabuf_fourcc(Fourcc::Argb8888));

        let output = client_state.output.clone().expect("wl_output missing");
        let screencopy_mgr = client_state
            .screencopy_manager
            .clone()
            .expect("zwlr_screencopy_manager_v1 missing");

        // Issue a v3 capture_output BEFORE init_dmabuf_global: must omit linux_dmabuf.
        client_state.frames.push(FrameRecord::default());
        let pre_dmabuf_frame = screencopy_mgr.capture_output(0, &output, &qh, 0);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(
            !client_state.frames[0].buffers.is_empty(),
            "pre-dmabuf capture must still advertise SHM buffers"
        );
        assert!(
            client_state.frames[0].linux_dmabufs.is_empty(),
            "pre-dmabuf v3 capture must NOT advertise linux_dmabuf"
        );
        assert!(
            client_state.frames[0].buffer_done,
            "pre-dmabuf v3 capture must emit buffer_done"
        );
        pre_dmabuf_frame.destroy();

        let _dmabuf_global = state.init_dmabuf_global(vec![Format {
            code: Fourcc::Argb8888,
            modifier: Modifier::Linear,
        }]);
        assert!(state.supports_dmabuf_format(Format {
            code: Fourcc::Argb8888,
            modifier: Modifier::Linear,
        }));
        assert!(state.supports_dmabuf_fourcc(Fourcc::Argb8888));
        assert!(!state.supports_dmabuf_fourcc(Fourcc::Xrgb8888));

        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(
            client_state.dmabuf.is_some(),
            "zwp_linux_dmabuf_v1 must be advertised after init_dmabuf_global"
        );

        // 2. Attach wp_fractional_scale_v1 to a client surface, resize_output to 1.5x,
        //    and verify preferred_scale(180) arrives.
        let compositor = client_state
            .compositor
            .clone()
            .expect("wl_compositor missing");
        let fs_mgr = client_state
            .fractional_scale_manager
            .clone()
            .expect("wp_fractional_scale_manager_v1 missing");
        let scale_surface = compositor.create_surface(&qh, ());
        let _frac_scale = fs_mgr.get_fractional_scale(&scale_surface, &qh, ());
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        state.resize_output(3840, 2160, 1.5);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(
            client_state.preferred_scales.contains(&180),
            "expected preferred_scale(180) for 1.5x scale, got {:?}",
            client_state.preferred_scales
        );

        // Reset to a compact 1x output for fast deterministic SHM pixel verification.
        state.resize_output(320, 200, 1.0);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        // 3. Map a 4-quadrant non-uniform wl_shm xdg_toplevel window.
        let wm_base = client_state.wm_base.clone().expect("xdg_wm_base missing");
        let shm = client_state.shm.clone().expect("wl_shm missing");

        let win_surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&win_surface, &qh, ());
        let _toplevel = xdg_surface.get_toplevel(&qh, ());
        win_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let (win_w, win_h) = client_state.configured_size.unwrap_or((320, 200));
        let q_tl: [u8; 4] = [0x11, 0x22, 0xCC, 0xFF];
        let q_tr: [u8; 4] = [0x22, 0xCC, 0x33, 0xFF];
        let q_bl: [u8; 4] = [0xCC, 0x44, 0x22, 0xFF];
        let q_br: [u8; 4] = [0x44, 0x88, 0xEE, 0xFF];
        let mid_x = win_w / 2;
        let mid_y = win_h / 2;

        let mut win_bytes = Vec::with_capacity((win_w as usize) * (win_h as usize) * 4);
        for y in 0..win_h {
            for x in 0..win_w {
                let color = match (x < mid_x, y < mid_y) {
                    (true, true) => q_tl,
                    (false, true) => q_tr,
                    (true, false) => q_bl,
                    (false, false) => q_br,
                };
                win_bytes.extend_from_slice(&color);
            }
        }
        let (win_shm_path, win_shm_file) = create_shm_file("win", &win_bytes);
        let win_pool = shm.create_pool(win_shm_file.as_fd(), win_bytes.len() as i32, &qh, ());
        let win_buf = win_pool.create_buffer(
            0,
            win_w,
            win_h,
            win_w * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        win_surface.attach(Some(&win_buf), 0, 0);
        win_surface.damage(0, 0, win_w, win_h);
        win_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let win_loc = state
            .space
            .elements()
            .next()
            .and_then(|w| state.space.element_location(w))
            .expect("mapped window location missing");
        let reg_x = win_loc.x + mid_x + 4;
        let reg_y = win_loc.y + mid_y + 4;
        let reg_w = (win_w - mid_x - 8).max(1);
        let reg_h = (win_h - mid_y - 8).max(1);

        // Request full-output capture_output (frame 1).
        let full_idx = client_state.frames.len();
        client_state.frames.push(FrameRecord::default());
        let full_frame = screencopy_mgr.capture_output(0, &output, &qh, full_idx);

        // Request sub-region capture_output_region strictly inside bottom-right quadrant (frame 2).
        let reg_idx = client_state.frames.len();
        client_state.frames.push(FrameRecord::default());
        let region_frame = screencopy_mgr
            .capture_output_region(0, &output, reg_x, reg_y, reg_w, reg_h, &qh, reg_idx);

        // Request out-of-bounds capture_output_region (frame 3) -> must immediately fail.
        let oob_idx = client_state.frames.len();
        client_state.frames.push(FrameRecord::default());
        let _oob_frame =
            screencopy_mgr.capture_output_region(0, &output, 500, 500, 64, 48, &qh, oob_idx);

        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        assert!(
            client_state.frames[full_idx]
                .buffers
                .iter()
                .any(|&(fmt, w, h, s)| fmt == wl_shm::Format::Argb8888
                    && w == 320
                    && h == 200
                    && s == 320 * 4),
            "full capture must advertise Argb8888 SHM buffer"
        );
        assert!(
            !client_state.frames[full_idx].linux_dmabufs.is_empty(),
            "full capture v3 must advertise linux_dmabuf after init_dmabuf_global"
        );
        assert!(
            client_state.frames[full_idx].buffer_done,
            "full capture v3 must emit buffer_done"
        );

        let reg_w_u32 = reg_w as u32;
        let reg_h_u32 = reg_h as u32;
        assert!(
            client_state.frames[reg_idx]
                .buffers
                .iter()
                .any(|&(fmt, w, h, s)| fmt == wl_shm::Format::Argb8888
                    && w == reg_w_u32
                    && h == reg_h_u32
                    && s == reg_w_u32 * 4),
            "region capture must advertise clipped {reg_w_u32}x{reg_h_u32} SHM buffer"
        );
        assert!(
            !client_state.frames[reg_idx].linux_dmabufs.is_empty(),
            "region capture v3 must advertise linux_dmabuf after init_dmabuf_global"
        );
        assert!(
            client_state.frames[reg_idx].buffer_done,
            "region capture v3 must emit buffer_done"
        );

        assert!(
            client_state.frames[oob_idx].failed,
            "out-of-bounds capture_output_region must immediately emit failed"
        );

        // Submit wl_shm copy for both full and region frames.
        let full_cap_bytes = vec![0u8; 320 * 200 * 4];
        let (full_cap_path, full_cap_file) = create_shm_file("cap-full", &full_cap_bytes);
        let full_pool =
            shm.create_pool(full_cap_file.as_fd(), full_cap_bytes.len() as i32, &qh, ());
        let full_buf =
            full_pool.create_buffer(0, 320, 200, 320 * 4, wl_shm::Format::Argb8888, &qh, ());
        full_frame.copy(&full_buf);

        let reg_cap_bytes = vec![0u8; (reg_w as usize) * (reg_h as usize) * 4];
        let (reg_cap_path, reg_cap_file) = create_shm_file("cap-reg", &reg_cap_bytes);
        let reg_pool = shm.create_pool(reg_cap_file.as_fd(), reg_cap_bytes.len() as i32, &qh, ());
        let reg_buf = reg_pool.create_buffer(
            0,
            reg_w,
            reg_h,
            reg_w * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        region_frame.copy(&reg_buf);

        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(
            state.has_immediate_screencopy(),
            "state should report pending immediate screencopy"
        );

        state.fulfill_pending_screencopies_software(true);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        assert!(
            client_state.frames[full_idx].ready,
            "full capture must emit ready after software fulfillment"
        );
        assert_eq!(client_state.frames[full_idx].flags, Some(0));
        assert!(
            client_state.frames[reg_idx].ready,
            "region capture must emit ready after software fulfillment"
        );
        assert_eq!(client_state.frames[reg_idx].flags, Some(0));
        assert!(
            !state.has_immediate_screencopy(),
            "no immediate screencopies should remain after fulfillment"
        );

        let full_readback = std::fs::read(&full_cap_path).expect("failed to read full capture shm");
        let wx = win_loc.x as usize;
        let wy = win_loc.y as usize;
        let qw = (win_w as usize) / 4;
        let qh_px = (win_h as usize) / 4;
        assert_eq!(
            pixel_at(&full_readback, 320, wx + qw, wy + qh_px),
            q_tl,
            "top-left quadrant mismatch"
        );
        assert_eq!(
            pixel_at(&full_readback, 320, wx + qw * 3, wy + qh_px),
            q_tr,
            "top-right quadrant mismatch"
        );
        assert_eq!(
            pixel_at(&full_readback, 320, wx + qw, wy + qh_px * 3),
            q_bl,
            "bottom-left quadrant mismatch"
        );
        assert_eq!(
            pixel_at(&full_readback, 320, wx + qw * 3, wy + qh_px * 3),
            q_br,
            "bottom-right quadrant mismatch"
        );

        let reg_readback = std::fs::read(&reg_cap_path).expect("failed to read region capture shm");
        assert_eq!(
            pixel_at(&reg_readback, reg_w as usize, 0, 0),
            q_br,
            "region capture pixel (0,0) must match bottom-right quadrant color"
        );
        assert_eq!(
            pixel_at(
                &reg_readback,
                reg_w as usize,
                (reg_w as usize) - 1,
                (reg_h as usize) - 1
            ),
            q_br,
            "region capture bottom-right pixel must match bottom-right quadrant color"
        );

        // 4. Verify write_bgra_pixels_to_shm flips rows when flip_y == true.
        let flip_bytes = vec![0u8; 2 * 2 * 4];
        let (flip_path, flip_file) = create_shm_file("flip-y", &flip_bytes);
        let flip_pool = shm.create_pool(flip_file.as_fd(), flip_bytes.len() as i32, &qh, ());
        let flip_buf = flip_pool.create_buffer(0, 2, 2, 8, wl_shm::Format::Argb8888, &qh, ());
        win_surface.attach(Some(&flip_buf), 0, 0);
        win_surface.damage(0, 0, 2, 2);
        win_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let server_surface = state
            .space
            .elements()
            .next()
            .and_then(|w| w.toplevel())
            .map(|t| t.wl_surface().clone())
            .expect("mapped toplevel surface missing");
        let server_buf = with_states(&server_surface, |states| {
            states
                .data_map
                .get::<RendererSurfaceStateUserData>()
                .and_then(|data| data.lock().ok())
                .and_then(|guard| guard.buffer().cloned())
        })
        .expect("committed wl_buffer missing");

        let row0: [u8; 8] = [1, 2, 3, 255, 4, 5, 6, 255];
        let row1: [u8; 8] = [10, 20, 30, 255, 40, 50, 60, 255];
        let mut flip_src = Vec::with_capacity(16);
        flip_src.extend_from_slice(&row0);
        flip_src.extend_from_slice(&row1);
        assert!(
            super::write_bgra_pixels_to_shm(&server_buf, 2, 2, &flip_src, true),
            "write_bgra_pixels_to_shm with flip_y=true must succeed"
        );
        let flipped_readback = std::fs::read(&flip_path).expect("failed to read flipped shm");
        assert_eq!(
            &flipped_readback[0..8],
            &row1,
            "row 0 must contain source row 1 when flip_y=true"
        );
        assert_eq!(
            &flipped_readback[8..16],
            &row0,
            "row 1 must contain source row 0 when flip_y=true"
        );

        // 5. Verify AlreadyUsed protocol error on a second copy against an already-used frame.
        {
            let (err_conn, mut err_queue, mut err_client) =
                connect_test_client(&mut display, &mut state);
            let err_qh = err_queue.handle();
            let err_output = err_client.output.clone().expect("wl_output missing");
            let err_mgr = err_client
                .screencopy_manager
                .clone()
                .expect("screencopy_manager missing");
            let err_shm = err_client.shm.clone().expect("wl_shm missing");

            err_client.frames.push(FrameRecord::default());
            let dup_frame = err_mgr.capture_output(0, &err_output, &err_qh, 0);
            pump_wayland(
                &mut display,
                &mut state,
                &err_conn,
                &mut err_queue,
                &mut err_client,
            );

            let dup_bytes = vec![0u8; 320 * 200 * 4];
            let (dup_path, dup_file) = create_shm_file("dup-copy", &dup_bytes);
            let dup_pool =
                err_shm.create_pool(dup_file.as_fd(), dup_bytes.len() as i32, &err_qh, ());
            let dup_buf =
                dup_pool.create_buffer(0, 320, 200, 320 * 4, wl_shm::Format::Argb8888, &err_qh, ());
            dup_frame.copy(&dup_buf);
            dup_frame.copy(&dup_buf);
            pump_wayland(
                &mut display,
                &mut state,
                &err_conn,
                &mut err_queue,
                &mut err_client,
            );

            let proto_err = err_conn
                .protocol_error()
                .expect("second copy on used frame must emit protocol error");
            assert_eq!(
                proto_err.code,
                client_frame::Error::AlreadyUsed as u32,
                "expected AlreadyUsed protocol error, got {proto_err:?}"
            );
            let _ = std::fs::remove_file(dup_path);
        }

        // 6. Verify InvalidBuffer protocol error on mismatched buffer dimensions.
        {
            let (err_conn, mut err_queue, mut err_client) =
                connect_test_client(&mut display, &mut state);
            let err_qh = err_queue.handle();
            let err_output = err_client.output.clone().expect("wl_output missing");
            let err_mgr = err_client
                .screencopy_manager
                .clone()
                .expect("screencopy_manager missing");
            let err_shm = err_client.shm.clone().expect("wl_shm missing");

            err_client.frames.push(FrameRecord::default());
            let bad_frame = err_mgr.capture_output(0, &err_output, &err_qh, 0);
            pump_wayland(
                &mut display,
                &mut state,
                &err_conn,
                &mut err_queue,
                &mut err_client,
            );

            let bad_bytes = vec![0u8; 16 * 16 * 4];
            let (bad_path, bad_file) = create_shm_file("bad-buf", &bad_bytes);
            let bad_pool =
                err_shm.create_pool(bad_file.as_fd(), bad_bytes.len() as i32, &err_qh, ());
            let bad_buf =
                bad_pool.create_buffer(0, 16, 16, 16 * 4, wl_shm::Format::Argb8888, &err_qh, ());
            bad_frame.copy(&bad_buf);
            pump_wayland(
                &mut display,
                &mut state,
                &err_conn,
                &mut err_queue,
                &mut err_client,
            );

            let proto_err = err_conn
                .protocol_error()
                .expect("mismatched buffer dimensions must emit protocol error");
            assert_eq!(
                proto_err.code,
                client_frame::Error::InvalidBuffer as u32,
                "expected InvalidBuffer protocol error, got {proto_err:?}"
            );
            let _ = std::fs::remove_file(bad_path);
        }

        let _ = std::fs::remove_file(win_shm_path);
        let _ = std::fs::remove_file(full_cap_path);
        let _ = std::fs::remove_file(reg_cap_path);
        let _ = std::fs::remove_file(flip_path);
    }

    #[test]
    fn software_screencopy_composites_positioned_subsurfaces_and_popups_back_to_front() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 320, 200, None);

        let (conn, mut queue, mut client_state) = connect_test_client(&mut display, &mut state);
        let qh = queue.handle();

        let compositor = client_state
            .compositor
            .clone()
            .expect("wl_compositor missing");
        let subcompositor = client_state
            .subcompositor
            .clone()
            .expect("wl_subcompositor missing");
        let wm_base = client_state.wm_base.clone().expect("xdg_wm_base missing");
        let shm = client_state.shm.clone().expect("wl_shm missing");
        let output = client_state.output.clone().expect("wl_output missing");
        let screencopy_mgr = client_state
            .screencopy_manager
            .clone()
            .expect("zwlr_screencopy_manager_v1 missing");

        // 1. Map parent xdg_toplevel filled with parent_bgra.
        let parent_surface = compositor.create_surface(&qh, ());
        let parent_xdg = wm_base.get_xdg_surface(&parent_surface, &qh, ());
        let _parent_toplevel = parent_xdg.get_toplevel(&qh, ());
        parent_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let (win_w, win_h) = client_state.configured_size.unwrap_or((320, 200));
        let parent_bgra: [u8; 4] = [0x30, 0x40, 0x50, 0xFF];
        let parent_bytes: Vec<u8> = parent_bgra
            .iter()
            .copied()
            .cycle()
            .take((win_w as usize) * (win_h as usize) * 4)
            .collect();
        let (parent_path, parent_file) = create_shm_file("sub-parent", &parent_bytes);
        let parent_pool = shm.create_pool(parent_file.as_fd(), parent_bytes.len() as i32, &qh, ());
        let parent_buf = parent_pool.create_buffer(
            0,
            win_w,
            win_h,
            win_w * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        parent_surface.attach(Some(&parent_buf), 0, 0);
        parent_surface.damage(0, 0, win_w, win_h);
        parent_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        // 2. Attach a positioned child wl_subsurface above parent at (20, 15).
        let sub_w = 30;
        let sub_h = 25;
        let sub_bgra: [u8; 4] = [0x10, 0xE0, 0x20, 0xFF];
        let sub_bytes: Vec<u8> = sub_bgra
            .iter()
            .copied()
            .cycle()
            .take((sub_w as usize) * (sub_h as usize) * 4)
            .collect();
        let (sub_path, sub_file) = create_shm_file("sub-child", &sub_bytes);
        let sub_pool = shm.create_pool(sub_file.as_fd(), sub_bytes.len() as i32, &qh, ());
        let sub_buf = sub_pool.create_buffer(
            0,
            sub_w,
            sub_h,
            sub_w * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        let sub_surface = compositor.create_surface(&qh, ());
        let subsurface = subcompositor.get_subsurface(&sub_surface, &parent_surface, &qh, ());
        subsurface.place_above(&parent_surface);
        subsurface.set_position(20, 15);
        sub_surface.attach(Some(&sub_buf), 0, 0);
        sub_surface.damage(0, 0, sub_w, sub_h);
        sub_surface.commit();
        parent_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        // 3. Attach a mapped xdg_popup positioned at (100, 50) with size 40x30.
        let popup_w = 40;
        let popup_h = 30;
        let popup_bgra: [u8; 4] = [0xF0, 0x20, 0xA0, 0xFF];
        let popup_bytes: Vec<u8> = popup_bgra
            .iter()
            .copied()
            .cycle()
            .take((popup_w as usize) * (popup_h as usize) * 4)
            .collect();
        let (popup_path, popup_file) = create_shm_file("sub-popup", &popup_bytes);
        let popup_pool = shm.create_pool(popup_file.as_fd(), popup_bytes.len() as i32, &qh, ());
        let popup_buf = popup_pool.create_buffer(
            0,
            popup_w,
            popup_h,
            popup_w * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );

        let positioner = wm_base.create_positioner(&qh, ());
        positioner.set_size(popup_w, popup_h);
        positioner.set_anchor_rect(100, 50, 1, 1);
        positioner.set_anchor(xdg_positioner::Anchor::TopLeft);
        positioner.set_gravity(xdg_positioner::Gravity::BottomRight);

        let popup_surface = compositor.create_surface(&qh, ());
        let popup_xdg = wm_base.get_xdg_surface(&popup_surface, &qh, ());
        let _popup = popup_xdg.get_popup(Some(&parent_xdg), &positioner, &qh, ());
        popup_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        popup_surface.attach(Some(&popup_buf), 0, 0);
        popup_surface.damage(0, 0, popup_w, popup_h);
        popup_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        // 4. Capture full output via software screencopy and verify pixel stacking/positions.
        client_state.frames.push(FrameRecord::default());
        let frame = screencopy_mgr.capture_output(0, &output, &qh, 0);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let cap_bytes = vec![0u8; 320 * 200 * 4];
        let (cap_path, cap_file) = create_shm_file("sub-cap", &cap_bytes);
        let cap_pool = shm.create_pool(cap_file.as_fd(), cap_bytes.len() as i32, &qh, ());
        let cap_buf =
            cap_pool.create_buffer(0, 320, 200, 320 * 4, wl_shm::Format::Argb8888, &qh, ());
        frame.copy(&cap_buf);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        state.fulfill_pending_screencopies_software(true);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        assert!(
            client_state.frames[0].ready,
            "software screencopy must emit ready"
        );

        let readback = std::fs::read(&cap_path).expect("failed to read capture shm");
        assert_eq!(
            pixel_at(&readback, 320, 0, 0),
            parent_bgra,
            "pixel (0,0) outside overlays must show parent color, not subsurface"
        );
        assert_eq!(
            pixel_at(&readback, 320, 20, 15),
            sub_bgra,
            "pixel (20,15) must show above-parent subsurface color"
        );
        assert_eq!(
            pixel_at(&readback, 320, 49, 39),
            sub_bgra,
            "bottom-right corner of subsurface rect must show subsurface color"
        );
        assert_eq!(
            pixel_at(&readback, 320, 100, 50),
            popup_bgra,
            "pixel (100,50) must show mapped xdg_popup color"
        );
        assert_eq!(
            pixel_at(&readback, 320, 139, 79),
            popup_bgra,
            "bottom-right corner of popup rect must show popup color"
        );

        let _ = std::fs::remove_file(parent_path);
        let _ = std::fs::remove_file(sub_path);
        let _ = std::fs::remove_file(popup_path);
        let _ = std::fs::remove_file(cap_path);
    }

    #[test]
    fn screencopy_copy_with_damage_waits_for_scene_damage_and_ignores_immediate_copy() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 320, 200, None);

        let (conn, mut queue, mut client_state) = connect_test_client(&mut display, &mut state);
        let qh = queue.handle();

        let compositor = client_state
            .compositor
            .clone()
            .expect("wl_compositor missing");
        let wm_base = client_state.wm_base.clone().expect("xdg_wm_base missing");
        let shm = client_state.shm.clone().expect("wl_shm missing");
        let output = client_state.output.clone().expect("wl_output missing");
        let screencopy_mgr = client_state
            .screencopy_manager
            .clone()
            .expect("zwlr_screencopy_manager_v1 missing");

        // 1. Map an SHM xdg_toplevel.
        let win_surface = compositor.create_surface(&qh, ());
        let win_xdg = wm_base.get_xdg_surface(&win_surface, &qh, ());
        let _win_toplevel = win_xdg.get_toplevel(&qh, ());
        win_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let (win_w, win_h) = client_state.configured_size.unwrap_or((320, 200));
        let win_bytes = vec![0x44u8; (win_w as usize) * (win_h as usize) * 4];
        let (win_path, win_file) = create_shm_file("cwd-win", &win_bytes);
        let win_pool = shm.create_pool(win_file.as_fd(), win_bytes.len() as i32, &qh, ());
        let win_buf = win_pool.create_buffer(
            0,
            win_w,
            win_h,
            win_w * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        win_surface.attach(Some(&win_buf), 0, 0);
        win_surface.damage(0, 0, win_w, win_h);
        win_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        // 2. Clear scene damage, then submit both copy_with_damage (frame A, idx 0) and immediate copy (frame B, idx 1).
        let _ = state.take_needs_redraw();
        assert!(!state.needs_redraw());

        client_state.frames.push(FrameRecord::default());
        let frame_a = screencopy_mgr.capture_output(0, &output, &qh, 0);
        client_state.frames.push(FrameRecord::default());
        let frame_b = screencopy_mgr.capture_output(0, &output, &qh, 1);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let cap_bytes = vec![0u8; 320 * 200 * 4];
        let (cap_a_path, cap_a_file) = create_shm_file("cwd-cap-a", &cap_bytes);
        let cap_a_pool = shm.create_pool(cap_a_file.as_fd(), cap_bytes.len() as i32, &qh, ());
        let cap_a_buf =
            cap_a_pool.create_buffer(0, 320, 200, 320 * 4, wl_shm::Format::Argb8888, &qh, ());

        let (cap_b_path, cap_b_file) = create_shm_file("cwd-cap-b", &cap_bytes);
        let cap_b_pool = shm.create_pool(cap_b_file.as_fd(), cap_bytes.len() as i32, &qh, ());
        let cap_b_buf =
            cap_b_pool.create_buffer(0, 320, 200, 320 * 4, wl_shm::Format::Argb8888, &qh, ());

        frame_a.copy_with_damage(&cap_a_buf);
        frame_b.copy(&cap_b_buf);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        assert!(
            !state.needs_redraw(),
            "immediate copy() must not set needs_redraw()"
        );
        assert!(
            state.has_immediate_screencopy(),
            "immediate copy() must be tracked via has_immediate_screencopy()"
        );

        // 3. Fulfill without scene damage: frame B emits ready, frame A stays pending.
        let damaged = state.take_needs_redraw();
        assert!(!damaged);
        state.fulfill_pending_screencopies_software(damaged);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        assert!(
            client_state.frames[1].ready && !client_state.frames[1].failed,
            "immediate copy frame B must emit ready"
        );
        assert!(
            !client_state.frames[0].ready && !client_state.frames[0].failed,
            "copy_with_damage frame A must remain pending until real scene damage occurs"
        );

        // 4. Commit new surface damage and fulfill: frame A emits damage and ready.
        win_surface.damage(0, 0, win_w, win_h);
        win_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(
            state.needs_redraw(),
            "surface damage commit must set needs_redraw()"
        );

        let damaged = state.take_needs_redraw();
        assert!(damaged);
        state.fulfill_pending_screencopies_software(damaged);
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        assert!(
            !client_state.frames[0].damages.is_empty(),
            "copy_with_damage frame A must emit damage event upon scene damage"
        );
        assert!(
            client_state.frames[0].ready && !client_state.frames[0].failed,
            "copy_with_damage frame A must emit ready after scene damage"
        );

        let _ = std::fs::remove_file(win_path);
        let _ = std::fs::remove_file(cap_a_path);
        let _ = std::fs::remove_file(cap_b_path);
    }

    #[test]
    fn software_screencopy_blackout_hides_windows_and_layers_while_locked() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 320, 200, None);

        let (conn, mut queue, mut client_state) = connect_test_client(&mut display, &mut state);
        let qh = queue.handle();

        let compositor = client_state
            .compositor
            .clone()
            .expect("wl_compositor missing");
        let wm_base = client_state.wm_base.clone().expect("xdg_wm_base missing");
        let layer_shell = client_state
            .layer_shell
            .clone()
            .expect("zwlr_layer_shell_v1 missing");
        let lock_manager = client_state
            .lock_manager
            .clone()
            .expect("ext_session_lock_manager_v1 missing");
        let shm = client_state.shm.clone().expect("wl_shm missing");
        let output = client_state.output.clone().expect("wl_output missing");
        let screencopy_mgr = client_state
            .screencopy_manager
            .clone()
            .expect("zwlr_screencopy_manager_v1 missing");

        let red_bgra = [0u8, 0, 255, 255];
        let green_bgra = [0u8, 255, 0, 255];
        let blue_bgra = [255u8, 0, 0, 255];

        // 1. Map a Top layer surface (320x32) filled with solid green BGRA.
        let layer_wl = compositor.create_surface(&qh, ());
        let layer_surface = layer_shell.get_layer_surface(
            &layer_wl,
            Some(&output),
            zwlr_layer_shell_v1::Layer::Top,
            "tycho-lock-test-bar".to_string(),
            &qh,
            (),
        );
        layer_surface.set_anchor(
            zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        );
        layer_surface.set_size(320, 32);
        layer_surface.set_exclusive_zone(32);
        layer_wl.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(
            client_state.layer_configured_serial.is_some(),
            "layer surface must receive initial configure"
        );

        let mut layer_bytes = Vec::with_capacity(320 * 32 * 4);
        for _ in 0..(320 * 32) {
            layer_bytes.extend_from_slice(&green_bgra);
        }
        let (layer_path, layer_file) = create_shm_file("lock-layer", &layer_bytes);
        let layer_pool = shm.create_pool(layer_file.as_fd(), layer_bytes.len() as i32, &qh, ());
        let layer_buf =
            layer_pool.create_buffer(0, 320, 32, 320 * 4, wl_shm::Format::Argb8888, &qh, ());
        layer_wl.attach(Some(&layer_buf), 0, 0);
        layer_wl.damage(0, 0, 320, 32);
        layer_wl.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        // 2. Map an xdg_toplevel filled with solid red BGRA.
        let win_surface = compositor.create_surface(&qh, ());
        let win_xdg = wm_base.get_xdg_surface(&win_surface, &qh, ());
        let _win_toplevel = win_xdg.get_toplevel(&qh, ());
        win_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let (win_w, win_h) = client_state.configured_size.unwrap_or((320, 168));
        let mut win_bytes = Vec::with_capacity((win_w as usize) * (win_h as usize) * 4);
        for _ in 0..((win_w as usize) * (win_h as usize)) {
            win_bytes.extend_from_slice(&red_bgra);
        }
        let (win_path, win_file) = create_shm_file("lock-win", &win_bytes);
        let win_pool = shm.create_pool(win_file.as_fd(), win_bytes.len() as i32, &qh, ());
        let win_buf = win_pool.create_buffer(
            0,
            win_w,
            win_h,
            win_w * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        win_surface.attach(Some(&win_buf), 0, 0);
        win_surface.damage(0, 0, win_w, win_h);
        win_surface.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        // Helper to run an immediate software screencopy and return the raw BGRA bytes.
        let run_capture = |tag: &str,
                           display: &mut Display<TychoCompositorState>,
                           state: &mut TychoCompositorState,
                           queue: &mut wayland_client::EventQueue<CaptureClientState>,
                           client_state: &mut CaptureClientState|
         -> Vec<u8> {
            let idx = client_state.frames.len();
            client_state.frames.push(FrameRecord::default());
            let frame = screencopy_mgr.capture_output(0, &output, &qh, idx);
            pump_wayland(display, state, &conn, queue, client_state);

            let cap_bytes = vec![0u8; 320 * 200 * 4];
            let (cap_path, cap_file) = create_shm_file(tag, &cap_bytes);
            let cap_pool = shm.create_pool(cap_file.as_fd(), cap_bytes.len() as i32, &qh, ());
            let cap_buf =
                cap_pool.create_buffer(0, 320, 200, 320 * 4, wl_shm::Format::Argb8888, &qh, ());
            frame.copy(&cap_buf);
            pump_wayland(display, state, &conn, queue, client_state);

            let damaged = state.take_needs_redraw();
            state.fulfill_pending_screencopies_software(damaged);
            pump_wayland(display, state, &conn, queue, client_state);

            assert!(
                client_state.frames[idx].ready && !client_state.frames[idx].failed,
                "capture {tag} must succeed"
            );
            let readback = std::fs::read(&cap_path).expect("failed to read capture shm");
            let _ = std::fs::remove_file(cap_path);
            readback
        };

        // 3. Unlocked capture: both red toplevel and green layer pixels must be present.
        let unlocked_pixels = run_capture(
            "unlocked",
            &mut display,
            &mut state,
            &mut queue,
            &mut client_state,
        );
        assert!(
            unlocked_pixels.as_chunks::<4>().0.contains(&red_bgra),
            "unlocked capture must contain red xdg_toplevel pixels"
        );
        assert!(
            unlocked_pixels.as_chunks::<4>().0.contains(&green_bgra),
            "unlocked capture must contain green layer-shell pixels"
        );

        // 4. Lock session without attaching a LockSurface yet -> solid black blackout.
        let session_lock = lock_manager.lock(&qh, ());
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(state.is_session_locked());

        let blackout_pixels = run_capture(
            "blackout",
            &mut display,
            &mut state,
            &mut queue,
            &mut client_state,
        );
        assert!(
            blackout_pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| *px == super::LOCK_BLACKOUT_BGRA),
            "locked capture without LockSurface must be 100% solid black [0, 0, 0, 255]"
        );

        // 5. Confirm lock, attach/ack/commit a full-output solid blue LockSurface -> blue only.
        assert!(state.confirm_pending_session_lock());
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(
            client_state.lock_locked,
            "session lock client must receive locked event"
        );

        let lock_wl = compositor.create_surface(&qh, ());
        let _lock_surface = session_lock.get_lock_surface(&lock_wl, &output, &qh, ());
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        let (_, lock_w, lock_h) = client_state
            .lock_surface_configured
            .expect("LockSurface must receive configure");
        let mut lock_bytes = Vec::with_capacity((lock_w as usize) * (lock_h as usize) * 4);
        for _ in 0..((lock_w as usize) * (lock_h as usize)) {
            lock_bytes.extend_from_slice(&blue_bgra);
        }
        let (lock_path, lock_file) = create_shm_file("lock-surface", &lock_bytes);
        let lock_pool = shm.create_pool(lock_file.as_fd(), lock_bytes.len() as i32, &qh, ());
        let lock_buf = lock_pool.create_buffer(
            0,
            lock_w as i32,
            lock_h as i32,
            (lock_w * 4) as i32,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        lock_wl.attach(Some(&lock_buf), 0, 0);
        lock_wl.damage(0, 0, lock_w as i32, lock_h as i32);
        lock_wl.commit();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        let locked_pixels = run_capture(
            "locked-blue",
            &mut display,
            &mut state,
            &mut queue,
            &mut client_state,
        );
        assert!(
            locked_pixels.as_chunks::<4>().0.contains(&blue_bgra),
            "locked capture with LockSurface must contain blue lock surface pixels"
        );
        assert!(
            !locked_pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| *px == red_bgra || *px == green_bgra),
            "locked capture must never expose red window or green layer-shell pixels"
        );

        // 6. Unlock and destroy -> red and green desktop pixels reappear.
        session_lock.unlock_and_destroy();
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );
        assert!(!state.is_session_locked());

        let restored_pixels = run_capture(
            "restored",
            &mut display,
            &mut state,
            &mut queue,
            &mut client_state,
        );
        assert!(
            restored_pixels.as_chunks::<4>().0.contains(&red_bgra),
            "restored unlocked capture must contain red xdg_toplevel pixels again"
        );
        assert!(
            restored_pixels.as_chunks::<4>().0.contains(&green_bgra),
            "restored unlocked capture must contain green layer-shell pixels again"
        );

        let _ = std::fs::remove_file(layer_path);
        let _ = std::fs::remove_file(win_path);
        let _ = std::fs::remove_file(lock_path);
    }

    #[test]
    fn screencopy_captures_secondary_output_region_in_local_coordinates() {
        use std::collections::HashMap;
        use std::os::unix::net::UnixStream;

        use wayland_client::EventQueue;

        use crate::output_config::{arrange_outputs, OutputProfileConfig, VrrMode};

        #[derive(Default)]
        struct SecondaryCaptureClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
            screencopy_manager: Option<client_manager::ZwlrScreencopyManagerV1>,
            outputs: HashMap<u32, (wl_output::WlOutput, Option<String>)>,
            layer_configured: Option<(u32, u32)>,
            frames: Vec<FrameRecord>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for SecondaryCaptureClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                            state.compositor = Some(registry.bind(name, version.min(5), qh, ()));
                        }
                        "wl_shm" => {
                            state.shm = Some(registry.bind(name, version.min(1), qh, ()));
                        }
                        "zwlr_layer_shell_v1" => {
                            state.layer_shell = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        "zwlr_screencopy_manager_v1" => {
                            state.screencopy_manager =
                                Some(registry.bind(name, version.min(3), qh, ()));
                        }
                        "wl_output" => {
                            let out = registry.bind(name, version.min(4), qh, name);
                            state.outputs.insert(name, (out, None));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_output::WlOutput, u32> for SecondaryCaptureClient {
            fn event(
                state: &mut Self,
                _: &wl_output::WlOutput,
                event: wl_output::Event,
                global_name: &u32,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_output::Event::Name { name } = event {
                    if let Some(entry) = state.outputs.get_mut(global_name) {
                        entry.1 = Some(name);
                    }
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for SecondaryCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_surface::WlSurface, ()> for SecondaryCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm::WlShm, ()> for SecondaryCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_shm::WlShm,
                _: wl_shm::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for SecondaryCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_shm_pool::WlShmPool,
                _: wl_shm_pool::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wayland_client::protocol::wl_buffer::WlBuffer, ()> for SecondaryCaptureClient {
            fn event(
                _: &mut Self,
                _: &wayland_client::protocol::wl_buffer::WlBuffer,
                _: wayland_client::protocol::wl_buffer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for SecondaryCaptureClient {
            fn event(
                _: &mut Self,
                _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
                _: zwlr_layer_shell_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for SecondaryCaptureClient {
            fn event(
                state: &mut Self,
                proxy: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
                event: zwlr_layer_surface_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let zwlr_layer_surface_v1::Event::Configure {
                    serial,
                    width,
                    height,
                } = event
                {
                    proxy.ack_configure(serial);
                    state.layer_configured = Some((width, height));
                }
            }
        }

        impl Dispatch<client_manager::ZwlrScreencopyManagerV1, ()> for SecondaryCaptureClient {
            fn event(
                _: &mut Self,
                _: &client_manager::ZwlrScreencopyManagerV1,
                _: client_manager::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<client_frame::ZwlrScreencopyFrameV1, usize> for SecondaryCaptureClient {
            fn event(
                state: &mut Self,
                _: &client_frame::ZwlrScreencopyFrameV1,
                event: client_frame::Event,
                idx: &usize,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                let rec = &mut state.frames[*idx];
                match event {
                    client_frame::Event::Buffer {
                        format: wayland_client::WEnum::Value(fmt),
                        width,
                        height,
                        stride,
                    } => {
                        rec.buffers.push((fmt, width, height, stride));
                    }
                    client_frame::Event::BufferDone => {
                        rec.buffer_done = true;
                    }
                    client_frame::Event::Flags { flags } => {
                        rec.flags = Some(flags.into());
                    }
                    client_frame::Event::Ready { .. } => {
                        rec.ready = true;
                    }
                    client_frame::Event::Failed => {
                        rec.failed = true;
                    }
                    _ => {}
                }
            }
        }

        fn pump_secondary(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            queue: &mut EventQueue<SecondaryCaptureClient>,
            client: &mut SecondaryCaptureClient,
        ) {
            for _ in 0..8 {
                let _ = conn.flush();
                display.dispatch_clients(state).expect("dispatch server");
                display.flush_clients().expect("flush server");
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                queue.dispatch_pending(client).expect("dispatch client");
            }
        }

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);
        let arranged = arrange_outputs(&[
            OutputProfileConfig {
                connector: "DP-1".to_string(),
                physical_px: (1920, 1080),
                refresh_mhz: 60_000,
                scale: 1.0,
                position: Some((0, 0)),
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
            OutputProfileConfig {
                connector: "HDMI-A-1".to_string(),
                physical_px: (64, 48),
                refresh_mhz: 60_000,
                scale: 1.0,
                position: Some((1920, 0)),
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
        ])
        .expect("arrange_outputs");
        state.apply_resolved_outputs(&arranged);

        let (server_sock, client_sock) = UnixStream::pair().expect("UnixStream::pair");
        display
            .handle()
            .insert_client(server_sock, Arc::new(ClientState::default()))
            .expect("insert_client");
        let conn = Connection::from_socket(client_sock).expect("Connection");
        let mut queue = conn.new_event_queue::<SecondaryCaptureClient>();
        let qh = queue.handle();
        let mut client = SecondaryCaptureClient::default();
        let _registry = conn.display().get_registry(&qh, ());
        pump_secondary(&mut display, &mut state, &conn, &mut queue, &mut client);

        let compositor = client.compositor.clone().expect("wl_compositor");
        let shm = client.shm.clone().expect("wl_shm");
        let layer_shell = client.layer_shell.clone().expect("zwlr_layer_shell_v1");
        let screencopy = client
            .screencopy_manager
            .clone()
            .expect("zwlr_screencopy_manager_v1");
        let hdmi_output = client
            .outputs
            .values()
            .find(|(_, name)| name.as_deref() == Some("HDMI-A-1"))
            .map(|(out, _)| out.clone())
            .expect("HDMI-A-1 wl_output must exist");

        // Place a solid magenta layer-shell surface covering HDMI-A-1 (64x48).
        let magenta_bgra: [u8; 4] = [255, 0, 255, 255];
        let mut src_bytes = Vec::with_capacity(64 * 48 * 4);
        for _ in 0..(64 * 48) {
            src_bytes.extend_from_slice(&magenta_bgra);
        }
        let (src_path, src_file) = create_shm_file("secondary-layer", &src_bytes);
        let src_pool = shm.create_pool(src_file.as_fd(), src_bytes.len() as i32, &qh, ());
        let src_buf = src_pool.create_buffer(0, 64, 48, 64 * 4, wl_shm::Format::Argb8888, &qh, ());

        let layer_wl = compositor.create_surface(&qh, ());
        let layer = layer_shell.get_layer_surface(
            &layer_wl,
            Some(&hdmi_output),
            zwlr_layer_shell_v1::Layer::Top,
            "secondary-solid".to_string(),
            &qh,
            (),
        );
        layer.set_anchor(
            zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Bottom
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        );
        layer.set_size(64, 48);
        layer_wl.commit();
        pump_secondary(&mut display, &mut state, &conn, &mut queue, &mut client);
        assert_eq!(client.layer_configured, Some((64, 48)));

        layer_wl.attach(Some(&src_buf), 0, 0);
        layer_wl.damage(0, 0, 64, 48);
        layer_wl.commit();
        pump_secondary(&mut display, &mut state, &conn, &mut queue, &mut client);

        // Capture a local sub-region of HDMI-A-1 via zwlr_screencopy_manager_v1.capture_output_region.
        let frame_idx = client.frames.len();
        client.frames.push(FrameRecord::default());
        let frame = screencopy.capture_output_region(0, &hdmi_output, 8, 6, 32, 24, &qh, frame_idx);
        pump_secondary(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(
            !client.frames[frame_idx].failed,
            "secondary output screencopy must not fail"
        );
        assert!(
            client.frames[frame_idx].buffer_done,
            "secondary output screencopy must emit buffer_done"
        );
        assert!(
            client.frames[frame_idx]
                .buffers
                .contains(&(wl_shm::Format::Argb8888, 32, 24, 32 * 4)),
            "secondary output region screencopy must advertise local region 32x24, got {:?}",
            client.frames[frame_idx].buffers
        );

        let dst_bytes = vec![0u8; 32 * 24 * 4];
        let (dst_path, dst_file) = create_shm_file("secondary-capture", &dst_bytes);
        let dst_pool = shm.create_pool(dst_file.as_fd(), dst_bytes.len() as i32, &qh, ());
        let dst_buf = dst_pool.create_buffer(0, 32, 24, 32 * 4, wl_shm::Format::Argb8888, &qh, ());
        frame.copy(&dst_buf);
        pump_secondary(&mut display, &mut state, &conn, &mut queue, &mut client);

        state.fulfill_pending_screencopies_software(true);
        pump_secondary(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(
            client.frames[frame_idx].ready,
            "secondary output screencopy must emit ready"
        );
        assert!(!client.frames[frame_idx].failed);

        let captured = std::fs::read(&dst_path).expect("read captured SHM file");
        assert_eq!(captured.len(), 32 * 24 * 4);
        assert!(
            captured
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| *px == magenta_bgra),
            "captured HDMI-A-1 region pixels must match the magenta surface rendered on HDMI-A-1"
        );

        let _ = std::fs::remove_file(src_path);
        let _ = std::fs::remove_file(dst_path);
    }

    #[test]
    fn screencopy_captures_rotated_90_output_full_and_subregion_without_truncation() {
        use std::collections::HashMap;
        use std::os::unix::net::UnixStream;

        use smithay::utils::Transform;
        use tycho_tiler::{AspectProfile, PixelRect};
        use wayland_client::{EventQueue, WEnum};

        use super::CLEAR_BGRA;
        use crate::output_config::{ResolvedOutput, VrrMode};

        #[derive(Default)]
        struct RotatedCaptureClient {
            compositor: Option<wl_compositor::WlCompositor>,
            shm: Option<wl_shm::WlShm>,
            layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
            screencopy_manager: Option<client_manager::ZwlrScreencopyManagerV1>,
            outputs: HashMap<u32, (wl_output::WlOutput, Option<String>)>,
            layer_configured: Option<(u32, u32)>,
            frames: Vec<FrameRecord>,
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for RotatedCaptureClient {
            fn event(
                state: &mut Self,
                registry: &wl_registry::WlRegistry,
                event: wl_registry::Event,
                _: &(),
                _: &Connection,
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
                            state.compositor = Some(registry.bind(name, version.min(5), qh, ()));
                        }
                        "wl_shm" => {
                            state.shm = Some(registry.bind(name, version.min(1), qh, ()));
                        }
                        "zwlr_layer_shell_v1" => {
                            state.layer_shell = Some(registry.bind(name, version.min(4), qh, ()));
                        }
                        "zwlr_screencopy_manager_v1" => {
                            state.screencopy_manager =
                                Some(registry.bind(name, version.min(3), qh, ()));
                        }
                        "wl_output" => {
                            let out = registry.bind(name, version.min(4), qh, name);
                            state.outputs.insert(name, (out, None));
                        }
                        _ => {}
                    }
                }
            }
        }

        impl Dispatch<wl_output::WlOutput, u32> for RotatedCaptureClient {
            fn event(
                state: &mut Self,
                _: &wl_output::WlOutput,
                event: wl_output::Event,
                global_name: &u32,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let wl_output::Event::Name { name } = event {
                    if let Some(entry) = state.outputs.get_mut(global_name) {
                        entry.1 = Some(name);
                    }
                }
            }
        }

        impl Dispatch<wl_compositor::WlCompositor, ()> for RotatedCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_compositor::WlCompositor,
                _: wl_compositor::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_surface::WlSurface, ()> for RotatedCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_surface::WlSurface,
                _: wl_surface::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm::WlShm, ()> for RotatedCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_shm::WlShm,
                _: wl_shm::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_shm_pool::WlShmPool, ()> for RotatedCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_shm_pool::WlShmPool,
                _: wl_shm_pool::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<wl_buffer::WlBuffer, ()> for RotatedCaptureClient {
            fn event(
                _: &mut Self,
                _: &wl_buffer::WlBuffer,
                _: wl_buffer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for RotatedCaptureClient {
            fn event(
                _: &mut Self,
                _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
                _: zwlr_layer_shell_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for RotatedCaptureClient {
            fn event(
                state: &mut Self,
                layer: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
                event: zwlr_layer_surface_v1::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let zwlr_layer_surface_v1::Event::Configure {
                    serial,
                    width,
                    height,
                } = event
                {
                    state.layer_configured = Some((width, height));
                    layer.ack_configure(serial);
                }
            }
        }

        impl Dispatch<client_manager::ZwlrScreencopyManagerV1, ()> for RotatedCaptureClient {
            fn event(
                _: &mut Self,
                _: &client_manager::ZwlrScreencopyManagerV1,
                _: client_manager::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<client_frame::ZwlrScreencopyFrameV1, usize> for RotatedCaptureClient {
            fn event(
                state: &mut Self,
                _: &client_frame::ZwlrScreencopyFrameV1,
                event: client_frame::Event,
                idx: &usize,
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                let rec = &mut state.frames[*idx];
                match event {
                    client_frame::Event::Buffer {
                        format: WEnum::Value(fmt),
                        width,
                        height,
                        stride,
                    } => {
                        rec.buffers.push((fmt, width, height, stride));
                    }
                    client_frame::Event::BufferDone => {
                        rec.buffer_done = true;
                    }
                    client_frame::Event::Flags { flags } => {
                        rec.flags = Some(flags.into());
                    }
                    client_frame::Event::Ready { .. } => {
                        rec.ready = true;
                    }
                    client_frame::Event::Failed => {
                        rec.failed = true;
                    }
                    _ => {}
                }
            }
        }

        fn pump_rotated(
            display: &mut Display<TychoCompositorState>,
            state: &mut TychoCompositorState,
            conn: &Connection,
            queue: &mut EventQueue<RotatedCaptureClient>,
            client: &mut RotatedCaptureClient,
        ) {
            for _ in 0..8 {
                let _ = conn.flush();
                display.dispatch_clients(state).expect("dispatch server");
                display.flush_clients().expect("flush server");
                if let Some(guard) = conn.prepare_read() {
                    let _ = guard.read();
                }
                queue.dispatch_pending(client).expect("dispatch client");
            }
        }

        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Display");
        let mut state = TychoCompositorState::new(display.handle(), 64, 32, None);
        let dp1 = ResolvedOutput {
            connector: "DP-1".to_string(),
            physical_px: (64, 32),
            refresh_mhz: 60_000,
            scale: 1.0,
            logical_rect: PixelRect {
                x: 0,
                y: 0,
                width: 64,
                height: 32,
            },
            aspect_profile: AspectProfile::from_dimensions(64, 32),
            vrr: VrrMode::Off,
            allow_tearing: false,
        };
        let hdmi1 = ResolvedOutput {
            connector: "HDMI-A-1".to_string(),
            physical_px: (32, 16),
            refresh_mhz: 60_000,
            scale: 1.0,
            logical_rect: PixelRect {
                x: 64,
                y: 0,
                width: 16,
                height: 32,
            },
            aspect_profile: AspectProfile::from_dimensions(16, 32),
            vrr: VrrMode::Off,
            allow_tearing: false,
        };
        state.apply_resolved_outputs_with_transforms(
            &[(dp1, Transform::Normal), (hdmi1, Transform::_90)],
            true,
        );

        let (server_sock, client_sock) = UnixStream::pair().expect("UnixStream::pair");
        display
            .handle()
            .insert_client(server_sock, Arc::new(ClientState::default()))
            .expect("insert_client");
        let conn = Connection::from_socket(client_sock).expect("Connection");
        let mut queue = conn.new_event_queue::<RotatedCaptureClient>();
        let qh = queue.handle();
        let mut client = RotatedCaptureClient::default();
        let _registry = conn.display().get_registry(&qh, ());
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);

        let compositor = client.compositor.clone().expect("wl_compositor");
        let shm = client.shm.clone().expect("wl_shm");
        let layer_shell = client.layer_shell.clone().expect("zwlr_layer_shell_v1");
        let screencopy = client
            .screencopy_manager
            .clone()
            .expect("zwlr_screencopy_manager_v1");
        let hdmi_output = client
            .outputs
            .values()
            .find(|(_, name)| name.as_deref() == Some("HDMI-A-1"))
            .map(|(out, _)| out.clone())
            .expect("HDMI-A-1 wl_output must exist");

        // Place a solid cyan layer-shell surface covering the lower half (0, 16, 16, 16)
        // of rotated HDMI-A-1 (logical 16x32).
        let cyan_bgra: [u8; 4] = [255, 255, 0, 255];
        let mut src_bytes = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..(16 * 16) {
            src_bytes.extend_from_slice(&cyan_bgra);
        }
        let (src_path, src_file) = create_shm_file("rotated-lower-half", &src_bytes);
        let src_pool = shm.create_pool(src_file.as_fd(), src_bytes.len() as i32, &qh, ());
        let src_buf = src_pool.create_buffer(0, 16, 16, 16 * 4, wl_shm::Format::Argb8888, &qh, ());

        let layer_wl = compositor.create_surface(&qh, ());
        let layer = layer_shell.get_layer_surface(
            &layer_wl,
            Some(&hdmi_output),
            zwlr_layer_shell_v1::Layer::Top,
            "rotated-lower-half".to_string(),
            &qh,
            (),
        );
        layer.set_anchor(
            zwlr_layer_surface_v1::Anchor::Bottom
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        );
        layer.set_size(16, 16);
        layer_wl.commit();
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);
        assert_eq!(client.layer_configured, Some((16, 16)));

        layer_wl.attach(Some(&src_buf), 0, 0);
        layer_wl.damage(0, 0, 16, 16);
        layer_wl.commit();
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);

        // 1. Full-output capture on rotated HDMI-A-1 must advertise 16x32 (not truncated to 16x16).
        let full_idx = client.frames.len();
        client.frames.push(FrameRecord::default());
        let full_frame = screencopy.capture_output(0, &hdmi_output, &qh, full_idx);
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(!client.frames[full_idx].failed);
        assert!(client.frames[full_idx].buffer_done);
        assert!(
            client.frames[full_idx]
                .buffers
                .contains(&(wl_shm::Format::Argb8888, 16, 32, 16 * 4)),
            "rotated 90deg full capture must advertise 16x32, got {:?}",
            client.frames[full_idx].buffers
        );

        let full_dst_bytes = vec![0u8; 16 * 32 * 4];
        let (full_dst_path, full_dst_file) = create_shm_file("rotated-full-cap", &full_dst_bytes);
        let full_dst_pool =
            shm.create_pool(full_dst_file.as_fd(), full_dst_bytes.len() as i32, &qh, ());
        let full_dst_buf =
            full_dst_pool.create_buffer(0, 16, 32, 16 * 4, wl_shm::Format::Argb8888, &qh, ());
        full_frame.copy(&full_dst_buf);
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);

        state.fulfill_pending_screencopies_software(true);
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);
        assert!(client.frames[full_idx].ready);
        assert!(!client.frames[full_idx].failed);

        let full_captured = std::fs::read(&full_dst_path).expect("read full captured SHM");
        assert_eq!(full_captured.len(), 16 * 32 * 4);
        let (full_pixels, _) = full_captured.as_chunks::<4>();
        assert!(
            full_pixels[..(16 * 16)].iter().all(|px| *px == CLEAR_BGRA),
            "upper half of rotated 16x32 full capture must be background clear color"
        );
        assert!(
            full_pixels[(16 * 16)..].iter().all(|px| *px == cyan_bgra),
            "lower half of rotated 16x32 full capture must contain the cyan layer surface"
        );

        // 2. Sub-region capture (0, 16, 16, 16) must advertise 16x16 and return lower-half cyan pixels.
        let sub_idx = client.frames.len();
        client.frames.push(FrameRecord::default());
        let sub_frame =
            screencopy.capture_output_region(0, &hdmi_output, 0, 16, 16, 16, &qh, sub_idx);
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);

        assert!(!client.frames[sub_idx].failed);
        assert!(client.frames[sub_idx].buffer_done);
        assert!(
            client.frames[sub_idx]
                .buffers
                .contains(&(wl_shm::Format::Argb8888, 16, 16, 16 * 4)),
            "rotated 90deg lower-half subregion capture must advertise 16x16, got {:?}",
            client.frames[sub_idx].buffers
        );

        let sub_dst_bytes = vec![0u8; 16 * 16 * 4];
        let (sub_dst_path, sub_dst_file) = create_shm_file("rotated-sub-cap", &sub_dst_bytes);
        let sub_dst_pool =
            shm.create_pool(sub_dst_file.as_fd(), sub_dst_bytes.len() as i32, &qh, ());
        let sub_dst_buf =
            sub_dst_pool.create_buffer(0, 16, 16, 16 * 4, wl_shm::Format::Argb8888, &qh, ());
        sub_frame.copy(&sub_dst_buf);
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);

        state.fulfill_pending_screencopies_software(true);
        pump_rotated(&mut display, &mut state, &conn, &mut queue, &mut client);
        assert!(client.frames[sub_idx].ready);
        assert!(!client.frames[sub_idx].failed);

        let sub_captured = std::fs::read(&sub_dst_path).expect("read subregion captured SHM");
        assert_eq!(sub_captured.len(), 16 * 16 * 4);
        assert!(
            sub_captured
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| *px == cyan_bgra),
            "subregion (0, 16, 16, 16) on rotated HDMI-A-1 must return the lower-half cyan pixels"
        );

        let _ = std::fs::remove_file(src_path);
        let _ = std::fs::remove_file(full_dst_path);
        let _ = std::fs::remove_file(sub_dst_path);
    }
}
