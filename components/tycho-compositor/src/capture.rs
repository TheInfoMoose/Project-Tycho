use std::sync::Mutex;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::{Buffer as AllocatorBuffer, Fourcc};
use smithay::backend::renderer::utils::RendererSurfaceStateUserData;
use smithay::desktop::layer_map_for_output;
use smithay::output::Output;
use smithay::reexports::wayland_server::backend::GlobalId;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_shm;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Logical, Physical, Point, Rectangle, Size};
use smithay::wayland::compositor::{with_surface_tree_downward, TraversalAction};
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
const CLEAR_COLOR_F32: [f32; 4] = [0.08, 0.09, 0.11, 1.0];

/// Pre-quantized little-endian BGRA clear pixel for `[0.08, 0.09, 0.11, 1.0]`.
const CLEAR_BGRA: [u8; 4] = [28, 23, 20, 255];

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
}

/// Per-resource state attached to each `zwlr_screencopy_frame_v1` object.
pub struct ScreencopyFrameData {
    inner: Mutex<ScreencopyFrameInner>,
}

impl ScreencopyFrameData {
    fn new(geometry: Option<CaptureGeometry>, terminated: bool) -> Self {
        Self {
            inner: Mutex::new(ScreencopyFrameInner {
                used_or_terminated: terminated,
                geometry,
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
        dmabuf: Dmabuf,
    },
}

struct PendingScreencopy {
    frame: ZwlrScreencopyFrameV1,
    target: CaptureTarget,
    physical_region: Rectangle<i32, Physical>,
    phys_w: u32,
    phys_h: u32,
    wait_for_damage: bool,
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
        if size.w > 0 && size.h > 0 {
            let _ = notifier.successful::<Self>();
        } else {
            notifier.failed();
        }
    }
}

delegate_viewporter!(TychoCompositorState);
delegate_fractional_scale!(TychoCompositorState);
delegate_dmabuf!(TychoCompositorState);

fn compute_capture_geometry(
    state: &TychoCompositorState,
    requested: Rectangle<i32, Logical>,
) -> Option<CaptureGeometry> {
    if requested.size.w <= 0 || requested.size.h <= 0 {
        return None;
    }

    let (out_w, out_h) = state.workspaces.output_dimensions();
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
    let scale = state.output.current_scale().fractional_scale();

    let (out_phys_w, out_phys_h) = output_physical_dimensions(state);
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

fn output_physical_dimensions(state: &TychoCompositorState) -> (u32, u32) {
    if let Some(mode) = state.output.current_mode() {
        let w = u32::try_from(mode.size.w).unwrap_or(1).max(1);
        let h = u32::try_from(mode.size.h).unwrap_or(1).max(1);
        (w, h)
    } else {
        let (lw, lh) = state.workspaces.output_dimensions();
        let scale = state.output.current_scale().fractional_scale();
        let w = ((lw as f64) * scale).round().max(1.0) as u32;
        let h = ((lh as f64) * scale).round().max(1.0) as u32;
        (w, h)
    }
}

fn start_capture_frame(
    state: &TychoCompositorState,
    frame_new: New<ZwlrScreencopyFrameV1>,
    data_init: &mut DataInit<'_, TychoCompositorState>,
    wl_output: &smithay::reexports::wayland_server::protocol::wl_output::WlOutput,
    requested: Rectangle<i32, Logical>,
) {
    let matches_output =
        Output::from_resource(wl_output).is_some_and(|bound| bound == state.output);
    let geometry = if matches_output {
        compute_capture_geometry(state, requested)
    } else {
        None
    };

    let terminated = geometry.is_none();
    let frame = data_init.init(frame_new, ScreencopyFrameData::new(geometry, terminated));

    let Some(geom) = geometry else {
        frame.failed();
        return;
    };

    let stride = geom.phys_w.saturating_mul(4);
    frame.buffer(wl_shm::Format::Argb8888, geom.phys_w, geom.phys_h, stride);
    frame.buffer(wl_shm::Format::Xrgb8888, geom.phys_w, geom.phys_h, stride);
    if frame.version() >= 3 {
        frame.linux_dmabuf(Fourcc::Argb8888 as u32, geom.phys_w, geom.phys_h);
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
                overlay_cursor: _,
                output,
            } => {
                let (out_w, out_h) = state.workspaces.output_dimensions();
                let requested = Rectangle::new(
                    Point::from((0, 0)),
                    Size::from((out_w as i32, out_h as i32)),
                );
                start_capture_frame(state, frame, data_init, &output, requested);
            }
            zwlr_screencopy_manager_v1::Request::CaptureOutputRegion {
                frame,
                overlay_cursor: _,
                output,
                x,
                y,
                width,
                height,
            } => {
                let requested = Rectangle::new(Point::from((x, y)), Size::from((width, height)));
                start_capture_frame(state, frame, data_init, &output, requested);
            }
            zwlr_screencopy_manager_v1::Request::Destroy => {}
            _ => {}
        }
    }
}

fn validate_capture_buffer(buffer: WlBuffer, phys_w: u32, phys_h: u32) -> Option<CaptureTarget> {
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
            if size.w == expected_w && size.h == expected_h {
                Some(CaptureTarget::Dmabuf {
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
    let geometry = {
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
        guard.geometry
    };

    let Some(geom) = geometry else {
        frame.post_error(
            zwlr_screencopy_frame_v1::Error::AlreadyUsed,
            "screencopy frame has already failed",
        );
        return;
    };

    let Some(target) = validate_capture_buffer(buffer, geom.phys_w, geom.phys_h) else {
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
        target,
        physical_region: geom.physical_region,
        phys_w: geom.phys_w,
        phys_h: geom.phys_h,
        wait_for_damage,
    });

    if !wait_for_damage {
        state.request_redraw();
    }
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

fn collect_software_surfaces(state: &TychoCompositorState) -> Vec<SoftwareSurfaceLayer> {
    let mut surfaces = Vec::new();

    {
        let layer_map = layer_map_for_output(&state.output);
        for layer_kind in [Layer::Background, Layer::Bottom] {
            for layer in layer_map.layers_on(layer_kind) {
                if let Some(geo) = layer_map.layer_geometry(layer) {
                    surfaces.push(SoftwareSurfaceLayer {
                        surface: layer.wl_surface().clone(),
                        location: geo.loc,
                    });
                }
            }
        }
    }

    for window in state.space.elements() {
        if let (Some(loc), Some(toplevel)) =
            (state.space.element_location(window), window.toplevel())
        {
            let geom_loc = window.geometry().loc;
            surfaces.push(SoftwareSurfaceLayer {
                surface: toplevel.wl_surface().clone(),
                location: loc - geom_loc,
            });
        }
    }

    {
        let layer_map = layer_map_for_output(&state.output);
        for layer_kind in [Layer::Top, Layer::Overlay] {
            for layer in layer_map.layers_on(layer_kind) {
                if let Some(geo) = layer_map.layer_geometry(layer) {
                    surfaces.push(SoftwareSurfaceLayer {
                        surface: layer.wl_surface().clone(),
                        location: geo.loc,
                    });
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

    with_surface_tree_downward(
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

            let surf_x = loc.x as f64;
            let surf_y = loc.y as f64;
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
) -> bool {
    let row_bytes = (phys_w as usize) * 4;
    if src_pixels.len() < row_bytes * (phys_h as usize) {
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
            let src_off = row * row_bytes;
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

    let surfaces = collect_software_surfaces(state);
    let scale = state.output.current_scale().fractional_scale();
    let elapsed = state.start_time.elapsed();

    for capture in ready {
        match capture.target {
            CaptureTarget::Dmabuf { .. } => {
                capture.frame.failed();
            }
            CaptureTarget::Shm { buffer, format } => {
                let pixel_count = (capture.phys_w as usize) * (capture.phys_h as usize);
                let mut canvas_buf = vec![0u8; pixel_count * 4];
                for chunk in canvas_buf.as_chunks_mut::<4>().0 {
                    *chunk = CLEAR_BGRA;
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

                if write_bgra_pixels_to_shm(&buffer, capture.phys_w, capture.phys_h, &canvas_buf) {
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

/// Fulfills queued `zwlr_screencopy_frame_v1` captures using [`GlowRenderer`].
#[cfg(any(feature = "winit-backend", feature = "drm-kms"))]
pub(crate) fn fulfill_pending_screencopies_glow_impl(
    state: &mut TychoCompositorState,
    renderer: &mut smithay::backend::renderer::glow::GlowRenderer,
    damaged: bool,
) {
    use smithay::backend::renderer::damage::OutputDamageTracker;
    use smithay::backend::renderer::element::surface::WaylandSurfaceRenderElement;
    use smithay::backend::renderer::gles::GlesRenderbuffer;
    use smithay::backend::renderer::glow::GlowRenderer;
    use smithay::backend::renderer::{Bind, Blit, ExportMem, Offscreen, TextureFilter};
    use smithay::desktop::space::render_output;
    use smithay::utils::Buffer as BufferCoord;

    let ready = state.screencopy_state.take_ready(damaged);
    if ready.is_empty() {
        return;
    }

    let (out_phys_w, out_phys_h) = output_physical_dimensions(state);
    let elapsed = state.start_time.elapsed();

    for capture in ready {
        let mut capture_tracker = OutputDamageTracker::from_output(&state.output);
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
                            render_output::<
                                GlowRenderer,
                                WaylandSurfaceRenderElement<GlowRenderer>,
                                _,
                                _,
                            >(
                                &state.output,
                                renderer,
                                &mut fb,
                                1.0,
                                0,
                                [&state.space],
                                &[],
                                &mut capture_tracker,
                                CLEAR_COLOR_F32,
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
                        render_output::<
                            GlowRenderer,
                            WaylandSurfaceRenderElement<GlowRenderer>,
                            _,
                            _,
                        >(
                            &state.output,
                            renderer,
                            &mut offscreen_fb,
                            1.0,
                            0,
                            [&state.space],
                            &[],
                            &mut capture_tracker,
                            CLEAR_COLOR_F32,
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
                    render_output::<GlowRenderer, WaylandSurfaceRenderElement<GlowRenderer>, _, _>(
                        &state.output,
                        renderer,
                        &mut offscreen_fb,
                        1.0,
                        0,
                        [&state.space],
                        &[],
                        &mut capture_tracker,
                        CLEAR_COLOR_F32,
                    )
                    .ok()?;

                    if let Ok(mapping) = ExportMem::copy_framebuffer(
                        renderer,
                        &offscreen_fb,
                        copy_region,
                        target_fourcc,
                    ) {
                        let pixels = ExportMem::map_texture(renderer, &mapping).ok()?;
                        return Some(write_bgra_pixels_to_shm(
                            &buffer,
                            capture.phys_w,
                            capture.phys_h,
                            pixels,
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
    use smithay::reexports::wayland_server::Display;
    use wayland_client::protocol::{
        wl_buffer, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_surface,
    };
    use wayland_client::{Connection, Dispatch, QueueHandle};
    use wayland_protocols::wp::fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
    };
    use wayland_protocols::wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1;
    use wayland_protocols::wp::viewporter::client::wp_viewporter;
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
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
        ready: bool,
        failed: bool,
    }

    #[derive(Default)]
    struct CaptureClientState {
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        output: Option<wl_output::WlOutput>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        viewporter: Option<wp_viewporter::WpViewporter>,
        fractional_scale_manager:
            Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
        screencopy_manager: Option<client_manager::ZwlrScreencopyManagerV1>,
        screencopy_version: u32,
        dmabuf: Option<zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1>,
        preferred_scales: Vec<u32>,
        configured_serial: Option<u32>,
        configured_size: Option<(i32, i32)>,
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
                    "wl_shm" => {
                        state.shm = Some(registry.bind(name, version.min(1), qh, ()));
                    }
                    "wl_output" => {
                        state.output = Some(registry.bind(name, version.min(4), qh, ()));
                    }
                    "xdg_wm_base" => {
                        state.wm_base = Some(registry.bind(name, version.min(5), qh, ()));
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

    #[test]
    fn screencopy_viewporter_fractional_scale_and_dmabuf_roundtrip() {
        let mut display: Display<TychoCompositorState> =
            Display::new().expect("failed to create Wayland display");
        let mut state = TychoCompositorState::new(display.handle(), 1920, 1080, None);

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
        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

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

        let _dmabuf_global = state.init_dmabuf_global(vec![Format {
            code: Fourcc::Argb8888,
            modifier: Modifier::Linear,
        }]);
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

        // 3. Map a solid-color wl_shm xdg_toplevel window.
        let wm_base = client_state.wm_base.clone().expect("xdg_wm_base missing");
        let shm = client_state.shm.clone().expect("wl_shm missing");
        let output = client_state.output.clone().expect("wl_output missing");
        let screencopy_mgr = client_state
            .screencopy_manager
            .clone()
            .expect("zwlr_screencopy_manager_v1 missing");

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
        // Solid BGRA color: B=0x44, G=0x88, R=0xCC, A=0xFF.
        let solid_bgra: [u8; 4] = [0x44, 0x88, 0xCC, 0xFF];
        let win_bytes: Vec<u8> = solid_bgra
            .iter()
            .copied()
            .cycle()
            .take((win_w as usize) * (win_h as usize) * 4)
            .collect();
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

        // Request full-output capture_output (frame 0).
        client_state.frames.push(FrameRecord::default());
        let full_frame = screencopy_mgr.capture_output(0, &output, &qh, 0);

        // Request sub-region capture_output_region (frame 1).
        client_state.frames.push(FrameRecord::default());
        let region_frame = screencopy_mgr.capture_output_region(0, &output, 10, 10, 64, 48, &qh, 1);

        // Request out-of-bounds capture_output_region (frame 2) -> must immediately fail.
        client_state.frames.push(FrameRecord::default());
        let _oob_frame = screencopy_mgr.capture_output_region(0, &output, 500, 500, 64, 48, &qh, 2);

        pump_wayland(
            &mut display,
            &mut state,
            &conn,
            &mut queue,
            &mut client_state,
        );

        assert!(
            client_state.frames[0]
                .buffers
                .iter()
                .any(|&(fmt, w, h, s)| fmt == wl_shm::Format::Argb8888
                    && w == 320
                    && h == 200
                    && s == 320 * 4),
            "full capture must advertise Argb8888 SHM buffer"
        );
        assert!(
            !client_state.frames[0].linux_dmabufs.is_empty(),
            "full capture v3 must advertise linux_dmabuf"
        );
        assert!(
            client_state.frames[0].buffer_done,
            "full capture v3 must emit buffer_done"
        );

        assert!(
            client_state.frames[1]
                .buffers
                .iter()
                .any(|&(fmt, w, h, s)| fmt == wl_shm::Format::Argb8888
                    && w == 64
                    && h == 48
                    && s == 64 * 4),
            "region capture must advertise clipped 64x48 SHM buffer"
        );
        assert!(
            !client_state.frames[1].linux_dmabufs.is_empty(),
            "region capture v3 must advertise linux_dmabuf"
        );
        assert!(
            client_state.frames[1].buffer_done,
            "region capture v3 must emit buffer_done"
        );

        assert!(
            client_state.frames[2].failed,
            "out-of-bounds capture_output_region must immediately emit failed"
        );

        // Submit wl_shm copy for both frame 0 and frame 1.
        let full_cap_bytes = vec![0u8; 320 * 200 * 4];
        let (full_cap_path, full_cap_file) = create_shm_file("cap-full", &full_cap_bytes);
        let full_pool =
            shm.create_pool(full_cap_file.as_fd(), full_cap_bytes.len() as i32, &qh, ());
        let full_buf =
            full_pool.create_buffer(0, 320, 200, 320 * 4, wl_shm::Format::Argb8888, &qh, ());
        full_frame.copy(&full_buf);

        let reg_cap_bytes = vec![0u8; 64 * 48 * 4];
        let (reg_cap_path, reg_cap_file) = create_shm_file("cap-reg", &reg_cap_bytes);
        let reg_pool = shm.create_pool(reg_cap_file.as_fd(), reg_cap_bytes.len() as i32, &qh, ());
        let reg_buf = reg_pool.create_buffer(0, 64, 48, 64 * 4, wl_shm::Format::Argb8888, &qh, ());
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
            client_state.frames[0].ready,
            "full capture must emit ready after software fulfillment"
        );
        assert_eq!(client_state.frames[0].flags, Some(0));
        assert!(
            client_state.frames[1].ready,
            "region capture must emit ready after software fulfillment"
        );
        assert_eq!(client_state.frames[1].flags, Some(0));
        assert!(
            !state.has_immediate_screencopy(),
            "no immediate screencopies should remain after fulfillment"
        );

        let full_readback = std::fs::read(&full_cap_path).expect("failed to read full capture shm");
        assert_eq!(
            &full_readback[0..4],
            &solid_bgra,
            "full capture pixel (0,0) must match mapped window solid color"
        );

        let reg_readback = std::fs::read(&reg_cap_path).expect("failed to read region capture shm");
        assert_eq!(
            &reg_readback[0..4],
            &solid_bgra,
            "region capture pixel (0,0) must match mapped window solid color"
        );

        let _ = std::fs::remove_file(win_shm_path);
        let _ = std::fs::remove_file(full_cap_path);
        let _ = std::fs::remove_file(reg_cap_path);
    }
}
